//! The debt ledger: the only code path that writes `transactions` and `customers.balance`.
//!
//! Rules:
//! - Every write happens in one DB transaction with the customer row locked (`FOR UPDATE`),
//!   so concurrent sellers can never corrupt the balance.
//! - Rows are immutable. A mistake is corrected by a `reversal` row (owner only) which
//!   applies the opposite delta and flags the original as `reversed`.
//! - `client_id` makes writes idempotent, so offline clients can safely retry.

use crate::audit;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::validate;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub const PAYMENT_METHODS: [&str; 4] = ["cash", "card", "transfer", "other"];
const MAX_ITEMS: usize = 100;

#[derive(Debug, Deserialize)]
pub struct ItemInput {
    pub name: String,
    pub quantity: Decimal,
    pub unit: Option<String>,
    pub unit_price: i64,
}

#[derive(Debug, Deserialize)]
pub struct DebtInput {
    pub customer_id: Uuid,
    /// Total amount. Optional when items are given (then it must equal the items' sum if present).
    pub amount: Option<i64>,
    #[serde(default)]
    pub items: Vec<ItemInput>,
    pub note: Option<String>,
    pub due_date: Option<NaiveDate>,
    pub client_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct PaymentInput {
    pub customer_id: Uuid,
    pub amount: i64,
    pub method: String,
    pub note: Option<String>,
    pub client_id: Option<Uuid>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ItemDto {
    pub id: Uuid,
    pub name: String,
    pub quantity: Decimal,
    pub unit: Option<String>,
    pub unit_price: i64,
    pub total: i64,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct TransactionDto {
    pub id: Uuid,
    pub customer_id: Uuid,
    pub customer_name: String,
    pub kind: String,
    pub amount: i64,
    pub delta: i64,
    pub balance_after: i64,
    pub payment_method: Option<String>,
    pub note: Option<String>,
    pub due_date: Option<NaiveDate>,
    pub reverses_id: Option<Uuid>,
    pub reversed: bool,
    pub client_id: Option<Uuid>,
    pub created_by: Uuid,
    pub created_by_name: String,
    pub created_at: DateTime<Utc>,
    #[sqlx(skip)]
    pub items: Vec<ItemDto>,
}

pub const SELECT_TX: &str = "
    SELECT t.id, t.customer_id, c.full_name AS customer_name, t.kind, t.amount, t.delta,
           t.balance_after, t.payment_method, t.note, t.due_date, t.reverses_id, t.reversed,
           t.client_id, t.created_by, u.full_name AS created_by_name, t.created_at
    FROM transactions t
    JOIN customers c ON c.id = t.customer_id
    JOIN users u ON u.id = t.created_by";

/// Computed line: quantity × unit price, rounded half away from zero to whole so'm.
pub fn line_total(quantity: Decimal, unit_price: i64) -> AppResult<i64> {
    (quantity * Decimal::from(unit_price))
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
        .to_i64()
        .ok_or_else(|| AppError::bad("Summa juda katta"))
}

struct CleanItem {
    name: String,
    quantity: Decimal,
    unit: Option<String>,
    unit_price: i64,
    total: i64,
}

fn clean_items(items: &[ItemInput]) -> AppResult<Vec<CleanItem>> {
    if items.len() > MAX_ITEMS {
        return Err(AppError::bad(format!("Bir qarzda ko'pi bilan {MAX_ITEMS} ta mahsulot bo'lishi mumkin")));
    }
    items
        .iter()
        .map(|i| {
            let name = validate::required(&i.name, "Mahsulot nomi", 120)?;
            if i.quantity <= Decimal::ZERO || i.quantity > Decimal::from(1_000_000) {
                return Err(AppError::bad(format!("«{name}» miqdori noto'g'ri")));
            }
            if i.unit_price < 0 || i.unit_price > validate::MAX_AMOUNT {
                return Err(AppError::bad(format!("«{name}» narxi noto'g'ri")));
            }
            let quantity = i.quantity.round_dp(3);
            let total = line_total(quantity, i.unit_price)?;
            Ok(CleanItem {
                name,
                quantity,
                unit: validate::optional(i.unit.as_deref(), "O'lchov birligi", 20)?,
                unit_price: i.unit_price,
                total,
            })
        })
        .collect()
}

pub async fn load(conn: &mut PgConnection, shop_id: Uuid, id: Uuid) -> AppResult<TransactionDto> {
    let mut tx: TransactionDto = sqlx::query_as(&format!("{SELECT_TX} WHERE t.id = $1 AND t.shop_id = $2"))
        .bind(id)
        .bind(shop_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::not_found("Operatsiya"))?;
    tx.items = sqlx::query_as(
        "SELECT id, name, quantity, unit, unit_price, total FROM transaction_items
         WHERE transaction_id = $1 ORDER BY position",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(tx)
}

/// Attach items to a list of transactions with one query.
pub async fn attach_items(pool: &PgPool, txs: &mut [TransactionDto]) -> AppResult<()> {
    let ids: Vec<Uuid> = txs.iter().filter(|t| t.kind == "debt").map(|t| t.id).collect();
    if ids.is_empty() {
        return Ok(());
    }
    let rows: Vec<(Uuid, Uuid, String, Decimal, Option<String>, i64, i64)> = sqlx::query_as(
        "SELECT transaction_id, id, name, quantity, unit, unit_price, total FROM transaction_items
         WHERE transaction_id = ANY($1) ORDER BY position",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await?;
    for (tx_id, id, name, quantity, unit, unit_price, total) in rows {
        if let Some(t) = txs.iter_mut().find(|t| t.id == tx_id) {
            t.items.push(ItemDto { id, name, quantity, unit, unit_price, total });
        }
    }
    Ok(())
}

/// Returns the already-recorded transaction for an idempotency key, if any.
async fn find_by_client_id(
    conn: &mut PgConnection,
    shop_id: Uuid,
    client_id: Option<Uuid>,
    customer_id: Uuid,
) -> AppResult<Option<TransactionDto>> {
    let Some(cid) = client_id else { return Ok(None) };
    let existing: Option<(Uuid, Uuid)> =
        sqlx::query_as("SELECT id, customer_id FROM transactions WHERE shop_id = $1 AND client_id = $2")
            .bind(shop_id)
            .bind(cid)
            .fetch_optional(&mut *conn)
            .await?;
    match existing {
        Some((id, cust)) if cust == customer_id => Ok(Some(load(conn, shop_id, id).await?)),
        Some(_) => Err(AppError::Conflict("Bu client_id boshqa operatsiya uchun ishlatilgan".into())),
        None => Ok(None),
    }
}

/// Lock the customer row and return (balance, archived).
async fn lock_customer(conn: &mut PgConnection, shop_id: Uuid, customer_id: Uuid) -> AppResult<(i64, bool)> {
    sqlx::query_as("SELECT balance, archived FROM customers WHERE id = $1 AND shop_id = $2 FOR UPDATE")
        .bind(customer_id)
        .bind(shop_id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(|| AppError::not_found("Xaridor"))
}

#[allow(clippy::too_many_arguments)]
async fn insert_tx(
    conn: &mut PgConnection,
    shop_id: Uuid,
    customer_id: Uuid,
    kind: &str,
    amount: i64,
    delta: i64,
    balance_after: i64,
    payment_method: Option<&str>,
    note: Option<&str>,
    due_date: Option<NaiveDate>,
    reverses_id: Option<Uuid>,
    client_id: Option<Uuid>,
    created_by: Uuid,
) -> AppResult<Uuid> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO transactions (id, shop_id, customer_id, kind, amount, delta, balance_after,
            payment_method, note, due_date, reverses_id, client_id, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(id)
    .bind(shop_id)
    .bind(customer_id)
    .bind(kind)
    .bind(amount)
    .bind(delta)
    .bind(balance_after)
    .bind(payment_method)
    .bind(note)
    .bind(due_date)
    .bind(reverses_id)
    .bind(client_id)
    .bind(created_by)
    .execute(&mut *conn)
    .await?;
    sqlx::query("UPDATE customers SET balance = $1 WHERE id = $2")
        .bind(balance_after)
        .bind(customer_id)
        .execute(&mut *conn)
        .await?;
    Ok(id)
}

/// Result of a ledger write. `created` is false when an idempotent replay returned an existing row.
pub struct Recorded {
    pub tx: TransactionDto,
    pub created: bool,
}

pub async fn record_debt(pool: &PgPool, user: &AuthUser, input: DebtInput) -> AppResult<Recorded> {
    let shop_id = user.shop()?;
    let items = clean_items(&input.items)?;
    let amount = if items.is_empty() {
        input.amount.ok_or_else(|| AppError::bad("Summa yoki mahsulotlar kiritilishi shart"))?
    } else {
        let sum = items.iter().try_fold(0i64, |acc, i| acc.checked_add(i.total));
        let sum = sum.ok_or_else(|| AppError::bad("Summa juda katta"))?;
        if let Some(a) = input.amount {
            if a != sum {
                return Err(AppError::bad("Umumiy summa mahsulotlar yig'indisiga teng emas"));
            }
        }
        sum
    };
    let amount = validate::amount(amount)?;
    let note = validate::optional(input.note.as_deref(), "Izoh", 500)?;

    let mut tx = pool.begin().await?;
    // Lock first, then check the idempotency key: concurrent replays of one client_id are
    // serialized by the row lock, so the later one sees the committed row instead of a conflict.
    let (balance, archived) = lock_customer(&mut tx, shop_id, input.customer_id).await?;
    if let Some(existing) = find_by_client_id(&mut tx, shop_id, input.client_id, input.customer_id).await? {
        return Ok(Recorded { tx: existing, created: false });
    }
    if archived {
        return Err(AppError::bad("Xaridor arxivlangan"));
    }
    let balance_after = balance.checked_add(amount).ok_or_else(|| AppError::bad("Summa juda katta"))?;
    let id = insert_tx(
        &mut tx,
        shop_id,
        input.customer_id,
        "debt",
        amount,
        amount,
        balance_after,
        None,
        note.as_deref(),
        input.due_date,
        None,
        input.client_id,
        user.user_id,
    )
    .await?;
    for (pos, item) in items.iter().enumerate() {
        sqlx::query(
            "INSERT INTO transaction_items (id, transaction_id, name, quantity, unit, unit_price, total, position)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(id)
        .bind(&item.name)
        .bind(item.quantity)
        .bind(&item.unit)
        .bind(item.unit_price)
        .bind(item.total)
        .bind(pos as i32)
        .execute(&mut *tx)
        .await?;
    }
    audit::record(
        &mut tx,
        Some(shop_id),
        Some(user.user_id),
        "transaction.debt",
        "transaction",
        Some(id),
        json!({ "customer_id": input.customer_id, "amount": amount, "items": items.len() }),
    )
    .await?;
    let dto = load(&mut tx, shop_id, id).await?;
    tx.commit().await?;
    Ok(Recorded { tx: dto, created: true })
}

pub async fn record_payment(pool: &PgPool, user: &AuthUser, input: PaymentInput) -> AppResult<Recorded> {
    let shop_id = user.shop()?;
    let amount = validate::amount(input.amount)?;
    if !PAYMENT_METHODS.contains(&input.method.as_str()) {
        return Err(AppError::bad("To'lov turi noto'g'ri"));
    }
    let note = validate::optional(input.note.as_deref(), "Izoh", 500)?;

    let mut tx = pool.begin().await?;
    let (balance, _) = lock_customer(&mut tx, shop_id, input.customer_id).await?;
    if let Some(existing) = find_by_client_id(&mut tx, shop_id, input.client_id, input.customer_id).await? {
        return Ok(Recorded { tx: existing, created: false });
    }
    if balance <= 0 {
        return Err(AppError::bad("Xaridorning qarzi yo'q"));
    }
    if amount > balance {
        return Err(AppError::bad(format!(
            "To'lov summasi qarzdan oshib ketdi (joriy qarz: {balance} so'm)"
        )));
    }
    let balance_after = balance - amount;
    let id = insert_tx(
        &mut tx,
        shop_id,
        input.customer_id,
        "payment",
        amount,
        -amount,
        balance_after,
        Some(&input.method),
        note.as_deref(),
        None,
        None,
        input.client_id,
        user.user_id,
    )
    .await?;
    audit::record(
        &mut tx,
        Some(shop_id),
        Some(user.user_id),
        "transaction.payment",
        "transaction",
        Some(id),
        json!({ "customer_id": input.customer_id, "amount": amount, "method": input.method }),
    )
    .await?;
    let dto = load(&mut tx, shop_id, id).await?;
    tx.commit().await?;
    Ok(Recorded { tx: dto, created: true })
}

/// Owner-only correction: records the opposite delta and marks the original as reversed.
pub async fn reverse(pool: &PgPool, user: &AuthUser, id: Uuid, reason: &str) -> AppResult<TransactionDto> {
    let shop_id = user.require_owner()?;
    let reason = validate::required(reason, "Bekor qilish sababi", 500)?;

    let mut tx = pool.begin().await?;
    let original: Option<(Uuid, String, i64, i64, bool)> = sqlx::query_as(
        "SELECT customer_id, kind, amount, delta, reversed FROM transactions
         WHERE id = $1 AND shop_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(shop_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (customer_id, kind, amount, delta, reversed) =
        original.ok_or_else(|| AppError::not_found("Operatsiya"))?;
    if kind == "reversal" {
        return Err(AppError::bad("Bekor qilish operatsiyasini bekor qilib bo'lmaydi"));
    }
    if reversed {
        return Err(AppError::Conflict("Bu operatsiya allaqachon bekor qilingan".into()));
    }
    let (balance, _) = lock_customer(&mut tx, shop_id, customer_id).await?;
    let balance_after = balance - delta;
    let rev_id = insert_tx(
        &mut tx,
        shop_id,
        customer_id,
        "reversal",
        amount,
        -delta,
        balance_after,
        None,
        Some(&reason),
        None,
        Some(id),
        None,
        user.user_id,
    )
    .await?;
    sqlx::query("UPDATE transactions SET reversed = TRUE WHERE id = $1").bind(id).execute(&mut *tx).await?;
    audit::record(
        &mut tx,
        Some(shop_id),
        Some(user.user_id),
        "transaction.reverse",
        "transaction",
        Some(id),
        json!({ "reversal_id": rev_id, "kind": kind, "amount": amount, "reason": reason }),
    )
    .await?;
    let dto = load(&mut tx, shop_id, rev_id).await?;
    tx.commit().await?;
    Ok(dto)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn line_totals_round_to_whole_som() {
        assert_eq!(line_total(Decimal::from(2), 8_000).unwrap(), 16_000);
        assert_eq!(line_total(Decimal::from_str("1.5").unwrap(), 15_000).unwrap(), 22_500);
        assert_eq!(line_total(Decimal::from_str("0.333").unwrap(), 1_000).unwrap(), 333);
        assert_eq!(line_total(Decimal::from_str("0.0005").unwrap(), 1_000).unwrap(), 1);
    }
}
