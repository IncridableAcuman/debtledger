//! Platform super-admin endpoints.
use crate::audit;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, patch};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/stats", get(stats))
        .route("/shops", get(shops))
        .route("/shops/{id}", patch(update_shop))
}

#[derive(Serialize, sqlx::FromRow)]
struct PlatformStats {
    shops: i64,
    active_shops: i64,
    users: i64,
    customers: i64,
    transactions: i64,
    total_outstanding: i64,
}

async fn stats(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<PlatformStats>> {
    user.require_super_admin()?;
    let s = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM shops) AS shops,
                (SELECT COUNT(*) FROM shops WHERE is_active) AS active_shops,
                (SELECT COUNT(*) FROM users) AS users,
                (SELECT COUNT(*) FROM customers) AS customers,
                (SELECT COUNT(*) FROM transactions) AS transactions,
                (SELECT COALESCE(SUM(balance) FILTER (WHERE balance > 0), 0) FROM customers)::BIGINT AS total_outstanding",
    )
    .fetch_one(&state.db)
    .await?;
    Ok(Json(s))
}

#[derive(Serialize, sqlx::FromRow)]
struct ShopRow {
    id: Uuid,
    name: String,
    phone: Option<String>,
    plan: String,
    is_active: bool,
    created_at: DateTime<Utc>,
    owner_name: Option<String>,
    members: i64,
    customers: i64,
    outstanding: i64,
    last_activity: Option<DateTime<Utc>>,
}

async fn shops(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<ShopRow>>> {
    user.require_super_admin()?;
    let rows = sqlx::query_as(
        "SELECT s.id, s.name, s.phone, s.plan, s.is_active, s.created_at,
                (SELECT u.full_name FROM shop_members m JOIN users u ON u.id = m.user_id
                  WHERE m.shop_id = s.id AND m.role = 'owner' LIMIT 1) AS owner_name,
                (SELECT COUNT(*) FROM shop_members m WHERE m.shop_id = s.id) AS members,
                (SELECT COUNT(*) FROM customers c WHERE c.shop_id = s.id) AS customers,
                (SELECT COALESCE(SUM(balance) FILTER (WHERE balance > 0), 0) FROM customers c WHERE c.shop_id = s.id)::BIGINT AS outstanding,
                (SELECT MAX(created_at) FROM transactions t WHERE t.shop_id = s.id) AS last_activity
         FROM shops s ORDER BY s.created_at DESC",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct ShopPatch {
    is_active: Option<bool>,
    plan: Option<String>,
}

async fn update_shop(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(p): Json<ShopPatch>,
) -> AppResult<Json<serde_json::Value>> {
    user.require_super_admin()?;
    if let Some(plan) = p.plan.as_deref() {
        if !["free", "standard", "pro"].contains(&plan) {
            return Err(AppError::bad("Tarif noto'g'ri"));
        }
    }
    let mut tx = state.db.begin().await?;
    let res = sqlx::query(
        "UPDATE shops SET is_active = COALESCE($1, is_active), plan = COALESCE($2, plan) WHERE id = $3",
    )
    .bind(p.is_active)
    .bind(&p.plan)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::not_found("Do'kon"));
    }
    if p.is_active == Some(false) {
        // Force everyone in the shop to log in again (login is refused while inactive).
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = now()
             WHERE revoked_at IS NULL AND user_id IN (SELECT user_id FROM shop_members WHERE shop_id = $1)",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    audit::record(
        &mut tx,
        Some(id),
        Some(user.user_id),
        "admin.shop_update",
        "shop",
        Some(id),
        json!({ "is_active": p.is_active, "plan": p.plan }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}
