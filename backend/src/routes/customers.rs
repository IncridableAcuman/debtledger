use crate::audit;
use crate::auth::{self, AuthUser};
use crate::error::{AppError, AppResult};
use crate::ledger::{self, TransactionDto, SELECT_TX};
use crate::state::AppState;
use crate::telegram;
use crate::validate;
use axum::extract::{Path, Query, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", get(detail).patch(update))
        .route("/{id}/transactions", get(history))
        .route("/{id}/archive", post(archive))
        .route("/{id}/restore", post(restore))
        .route("/{id}/share-token", post(rotate_share_token))
        .route("/{id}/telegram", delete(unlink_telegram))
        .route("/{id}/telegram/remind", post(remind))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct CustomerDto {
    pub id: Uuid,
    pub full_name: String,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub note: Option<String>,
    pub balance: i64,
    pub archived: bool,
    pub overdue: bool,
    pub telegram_linked: bool,
    pub oldest_due_date: Option<NaiveDate>,
    pub last_activity: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct CustomerDetailDto {
    #[serde(flatten)]
    pub customer: CustomerDto,
    /// Only returned to the owner.
    pub share_token: Option<String>,
    /// Deep link that connects the customer to the Telegram bot (owner only, when the bot is configured).
    pub telegram_url: Option<String>,
    pub total_debt: i64,
    pub total_paid: i64,
}

const SELECT_CUSTOMER: &str = "
    SELECT c.id, c.full_name, c.phone, c.address, c.note, c.balance, c.archived, c.created_at,
           (c.telegram_chat_id IS NOT NULL) AS telegram_linked,
           COALESCE(od.overdue, FALSE) AS overdue, od.oldest_due_date,
           (SELECT MAX(t.created_at) FROM transactions t WHERE t.customer_id = c.id) AS last_activity
    FROM customers c
    LEFT JOIN LATERAL (
        SELECT BOOL_OR(u.due_date < local_today()) AS overdue, MIN(u.due_date) AS oldest_due_date
        FROM customer_unpaid_debts u WHERE u.customer_id = c.id
    ) od ON TRUE";

#[derive(Deserialize)]
struct ListQuery {
    q: Option<String>,
    /// all | debtors | overdue | archived
    filter: Option<String>,
    /// balance_desc | balance_asc | name | recent
    sort: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}

#[derive(Serialize)]
struct Page<T> {
    items: Vec<T>,
    total: i64,
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Page<CustomerDto>>> {
    let shop_id = user.shop()?;
    let filter = match q.filter.as_deref().unwrap_or("all") {
        "all" => "NOT c.archived",
        "debtors" => "NOT c.archived AND c.balance > 0",
        "overdue" => "NOT c.archived AND c.balance > 0 AND COALESCE(od.overdue, FALSE)",
        "archived" => "c.archived",
        _ => return Err(AppError::bad("Noma'lum filtr")),
    };
    let order = match q.sort.as_deref().unwrap_or("recent") {
        "balance_desc" => "c.balance DESC, c.full_name",
        "balance_asc" => "c.balance ASC, c.full_name",
        "name" => "c.full_name",
        "recent" => "last_activity DESC NULLS LAST, c.created_at DESC",
        _ => return Err(AppError::bad("Noma'lum saralash")),
    };
    let search = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|s| {
        let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
        (
            format!("%{}%", s.replace('%', "\\%").replace('_', "\\_")),
            if digits.len() >= 3 { format!("%{digits}%") } else { String::new() },
        )
    });
    let (name_pat, phone_pat) = search.unwrap_or_default();
    let where_sql = format!(
        "WHERE c.shop_id = $1 AND {filter} AND ($2 = '' OR c.full_name ILIKE $2 OR ($3 <> '' AND c.phone LIKE $3))"
    );
    let limit = q.limit.unwrap_or(50).clamp(1, 500);
    let offset = q.offset.unwrap_or(0).max(0);

    let items: Vec<CustomerDto> =
        sqlx::query_as(&format!("{SELECT_CUSTOMER} {where_sql} ORDER BY {order} LIMIT $4 OFFSET $5"))
            .bind(shop_id)
            .bind(&name_pat)
            .bind(&phone_pat)
            .bind(limit)
            .bind(offset)
            .fetch_all(&state.db)
            .await?;
    let (total,): (i64,) = sqlx::query_as(&format!(
        "SELECT COUNT(*) FROM customers c LEFT JOIN LATERAL (
            SELECT BOOL_OR(u.due_date < local_today()) AS overdue FROM customer_unpaid_debts u WHERE u.customer_id = c.id
         ) od ON TRUE {where_sql}"
    ))
    .bind(shop_id)
    .bind(&name_pat)
    .bind(&phone_pat)
    .fetch_one(&state.db)
    .await?;
    Ok(Json(Page { items, total }))
}

#[derive(Deserialize)]
struct CustomerInput {
    full_name: String,
    phone: Option<String>,
    address: Option<String>,
    note: Option<String>,
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(input): Json<CustomerInput>,
) -> AppResult<Json<CustomerDetailDto>> {
    let shop_id = user.shop()?;
    let full_name = validate::required(&input.full_name, "Ism-familiya", 120)?;
    let phone = validate::optional_phone(input.phone.as_deref())?;
    let address = validate::optional(input.address.as_deref(), "Manzil", 250)?;
    let note = validate::optional(input.note.as_deref(), "Izoh", 500)?;
    let id = Uuid::new_v4();
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO customers (id, shop_id, full_name, phone, address, note, share_token)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(shop_id)
    .bind(&full_name)
    .bind(&phone)
    .bind(&address)
    .bind(&note)
    .bind(auth::random_token(24))
    .execute(&mut *tx)
    .await
    .map_err(|e| match AppError::from(e) {
        AppError::Conflict(_) => AppError::Conflict("Bu telefon raqamli xaridor allaqachon mavjud".into()),
        other => other,
    })?;
    audit::record(
        &mut tx,
        Some(shop_id),
        Some(user.user_id),
        "customer.create",
        "customer",
        Some(id),
        json!({ "full_name": full_name }),
    )
    .await?;
    tx.commit().await?;
    load_detail(&state, &user, id).await.map(Json)
}

async fn load_detail(state: &AppState, user: &AuthUser, id: Uuid) -> AppResult<CustomerDetailDto> {
    let shop_id = user.shop()?;
    let customer: CustomerDto =
        sqlx::query_as(&format!("{SELECT_CUSTOMER} WHERE c.id = $1 AND c.shop_id = $2"))
            .bind(id)
            .bind(shop_id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::not_found("Xaridor"))?;
    let (share_token,): (String,) = sqlx::query_as("SELECT share_token FROM customers WHERE id = $1")
        .bind(id)
        .fetch_one(&state.db)
        .await?;
    let (total_debt, total_paid): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(amount) FILTER (WHERE kind = 'debt' AND NOT reversed), 0)::BIGINT,
                COALESCE(SUM(amount) FILTER (WHERE kind = 'payment' AND NOT reversed), 0)::BIGINT
         FROM transactions WHERE customer_id = $1",
    )
    .bind(id)
    .fetch_one(&state.db)
    .await?;
    let telegram_url = match (&state.telegram, user.is_owner()) {
        (Some(tg), true) if !tg.username.is_empty() => {
            Some(format!("https://t.me/{}?start=c_{share_token}", tg.username))
        }
        _ => None,
    };
    Ok(CustomerDetailDto {
        customer,
        telegram_url,
        share_token: user.is_owner().then_some(share_token),
        total_debt,
        total_paid,
    })
}

