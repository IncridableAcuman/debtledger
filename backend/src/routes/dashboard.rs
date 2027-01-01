use crate::auth::AuthUser;
use crate::error::AppResult;
use crate::ledger::{TransactionDto, SELECT_TX};
use crate::state::AppState;
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(dashboard))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Stats {
    pub total_debt: i64,
    pub today_debt: i64,
    pub today_paid: i64,
    pub customers_total: i64,
    pub debtors_count: i64,
    pub overdue_count: i64,
    pub overdue_amount: i64,
}

#[derive(Serialize)]
struct Dashboard {
    stats: Stats,
    recent: Vec<TransactionDto>,
}

/// Dashboard for the current shop. Sellers get the same totals (they need to see who owes)
/// but their "recent" list only shows their own operations.
async fn dashboard(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Dashboard>> {
    let shop_id = user.shop()?;
    let stats: Stats = sqlx::query_as(
        "SELECT
            (SELECT COALESCE(SUM(balance) FILTER (WHERE balance > 0), 0) FROM customers WHERE shop_id = $1)::BIGINT AS total_debt,
            (SELECT COALESCE(SUM(amount), 0) FROM transactions
               WHERE shop_id = $1 AND kind = 'debt' AND NOT reversed
               AND (created_at AT TIME ZONE 'Asia/Tashkent')::date = local_today())::BIGINT AS today_debt,
            (SELECT COALESCE(SUM(amount), 0) FROM transactions
               WHERE shop_id = $1 AND kind = 'payment' AND NOT reversed
               AND (created_at AT TIME ZONE 'Asia/Tashkent')::date = local_today())::BIGINT AS today_paid,
            (SELECT COUNT(*) FROM customers WHERE shop_id = $1 AND NOT archived) AS customers_total,
            (SELECT COUNT(*) FROM customers WHERE shop_id = $1 AND balance > 0) AS debtors_count,
            (SELECT COUNT(DISTINCT customer_id) FROM customer_unpaid_debts
               WHERE shop_id = $1 AND due_date < local_today()) AS overdue_count,
            (SELECT COALESCE(SUM(remaining), 0) FROM customer_unpaid_debts
               WHERE shop_id = $1 AND due_date < local_today())::BIGINT AS overdue_amount",
    )
    .bind(shop_id)
    .fetch_one(&state.db)
    .await?;
    let own_only = if user.is_owner() { None } else { Some(user.user_id) };
    let recent: Vec<TransactionDto> = sqlx::query_as(&format!(
        "{SELECT_TX} WHERE t.shop_id = $1 AND ($2::UUID IS NULL OR t.created_by = $2)
         ORDER BY t.created_at DESC, t.id DESC LIMIT 10"
    ))
    .bind(shop_id)
    .bind(own_only)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(Dashboard { stats, recent }))
}
