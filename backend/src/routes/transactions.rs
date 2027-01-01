use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::ledger::{self, DebtInput, PaymentInput, TransactionDto, SELECT_TX};
use crate::state::AppState;
use crate::telegram;
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list))
        .route("/debt", post(debt))
        .route("/payment", post(payment))
        .route("/{id}", get(detail))
        .route("/{id}/reverse", post(reverse))
}

/// Notify the customer on Telegram only for newly created rows (not idempotent replays).
fn notify(state: &AppState, r: ledger::Recorded) -> Json<TransactionDto> {
    if r.created {
        telegram::notify::spawn_transaction_notice(state, r.tx.id);
    }
    Json(r.tx)
}

async fn debt(State(state): State<AppState>, user: AuthUser, Json(input): Json<DebtInput>) -> AppResult<Json<TransactionDto>> {
    let r = ledger::record_debt(&state.db, &user, input).await?;
    Ok(notify(&state, r))
}

async fn payment(State(state): State<AppState>, user: AuthUser, Json(input): Json<PaymentInput>) -> AppResult<Json<TransactionDto>> {
    let r = ledger::record_payment(&state.db, &user, input).await?;
    Ok(notify(&state, r))
}

#[derive(Deserialize)]
struct ReverseReq {
    reason: String,
}

async fn reverse(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(req): Json<ReverseReq>,
) -> AppResult<Json<TransactionDto>> {
    let tx = ledger::reverse(&state.db, &user, id, &req.reason).await?;
    telegram::notify::spawn_transaction_notice(&state, tx.id);
    Ok(Json(tx))
}

async fn detail(State(state): State<AppState>, user: AuthUser, Path(id): Path<Uuid>) -> AppResult<Json<TransactionDto>> {
    let shop_id = user.shop()?;
    let mut conn = state.db.acquire().await?;
    ledger::load(&mut conn, shop_id, id).await.map(Json)
}

#[derive(Deserialize)]
pub struct ListQuery {
    pub kind: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub created_by: Option<Uuid>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Serialize)]
struct Page {
    items: Vec<TransactionDto>,
    total: i64,
}

/// Shop-wide operations journal. Sellers only see operations they recorded themselves.
async fn list(State(state): State<AppState>, user: AuthUser, Query(q): Query<ListQuery>) -> AppResult<Json<Page>> {
    let shop_id = user.shop()?;
    if let Some(k) = q.kind.as_deref() {
        if !["debt", "payment", "reversal"].contains(&k) {
            return Err(AppError::bad("Noma'lum operatsiya turi"));
        }
    }
    let created_by = if user.is_owner() { q.created_by } else { Some(user.user_id) };
    let where_sql = "WHERE t.shop_id = $1
        AND ($2::TEXT IS NULL OR t.kind = $2)
        AND ($3::DATE IS NULL OR (t.created_at AT TIME ZONE 'Asia/Tashkent')::date >= $3)
        AND ($4::DATE IS NULL OR (t.created_at AT TIME ZONE 'Asia/Tashkent')::date <= $4)
        AND ($5::UUID IS NULL OR t.created_by = $5)";
    let limit = q.limit.unwrap_or(50).clamp(1, 500);
    let offset = q.offset.unwrap_or(0).max(0);
    let mut items: Vec<TransactionDto> =
        sqlx::query_as(&format!("{SELECT_TX} {where_sql} ORDER BY t.created_at DESC, t.id DESC LIMIT $6 OFFSET $7"))
            .bind(shop_id)
            .bind(&q.kind)
            .bind(q.from)
            .bind(q.to)
            .bind(created_by)
            .bind(limit)
            .bind(offset)
            .fetch_all(&state.db)
            .await?;
    let (total,): (i64,) = sqlx::query_as(&format!("SELECT COUNT(*) FROM transactions t {where_sql}"))
        .bind(shop_id)
        .bind(&q.kind)
        .bind(q.from)
        .bind(q.to)
        .bind(created_by)
        .fetch_one(&state.db)
        .await?;
    ledger::attach_items(&state.db, &mut items).await?;
    Ok(Json(Page { items, total }))
}
