//! Background work: long-polling the bot, overdue reminders and owners' daily summaries.

use super::format::{esc, som};
use super::notify::{deliver, reminder_text, ReminderRow, Target, REMINDER_SELECT};
use crate::state::AppState;
use chrono::{Duration, Timelike, Utc};
use uuid::Uuid;

/// Reminders go out only during the day (Tashkent time).
const REMINDER_HOURS: std::ops::Range<u32> = 10..20;
/// Daily summary for owners after this hour.
const SUMMARY_HOUR: u32 = 21;

fn local_hour() -> u32 {
    (Utc::now() + Duration::hours(5)).hour()
}

pub fn spawn_all(state: AppState) {
    let s = state.clone();
    tokio::spawn(async move { poll_loop(s).await });
    tokio::spawn(async move { schedule_loop(state).await });
}

async fn poll_loop(state: AppState) {
    let Some(tg) = state.telegram.clone() else { return };
    if let Err(e) = tg.delete_webhook().await {
        tracing::warn!("deleteWebhook failed: {e}");
    }
    tracing::info!("Telegram bot @{} polling for updates", tg.username);
    let mut offset = 0i64;
    loop {
        match tg.get_updates(offset, 30).await {
            Ok(updates) => {
                for u in updates {
                    offset = offset.max(u.update_id + 1);
                    super::bot::handle_update(&state, u).await;
                }
            }
            Err(e) => {
                tracing::warn!("getUpdates failed: {e}");
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            }
        }
    }
}

async fn schedule_loop(state: AppState) {
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(300));
    loop {
        tick.tick().await;
        let hour = local_hour();
        if REMINDER_HOURS.contains(&hour) {
            match run_reminders(&state).await {
                Ok(n) if n > 0 => tracing::info!("sent {n} overdue reminders"),
                Err(e) => tracing::warn!("reminders failed: {e}"),
                _ => {}
            }
        }
        if hour >= SUMMARY_HOUR {
            match run_daily_summaries(&state).await {
                Ok(n) if n > 0 => tracing::info!("sent {n} daily summaries"),
                Err(e) => tracing::warn!("daily summaries failed: {e}"),
                _ => {}
            }
        }
    }
}

/// Remind linked customers with overdue debt, at most once per shop's `tg_reminder_days`.
pub async fn run_reminders(state: &AppState) -> Result<usize, sqlx::Error> {
    if state.telegram.is_none() {
        return Ok(0);
    }
    let rows: Vec<ReminderRow> = sqlx::query_as(&format!(
        "{REMINDER_SELECT}
         WHERE s.is_active AND s.tg_reminders_enabled AND NOT c.archived
           AND c.telegram_chat_id IS NOT NULL AND c.balance > 0
           AND EXISTS (SELECT 1 FROM customer_unpaid_debts u WHERE u.customer_id = c.id AND u.due_date < local_today())
           AND NOT EXISTS (SELECT 1 FROM telegram_messages m
                WHERE m.customer_id = c.id AND m.kind = 'reminder' AND m.status = 'sent'
                  AND m.created_at > now() - make_interval(days => s.tg_reminder_days))
         LIMIT 500"
    ))
    .fetch_all(&state.db)
    .await?;
    let mut sent = 0;
    for r in &rows {
        let target = Target {
            shop_id: Some(r.shop_id),
            customer_id: Some(r.customer_id),
            user_id: None,
            chat_id: r.chat_id,
        };
        if deliver(state, &target, "reminder", &reminder_text(state, r)).await.is_ok() {
            sent += 1;
        }
        // Stay well below Telegram's ~30 msg/s limit.
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    Ok(sent)
}

#[derive(sqlx::FromRow)]
struct SummaryRow {
    user_id: Uuid,
    chat_id: i64,
    shop_id: Uuid,
    shop_name: String,
    today_debt: i64,
    today_paid: i64,
    ops: i64,
    total_debt: i64,
    overdue_count: i64,
}

/// Once per local day, send each linked owner a summary of their shop.
pub async fn run_daily_summaries(state: &AppState) -> Result<usize, sqlx::Error> {
    if state.telegram.is_none() {
        return Ok(0);
    }
    let rows: Vec<SummaryRow> = sqlx::query_as(
        "SELECT u.id AS user_id, u.telegram_chat_id AS chat_id, s.id AS shop_id, s.name AS shop_name,
           (SELECT COALESCE(SUM(amount), 0) FROM transactions t WHERE t.shop_id = s.id AND t.kind = 'debt' AND NOT t.reversed
              AND (t.created_at AT TIME ZONE 'Asia/Tashkent')::date = local_today())::BIGINT AS today_debt,
           (SELECT COALESCE(SUM(amount), 0) FROM transactions t WHERE t.shop_id = s.id AND t.kind = 'payment' AND NOT t.reversed
              AND (t.created_at AT TIME ZONE 'Asia/Tashkent')::date = local_today())::BIGINT AS today_paid,
           (SELECT COUNT(*) FROM transactions t WHERE t.shop_id = s.id
              AND (t.created_at AT TIME ZONE 'Asia/Tashkent')::date = local_today()) AS ops,
           (SELECT COALESCE(SUM(balance) FILTER (WHERE balance > 0), 0) FROM customers c WHERE c.shop_id = s.id)::BIGINT AS total_debt,
           (SELECT COUNT(DISTINCT customer_id) FROM customer_unpaid_debts d
              WHERE d.shop_id = s.id AND d.due_date < local_today()) AS overdue_count
         FROM users u
         JOIN shop_members m ON m.user_id = u.id AND m.role = 'owner'
         JOIN shops s ON s.id = m.shop_id
         WHERE u.telegram_chat_id IS NOT NULL AND u.is_active AND s.is_active AND s.tg_daily_summary
           AND NOT EXISTS (SELECT 1 FROM telegram_messages x WHERE x.user_id = u.id AND x.kind = 'daily_summary' AND x.status = 'sent'
                AND (x.created_at AT TIME ZONE 'Asia/Tashkent')::date = local_today())",
    )
    .fetch_all(&state.db)
    .await?;
    let mut sent = 0;
    for r in &rows {
        let today = (Utc::now() + Duration::hours(5)).format("%d.%m.%Y");
        let mut text = format!(
            "📊 <b>{}</b> — kunlik hisobot ({today})\n\n\
             📝 Bugun berilgan qarz: <b>{}</b>\n\
             ✅ Bugun qaytarilgan: <b>{}</b>\n\
             🔢 Operatsiyalar: {}\n\n\
             💰 Umumiy qarzdorlik: <b>{}</b>",
            esc(&r.shop_name),
            som(r.today_debt),
            som(r.today_paid),
            r.ops,
            som(r.total_debt),
        );
        if r.overdue_count > 0 {
            text.push_str(&format!("\n⏰ Muddati o'tgan xaridorlar: <b>{} ta</b>", r.overdue_count));
        }
        let target = Target {
            shop_id: Some(r.shop_id),
            customer_id: None,
            user_id: Some(r.user_id),
            chat_id: r.chat_id,
        };
        if deliver(state, &target, "daily_summary", &text).await.is_ok() {
            sent += 1;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    Ok(sent)
}