async fn detail(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<CustomerDetailDto>> {
    load_detail(&state, &user, id).await.map(Json)
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(input): Json<CustomerInput>,
) -> AppResult<Json<CustomerDetailDto>> {
    let shop_id = user.shop()?;
    let full_name = validate::required(&input.full_name, "Ism-familiya", 120)?;
    let phone = validate::optional_phone(input.phone.as_deref())?;
    let address = validate::optional(input.address.as_deref(), "Manzil", 250)?;
    let note = validate::optional(input.note.as_deref(), "Izoh", 500)?;
    let mut tx = state.db.begin().await?;
    let res = sqlx::query(
        "UPDATE customers SET full_name = $1, phone = $2, address = $3, note = $4 WHERE id = $5 AND shop_id = $6",
    )
    .bind(&full_name)
    .bind(&phone)
    .bind(&address)
    .bind(&note)
    .bind(id)
    .bind(shop_id)
    .execute(&mut *tx)
    .await
    .map_err(|e| match AppError::from(e) {
        AppError::Conflict(_) => AppError::Conflict("Bu telefon raqamli xaridor allaqachon mavjud".into()),
        other => other,
    })?;
    if res.rows_affected() == 0 {
        return Err(AppError::not_found("Xaridor"));
    }
    audit::record(
        &mut tx,
        Some(shop_id),
        Some(user.user_id),
        "customer.update",
        "customer",
        Some(id),
        json!({ "full_name": full_name, "phone": phone }),
    )
    .await?;
    tx.commit().await?;
    load_detail(&state, &user, id).await.map(Json)
}

async fn set_archived(
    state: &AppState,
    user: &AuthUser,
    id: Uuid,
    archived: bool,
) -> AppResult<CustomerDetailDto> {
    let shop_id = user.require_owner()?;
    let mut tx = state.db.begin().await?;
    let (balance,): (i64,) =
        sqlx::query_as("SELECT balance FROM customers WHERE id = $1 AND shop_id = $2 FOR UPDATE")
            .bind(id)
            .bind(shop_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::not_found("Xaridor"))?;
    if archived && balance != 0 {
        return Err(AppError::bad("Qarzi yopilmagan xaridorni arxivlab bo'lmaydi"));
    }
    sqlx::query("UPDATE customers SET archived = $1 WHERE id = $2")
        .bind(archived)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let action = if archived { "customer.archive" } else { "customer.restore" };
    audit::record(&mut tx, Some(shop_id), Some(user.user_id), action, "customer", Some(id), json!({}))
        .await?;
    tx.commit().await?;
    load_detail(state, user, id).await
}

async fn archive(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<CustomerDetailDto>> {
    set_archived(&state, &user, id, true).await.map(Json)
}

async fn restore(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<CustomerDetailDto>> {
    set_archived(&state, &user, id, false).await.map(Json)
}

/// Regenerate the public statement link (invalidates the old one).
async fn rotate_share_token(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<CustomerDetailDto>> {
    let shop_id = user.require_owner()?;
    let mut tx = state.db.begin().await?;
    let res = sqlx::query("UPDATE customers SET share_token = $1 WHERE id = $2 AND shop_id = $3")
        .bind(auth::random_token(24))
        .bind(id)
        .bind(shop_id)
        .execute(&mut *tx)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::not_found("Xaridor"));
    }
    audit::record(
        &mut tx,
        Some(shop_id),
        Some(user.user_id),
        "customer.share_token_rotate",
        "customer",
        Some(id),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    load_detail(&state, &user, id).await.map(Json)
}

/// Full chronological history of one customer (visible to owner and sellers).
async fn history(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Vec<TransactionDto>>> {
    let shop_id = user.shop()?;
    let mut txs: Vec<TransactionDto> = sqlx::query_as(&format!(
        "{SELECT_TX} WHERE t.customer_id = $1 AND t.shop_id = $2 ORDER BY t.created_at DESC, t.id DESC LIMIT 1000"
    ))
    .bind(id)
    .bind(shop_id)
    .fetch_all(&state.db)
    .await?;
    ledger::attach_items(&state.db, &mut txs).await?;
    Ok(Json(txs))
}

/// Send a payment reminder to the customer's Telegram now (owner or seller).
async fn remind(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let shop_id = user.shop()?;
    telegram::notify::send_manual_reminder(&state, shop_id, id).await?;
    let mut conn = state.db.acquire().await?;
    audit::record(
        &mut conn,
        Some(shop_id),
        Some(user.user_id),
        "customer.telegram_remind",
        "customer",
        Some(id),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

/// Owner disconnects the customer's Telegram (no further messages).
async fn unlink_telegram(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<CustomerDetailDto>> {
    let shop_id = user.require_owner()?;
    let mut tx = state.db.begin().await?;
    let res = sqlx::query("UPDATE customers SET telegram_chat_id = NULL WHERE id = $1 AND shop_id = $2")
        .bind(id)
        .bind(shop_id)
        .execute(&mut *tx)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::not_found("Xaridor"));
    }
    audit::record(
        &mut tx,
        Some(shop_id),
        Some(user.user_id),
        "customer.telegram_unlink",
        "customer",
        Some(id),
        json!({ "by": "shop" }),
    )
    .await?;
    tx.commit().await?;
    load_detail(&state, &user, id).await.map(Json)
}
