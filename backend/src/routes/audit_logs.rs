use crate::auth::AuthUser;
use crate::error::AppResult;
use crate::state::AppState;
use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(list))
}

#[derive(Serialize, sqlx::FromRow)]
struct AuditDto {
    id: Uuid,
    user_id: Option<Uuid>,
    user_name: Option<String>,
    action: String,
    entity: String,
    entity_id: Option<Uuid>,
    details: serde_json::Value,
    created_at: DateTime<Utc>,
}

#[derive(Deserialize)]
struct AuditQuery {
    limit: Option<i64>,
    offset: Option<i64>,
}

async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<AuditQuery>,
) -> AppResult<Json<Vec<AuditDto>>> {
    let shop_id = user.require_owner()?;
    let rows = sqlx::query_as(
        "SELECT a.id, a.user_id, u.full_name AS user_name, a.action, a.entity, a.entity_id, a.details, a.created_at
         FROM audit_logs a LEFT JOIN users u ON u.id = a.user_id
         WHERE a.shop_id = $1 ORDER BY a.created_at DESC LIMIT $2 OFFSET $3",
    )
    .bind(shop_id)
    .bind(q.limit.unwrap_or(100).clamp(1, 500))
    .bind(q.offset.unwrap_or(0).max(0))
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}
