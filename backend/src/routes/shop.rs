use crate::audit;
use crate::auth::{self, AuthUser};
use crate::error::{AppError, AppResult};
use crate::routes::auth::ShopDto;
use crate::state::AppState;
use crate::validate;
use axum::extract::State;
use axum::routing::{post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

pub fn router() -> Router<AppState> {
    Router::new().route("/", put(update)).route("/password", post(change_password))
}

#[derive(Deserialize)]
struct ShopInput {
    name: String,
    address: Option<String>,
    phone: Option<String>,
}

async fn update(State(state): State<AppState>, user: AuthUser, Json(input): Json<ShopInput>) -> AppResult<Json<ShopDto>> {
    let shop_id = user.require_owner()?;
    let name = validate::required(&input.name, "Do'kon nomi", 120)?;
    let address = validate::optional(input.address.as_deref(), "Manzil", 250)?;
    let phone = validate::optional_phone(input.phone.as_deref())?;
    let mut tx = state.db.begin().await?;
    let shop: ShopDto = sqlx::query_as(
        "UPDATE shops SET name = $1, address = $2, phone = $3 WHERE id = $4
         RETURNING id, name, address, phone, plan, is_active",
    )
    .bind(&name)
    .bind(&address)
    .bind(&phone)
    .bind(shop_id)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(&mut tx, Some(shop_id), Some(user.user_id), "shop.update", "shop", Some(shop_id), json!({ "name": name })).await?;
    tx.commit().await?;
    Ok(Json(shop))
}

#[derive(Deserialize)]
struct PasswordReq {
    current_password: String,
    new_password: String,
}

/// Any logged-in user can change their own password.
async fn change_password(State(state): State<AppState>, user: AuthUser, Json(req): Json<PasswordReq>) -> AppResult<Json<serde_json::Value>> {
    validate::password(&req.new_password)?;
    let (hash,): (String,) = sqlx::query_as("SELECT password_hash FROM users WHERE id = $1")
        .bind(user.user_id)
        .fetch_one(&state.db)
        .await?;
    if !auth::verify_password(&req.current_password, &hash) {
        return Err(AppError::bad("Joriy parol noto'g'ri"));
    }
    let new_hash = auth::hash_password(&req.new_password)?;
    let mut tx = state.db.begin().await?;
    sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
        .bind(&new_hash)
        .bind(user.user_id)
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, user.shop_id, Some(user.user_id), "user.password_change", "user", Some(user.user_id), json!({})).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}
