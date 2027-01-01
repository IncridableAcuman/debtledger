//! Read-only customer statement, opened via a secret link the shop shares with the customer.
use crate::error::{AppError, AppResult};
use crate::ratelimit::ClientIp;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::Serialize;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new().route("/statement/{token}", get(statement))
}

#[derive(Serialize, sqlx::FromRow)]
struct Entry {
    #[serde(skip)]
    id: Uuid,
    kind: String,
    amount: i64,
    delta: i64,
    balance_after: i64,
    payment_method: Option<String>,
    due_date: Option<NaiveDate>,
    reversed: bool,
    created_at: DateTime<Utc>,
    #[sqlx(skip)]
    items: Vec<Item>,
}

#[derive(Serialize)]
struct Item {
    name: String,
    quantity: Decimal,
    unit: Option<String>,
    unit_price: i64,
    total: i64,
}

#[derive(Serialize)]
struct Statement {
    shop_name: String,
    shop_phone: Option<String>,
    customer_name: String,
    balance: i64,
    entries: Vec<Entry>,
}

async fn statement(
    State(state): State<AppState>,
    ip: ClientIp,
    Path(token): Path<String>,
) -> AppResult<Json<Statement>> {
    ip.check(&state.public_ip_limiter)?;
    if token.len() < 20 || token.len() > 64 {
        return Err(AppError::not_found("Hisob varag'i"));
    }
    let row: Option<(Uuid, String, i64, String, Option<String>)> = sqlx::query_as(
        "SELECT c.id, c.full_name, c.balance, s.name, s.phone FROM customers c JOIN shops s ON s.id = c.shop_id
         WHERE c.share_token = $1 AND s.is_active",
    )
    .bind(&token)
    .fetch_optional(&state.db)
    .await?;
    let (customer_id, customer_name, balance, shop_name, shop_phone) =
        row.ok_or_else(|| AppError::not_found("Hisob varag'i"))?;
    // Notes and staff names are internal and intentionally not exposed here.
    let mut entries: Vec<Entry> = sqlx::query_as(
        "SELECT id, kind, amount, delta, balance_after, payment_method, due_date, reversed, created_at
         FROM transactions WHERE customer_id = $1 ORDER BY created_at DESC, id DESC LIMIT 500",
    )
    .bind(customer_id)
    .fetch_all(&state.db)
    .await?;
    let ids: Vec<Uuid> = entries.iter().map(|e| e.id).collect();
    let items: Vec<(Uuid, String, Decimal, Option<String>, i64, i64)> = sqlx::query_as(
        "SELECT transaction_id, name, quantity, unit, unit_price, total FROM transaction_items
         WHERE transaction_id = ANY($1) ORDER BY position",
    )
    .bind(&ids)
    .fetch_all(&state.db)
    .await?;
    for (tx_id, name, quantity, unit, unit_price, total) in items {
        if let Some(e) = entries.iter_mut().find(|e| e.id == tx_id) {
            e.items.push(Item { name, quantity, unit, unit_price, total });
        }
    }
    Ok(Json(Statement { shop_name, shop_phone, customer_name, balance, entries }))
}
