//! Outgoing messages: transaction notifications, reminders, daily summaries.

use super::client::TgError;
use super::format::{balance_line, date, esc, method_label, qty, som};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use uuid::Uuid;

pub struct Target {
    pub shop_id: Option<Uuid>,
    pub customer_id: Option<Uuid>,
    pub user_id: Option<Uuid>,
    pub chat_id: i64,
}

/// Send one message and log the outcome. A blocked bot unlinks the chat.
pub async fn deliver(state: &AppState, target: &Target, kind: &str, html: &str) -> Result<(), TgError> {
    let Some(tg) = state.telegram.as_ref() else {
        return Err(TgError::Api("Telegram is not configured".into()));
    };
    let result = tg.send_message(target.chat_id, html).await;
    let (status, error) = match &result {
        Ok(()) => ("sent", None),
        Err(e) => ("failed", Some(e.to_string())),
    };
    let log = sqlx::query(
        "INSERT INTO telegram_messages (id, shop_id, customer_id, user_id, kind, status, error)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(Uuid::new_v4())
    .bind(target.shop_id)
    .bind(target.customer_id)
    .bind(target.user_id)
    .bind(kind)
    .bind(status)
    .bind(&error)
    .execute(&state.db)
    .await;
    if let Err(e) = log {
        tracing::warn!("telegram log failed: {e}");
    }
    if let Err(TgError::ChatGone(_)) = &result {
        // The user blocked the bot: stop messaging this chat.
        if let Some(cid) = target.customer_id {
            let _ = sqlx::query(
                "UPDATE customers SET telegram_chat_id = NULL WHERE id = $1 AND telegram_chat_id = $2",
            )
            .bind(cid)
            .bind(target.chat_id)
            .execute(&state.db)
            .await;
        }
        if let Some(uid) = target.user_id {
            let _ = sqlx::query(
                "UPDATE users SET telegram_chat_id = NULL WHERE id = $1 AND telegram_chat_id = $2",
            )
            .bind(uid)
            .bind(target.chat_id)
            .execute(&state.db)
            .await;
        }
    }
    if let Err(e) = &result {
        tracing::warn!(kind, "telegram send failed: {e}");
    }
    result
}

fn statement_link(state: &AppState, share_token: &str) -> String {
    match &state.config.public_url {
        // Telegram rejects messages whose links point at localhost/private hosts.
        Some(url) if !url.contains("localhost") && !url.contains("127.0.0.1") => {
            format!("\n\n<a href=\"{url}/s/{share_token}\">To'liq hisob varag'i</a>")
        }
        _ => String::new(),
    }
}

/// Fire-and-forget notification after a ledger write. Never blocks or fails the request.
pub fn spawn_transaction_notice(state: &AppState, tx_id: Uuid) {
    if state.telegram.is_none() {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        if let Err(e) = transaction_notice(&state, tx_id).await {
            tracing::warn!("transaction notice failed: {e}");
        }
    });
}

#[derive(sqlx::FromRow)]
struct TxRow {
    shop_id: Uuid,
    customer_id: Uuid,
    kind: String,
    amount: i64,
    balance_after: i64,
    payment_method: Option<String>,
    due_date: Option<NaiveDate>,
    note: Option<String>,
    reverses_kind: Option<String>,
    chat_id: Option<i64>,
    share_token: String,
    shop_name: String,
    notify: bool,
}

