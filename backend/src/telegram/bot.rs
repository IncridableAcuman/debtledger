//! Incoming bot updates: linking via /start deep links, and customer commands.

use super::client::Update;
use super::format::{balance_line, esc, som};
use super::notify::{deliver, Target};
use crate::audit;
use crate::state::AppState;
use chrono::{DateTime, Duration, Utc};
use serde_json::json;
use uuid::Uuid;

const HELP: &str = "Bu bot do'kondagi qarzingiz haqida xabar beradi.\n\n\
/balans — joriy qarzim\n/tarix — oxirgi operatsiyalar\n/stop — xabarlarni to'xtatish\n\n\
Ulanish uchun do'kondan maxsus havolani so'rang.";

async fn reply(state: &AppState, chat_id: i64, text: &str) {
    let target = Target { shop_id: None, customer_id: None, user_id: None, chat_id };
    let _ = deliver(state, &target, "link", text).await;
}

pub async fn handle_update(state: &AppState, update: Update) {
    let Some(msg) = update.message else { return };
    // Only private chats: balances must never be posted into groups.
    if msg.chat.kind != "private" {
        return;
    }
    let chat_id = msg.chat.id;
    let text = msg.text.unwrap_or_default();
    let text = text.trim();
    let (cmd, arg) = match text.split_once(char::is_whitespace) {
        Some((c, a)) => (c, a.trim()),
        None => (text, ""),
    };
    // Commands may arrive as /balans@botname
    let cmd = cmd.split('@').next().unwrap_or("");
    let result = match cmd {
        "/start" if arg.starts_with("c_") => link_customer(state, chat_id, &arg[2..]).await,
        "/start" if arg.starts_with("u_") => link_user(state, chat_id, &arg[2..]).await,
        "/balans" | "/balance" => balance(state, chat_id).await,
        "/tarix" | "/history" => history(state, chat_id).await,
        "/stop" => stop(state, chat_id).await,
        _ => {
            reply(state, chat_id, HELP).await;
            Ok(())
        }
    };
    if let Err(e) = result {
        tracing::warn!("bot update failed: {e}");
        reply(state, chat_id, "Xatolik yuz berdi. Keyinroq qayta urinib ko'ring.").await;
    }
}

async fn link_customer(state: &AppState, chat_id: i64, token: &str) -> Result<(), sqlx::Error> {
    let mut tx = state.db.begin().await?;
    let row: Option<(Uuid, Uuid, String, i64, String)> = sqlx::query_as(
        "UPDATE customers c SET telegram_chat_id = $1, telegram_linked_at = now()
         FROM shops s
         WHERE s.id = c.shop_id AND s.is_active AND c.share_token = $2 AND NOT c.archived
         RETURNING c.id, c.shop_id, c.full_name, c.balance, s.name",
    )
    .bind(chat_id)
    .bind(token)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((customer_id, shop_id, name, balance, shop)) = row else {
        tx.rollback().await?;
        reply(state, chat_id, "Havola noto'g'ri yoki eskirgan. Do'kondan yangi havola so'rang.").await;
        return Ok(());
    };
    audit::record(
        &mut tx,
        Some(shop_id),
        None,
        "customer.telegram_link",
        "customer",
        Some(customer_id),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    let text = format!(
        "Assalomu alaykum, <b>{}</b>! 👋\n\nSiz <b>{}</b> do'koniga ulandingiz. Qarz yozilganda va to'lov qilinganda shu yerda xabar olasiz.\n\n{}\n\n/balans · /tarix · /stop",
        esc(&name),
        esc(&shop),
        balance_line(balance)
    );
    // Logged against the customer, so a blocked bot (403) immediately drops the link again.
    let target = Target { shop_id: Some(shop_id), customer_id: Some(customer_id), user_id: None, chat_id };
    let _ = deliver(state, &target, "link", &text).await;
    Ok(())
}

async fn link_user(state: &AppState, chat_id: i64, code: &str) -> Result<(), sqlx::Error> {
    let mut tx = state.db.begin().await?;
    let row: Option<(Uuid,)> = sqlx::query_as(
        "DELETE FROM telegram_link_codes WHERE code = $1 AND expires_at > now() RETURNING user_id",
    )
    .bind(code)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((user_id,)) = row else {
        tx.rollback().await?;
        reply(state, chat_id, "Havola eskirgan. Sozlamalardan yangisini oling.").await;
        return Ok(());
    };
    let (name, shop_id): (String, Option<Uuid>) = sqlx::query_as(
        "UPDATE users u SET telegram_chat_id = $1 WHERE u.id = $2
         RETURNING u.full_name, (SELECT shop_id FROM shop_members WHERE user_id = u.id)",
    )
    .bind(chat_id)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(&mut tx, shop_id, Some(user_id), "user.telegram_link", "user", Some(user_id), json!({}))
        .await?;
    tx.commit().await?;
    reply(
        state,
        chat_id,
        &format!(
            "✅ {}, Telegram hisobingiz QarzDaftar'ga ulandi. Har kuni kechqurun kunlik hisobot olasiz.",
            esc(&name)
        ),
    )
    .await;
    Ok(())
}

async fn balance(state: &AppState, chat_id: i64) -> Result<(), sqlx::Error> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT s.name, c.balance FROM customers c JOIN shops s ON s.id = c.shop_id
         WHERE c.telegram_chat_id = $1 AND s.is_active ORDER BY s.name",
    )
    .bind(chat_id)
    .fetch_all(&state.db)
    .await?;
    if rows.is_empty() {
        reply(state, chat_id, "Siz hech qaysi do'konga ulanmagansiz. Do'kondan havola so'rang.").await;
        return Ok(());
    }
    let mut text = String::from("💰 <b>Qarzlaringiz</b>\n\n");
    for (shop, bal) in rows {
        let amount = if bal > 0 {
            som(bal)
        } else if bal < 0 {
            format!("ortiqcha to'lov {}", som(-bal))
        } else {
            "qarz yo'q ✅".into()
        };
        text.push_str(&format!("🏪 {}: <b>{}</b>\n", esc(&shop), amount));
    }
    reply(state, chat_id, &text).await;
    Ok(())
}

