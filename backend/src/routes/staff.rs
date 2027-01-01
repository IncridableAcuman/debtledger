use crate::audit;
use crate::auth::{self, AuthUser};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::validate;
use axum::extract::{Path, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{user_id}", delete(remove))
        .route("/{user_id}/password", post(reset_password))
}

#[derive(Serialize, sqlx::FromRow)]
struct StaffDto {
    user_id: Uuid,
    full_name: String,
    phone: String,
    role: String,
    is_active: bool,
    created_at: DateTime<Utc>,
    operations_count: i64,
}

async fn list(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<StaffDto>>> {
    let shop_id = user.require_owner()?;
    let rows = sqlx::query_as(
        "SELECT u.id AS user_id, u.full_name, u.phone, m.role, u.is_active, m.created_at,
                (SELECT COUNT(*) FROM transactions t WHERE t.created_by = u.id AND t.shop_id = m.shop_id) AS operations_count
         FROM shop_members m JOIN users u ON u.id = m.user_id
         WHERE m.shop_id = $1 ORDER BY m.role, u.full_name",
    )
    .bind(shop_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct CreateReq {
    full_name: String,
    phone: String,
    password: String,
}

/// Owner creates a seller account (the seller logs in with phone + this password).
async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreateReq>,
) -> AppResult<Json<serde_json::Value>> {
    let shop_id = user.require_owner()?;
    let full_name = validate::required(&req.full_name, "Ism-familiya", 120)?;
    let phone = validate::phone(&req.phone)?;
    validate::password(&req.password)?;
    let hash = auth::hash_password(&req.password)?;
    let mut tx = state.db.begin().await?;
    let exists: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM users WHERE phone = $1").bind(&phone).fetch_optional(&mut *tx).await?;
    if exists.is_some() {
        return Err(AppError::Conflict("Bu telefon raqami bilan foydalanuvchi allaqachon mavjud".into()));
    }
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, phone, full_name, password_hash) VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(&phone)
        .bind(&full_name)
        .bind(&hash)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO shop_members (shop_id, user_id, role) VALUES ($1, $2, 'seller')")
        .bind(shop_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    audit::record(
        &mut tx,
        Some(shop_id),
        Some(user.user_id),
        "staff.create",
        "user",
        Some(id),
        json!({ "full_name": full_name }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "user_id": id })))
}

async fn seller_in_shop(tx: &mut sqlx::PgConnection, shop_id: Uuid, user_id: Uuid) -> AppResult<()> {
    let role: Option<(String,)> =
        sqlx::query_as("SELECT role FROM shop_members WHERE shop_id = $1 AND user_id = $2")
            .bind(shop_id)
            .bind(user_id)
            .fetch_optional(tx)
            .await?;
    match role {
        Some((r,)) if r == "seller" => Ok(()),
        Some(_) => Err(AppError::bad("Do'kon egasini bu yerda o'zgartirib bo'lmaydi")),
        None => Err(AppError::not_found("Xodim")),
    }
}

/// Deactivates a seller: they can no longer log in; their past operations stay in the ledger.
async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(user_id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let shop_id = user.require_owner()?;
    let mut tx = state.db.begin().await?;
    seller_in_shop(&mut tx, shop_id, user_id).await?;
    sqlx::query("UPDATE users SET is_active = FALSE WHERE id = $1").bind(user_id).execute(&mut *tx).await?;
    sqlx::query("UPDATE refresh_tokens SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    audit::record(
        &mut tx,
        Some(shop_id),
        Some(user.user_id),
        "staff.deactivate",
        "user",
        Some(user_id),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct PasswordReq {
    password: String,
}

async fn reset_password(
    State(state): State<AppState>,
    user: AuthUser,
    Path(user_id): Path<Uuid>,
    Json(req): Json<PasswordReq>,
) -> AppResult<Json<serde_json::Value>> {
    let shop_id = user.require_owner()?;
    validate::password(&req.password)?;
    let hash = auth::hash_password(&req.password)?;
    let mut tx = state.db.begin().await?;
    seller_in_shop(&mut tx, shop_id, user_id).await?;
    sqlx::query("UPDATE users SET password_hash = $1, is_active = TRUE WHERE id = $2")
        .bind(&hash)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE refresh_tokens SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    audit::record(
        &mut tx,
        Some(shop_id),
        Some(user.user_id),
        "staff.password_reset",
        "user",
        Some(user_id),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}