async fn transaction_notice(state: &AppState, tx_id: Uuid) -> AppResult<()> {
    let row: TxRow = sqlx::query_as(
        "SELECT t.shop_id, t.customer_id, t.kind, t.amount, t.balance_after, t.payment_method, t.due_date, t.note,
                o.kind AS reverses_kind, c.telegram_chat_id AS chat_id, c.share_token,
                s.name AS shop_name, s.tg_notify_transactions AS notify
         FROM transactions t
         JOIN customers c ON c.id = t.customer_id
         JOIN shops s ON s.id = t.shop_id
         LEFT JOIN transactions o ON o.id = t.reverses_id
         WHERE t.id = $1",
    )
    .bind(tx_id)
    .fetch_one(&state.db)
    .await?;
    let Some(chat_id) = row.chat_id else { return Ok(()) };
    if !row.notify {
        return Ok(());
    }

    let mut msg = format!("🏪 <b>{}</b>\n\n", esc(&row.shop_name));
    match row.kind.as_str() {
        "debt" => {
            msg.push_str(&format!("📝 Qarz yozildi: <b>+{}</b>\n", som(row.amount)));
            let items: Vec<(String, Decimal, Option<String>, i64, i64)> = sqlx::query_as(
                "SELECT name, quantity, unit, unit_price, total FROM transaction_items WHERE transaction_id = $1 ORDER BY position",
            )
            .bind(tx_id)
            .fetch_all(&state.db)
            .await?;
            for (name, q, unit, price, total) in items.iter().take(20) {
                msg.push_str(&format!(
                    "• {} — {} {} × {} = {}\n",
                    esc(name),
                    qty(q),
                    esc(unit.as_deref().unwrap_or("")),
                    super::format::group(*price),
                    super::format::group(*total)
                ));
            }
            if items.len() > 20 {
                msg.push_str(&format!("… va yana {} ta mahsulot\n", items.len() - 20));
            }
            if let Some(d) = row.due_date {
                msg.push_str(&format!("📅 To'lash muddati: {}\n", date(d)));
            }
        }
        "payment" => {
            msg.push_str(&format!(
                "✅ To'lov qabul qilindi: <b>{}</b> ({})\n",
                som(row.amount),
                method_label(row.payment_method.as_deref().unwrap_or("other"))
            ));
        }
        _ => {
            let what = if row.reverses_kind.as_deref() == Some("payment") { "To'lov" } else { "Qarz" };
            msg.push_str(&format!("↩️ {what} ({}) bekor qilindi\n", som(row.amount)));
            if let Some(n) = &row.note {
                msg.push_str(&format!("Sabab: {}\n", esc(n)));
            }
        }
    }
    msg.push('\n');
    msg.push_str(&balance_line(row.balance_after));
    msg.push_str(&statement_link(state, &row.share_token));

    let target =
        Target { shop_id: Some(row.shop_id), customer_id: Some(row.customer_id), user_id: None, chat_id };
    let _ = deliver(state, &target, "transaction", &msg).await;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub struct ReminderRow {
    pub shop_id: Uuid,
    pub customer_id: Uuid,
    pub chat_id: i64,
    pub balance: i64,
    pub share_token: String,
    pub shop_name: String,
    pub shop_phone: Option<String>,
    pub oldest_due: Option<NaiveDate>,
}

pub const REMINDER_SELECT: &str = "
    SELECT c.shop_id, c.id AS customer_id, c.telegram_chat_id AS chat_id, c.balance, c.share_token,
           s.name AS shop_name, s.phone AS shop_phone,
           (SELECT MIN(u.due_date) FROM customer_unpaid_debts u
             WHERE u.customer_id = c.id AND u.due_date < local_today()) AS oldest_due
    FROM customers c JOIN shops s ON s.id = c.shop_id";

pub fn reminder_text(state: &AppState, r: &ReminderRow) -> String {
    let mut msg = format!("⏰ <b>Eslatma</b> — {}\n\n", esc(&r.shop_name));
    match r.oldest_due {
        Some(d) => msg.push_str(&format!("Qarzingizni to'lash muddati <b>{}</b> da o'tgan.\n", date(d))),
        None => msg.push_str("Do'kondagi qarzingizni to'lashni unutmang.\n"),
    }
    msg.push_str(&balance_line(r.balance));
    if let Some(p) = &r.shop_phone {
        msg.push_str(&format!("\n📞 Do'kon: +{}", esc(p)));
    }
    msg.push_str(&statement_link(state, &r.share_token));
    msg
}

/// Manual reminder triggered by shop staff (at most once per hour per customer).
pub async fn send_manual_reminder(state: &AppState, shop_id: Uuid, customer_id: Uuid) -> AppResult<()> {
    if state.telegram.is_none() {
        return Err(AppError::bad("Telegram bot sozlanmagan"));
    }
    let row: Option<ReminderRow> = sqlx::query_as(&format!(
        "{REMINDER_SELECT} WHERE c.id = $1 AND c.shop_id = $2 AND c.telegram_chat_id IS NOT NULL"
    ))
    .bind(customer_id)
    .bind(shop_id)
    .fetch_optional(&state.db)
    .await?;
    let row = row.ok_or_else(|| AppError::bad("Xaridor Telegram'ga ulanmagan"))?;
    if row.balance <= 0 {
        return Err(AppError::bad("Xaridorning qarzi yo'q"));
    }
    let (recent,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM telegram_messages WHERE customer_id = $1 AND kind = 'reminder'
           AND status = 'sent' AND created_at > now() - INTERVAL '1 hour')",
    )
    .bind(customer_id)
    .fetch_one(&state.db)
    .await?;
    if recent {
        return Err(AppError::bad("Eslatma yaqinda yuborilgan. Bir soatdan keyin qayta urinib ko'ring"));
    }
    let target = Target {
        shop_id: Some(row.shop_id),
        customer_id: Some(row.customer_id),
        user_id: None,
        chat_id: row.chat_id,
    };
    deliver(state, &target, "reminder", &reminder_text(state, &row)).await.map_err(|e| match e {
        TgError::ChatGone(_) => AppError::bad("Xaridor botni bloklagan — Telegram uzildi"),
        _ => AppError::bad("Xabar yuborilmadi. Keyinroq qayta urinib ko'ring"),
    })
}