async fn history(state: &AppState, chat_id: i64) -> Result<(), sqlx::Error> {
    let rows: Vec<(String, String, i64, bool, DateTime<Utc>)> = sqlx::query_as(
        "SELECT s.name, t.kind, t.delta, t.reversed, t.created_at
         FROM transactions t JOIN customers c ON c.id = t.customer_id JOIN shops s ON s.id = t.shop_id
         WHERE c.telegram_chat_id = $1 AND s.is_active
         ORDER BY t.created_at DESC LIMIT 10",
    )
    .bind(chat_id)
    .fetch_all(&state.db)
    .await?;
    if rows.is_empty() {
        reply(state, chat_id, "Operatsiyalar topilmadi.").await;
        return Ok(());
    }
    let mut text = String::from("🧾 <b>Oxirgi operatsiyalar</b>\n\n");
    for (shop, kind, delta, reversed, at) in rows {
        let label = match kind.as_str() {
            "debt" => "Qarz",
            "payment" => "To'lov",
            _ => "Bekor qilish",
        };
        let local = (at + Duration::hours(5)).format("%d.%m %H:%M");
        let sign = if delta > 0 { "+" } else { "−" };
        let line = format!("{local} · {label} {sign}{} · {}", super::format::group(delta.abs()), esc(&shop));
        if reversed {
            text.push_str(&format!("<s>{line}</s>\n"));
        } else {
            text.push_str(&format!("{line}\n"));
        }
    }
    reply(state, chat_id, &text).await;
    Ok(())
}

async fn stop(state: &AppState, chat_id: i64) -> Result<(), sqlx::Error> {
    let mut tx = state.db.begin().await?;
    let unlinked: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "UPDATE customers SET telegram_chat_id = NULL WHERE telegram_chat_id = $1 RETURNING id, shop_id",
    )
    .bind(chat_id)
    .fetch_all(&mut *tx)
    .await?;
    for (cid, sid) in &unlinked {
        audit::record(
            &mut tx,
            Some(*sid),
            None,
            "customer.telegram_unlink",
            "customer",
            Some(*cid),
            json!({ "by": "customer" }),
        )
        .await?;
    }
    sqlx::query("UPDATE users SET telegram_chat_id = NULL WHERE telegram_chat_id = $1")
        .bind(chat_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    reply(state, chat_id, "Xabarlar to'xtatildi. Qayta ulanish uchun do'kondan yangi havola so'rang.").await;
    Ok(())
}
