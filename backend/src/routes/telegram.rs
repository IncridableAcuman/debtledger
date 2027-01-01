//! Telegram status and linking of the logged-in staff member's own account.
use crate::auth::{self, AuthUser};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{Duration, Utc};
use serde::Serialize;
use serde_json::json;

pub fn router() -> Router<AppState> {
    Router::new().route("/status", get(status)).route("/link", post(create_link).delete(unlink))
}

#[derive(Serialize)]
struct Status {
    enabled: bool,
    bot_username: Option<String>,
    /// Whether the current user receives messages (daily summary).
    linked: bool,
}

async fn status(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Status>> {
    let (linked,): (bool,) = sqlx::query_as("SELECT telegram_chat_id IS NOT NULL FROM users WHERE id = $1")
        .bind(user.user_id)
        .fetch_one(&state.db)
        .await?;
    Ok(Json(Status {
        enabled: state.telegram.is_some(),
        bot_username: state.telegram.as_ref().map(|t| t.username.clone()),
        linked,
    }))
}

/// One-time deep link (valid 15 minutes) that links the caller's Telegram account.
async fn create_link(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<serde_json::Value>> {
    let tg = state.telegram.as_ref().ok_or_else(|| AppError::bad("Telegram bot sozlanmagan"))?;
    let code = auth::random_token(18);
    sqlx::query("DELETE FROM telegram_link_codes WHERE user_id = $1 OR expires_at < now()")
        .bind(user.user_id)
        .execute(&state.db)
        .await?;
    sqlx::query("INSERT INTO telegram_link_codes (code, user_id, expires_at) VALUES ($1, $2, $3)")
        .bind(&code)
        .bind(user.user_id)
        .bind(Utc::now() + Duration::minutes(15))
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "url": format!("https://t.me/{}?start=u_{code}", tg.username) })))
}

async fn unlink(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<serde_json::Value>> {
    sqlx::query("UPDATE users SET telegram_chat_id = NULL WHERE id = $1")
        .bind(user.user_id)
        .execute(&state.db)
        .await?;
    let mut conn = state.db.acquire().await?;
    crate::audit::record(
        &mut conn,
        user.shop_id,
        Some(user.user_id),
        "user.telegram_unlink",
        "user",
        Some(user.user_id),
        json!({}),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}
