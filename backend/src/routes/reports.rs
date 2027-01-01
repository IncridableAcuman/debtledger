use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/summary", get(summary))
        .route("/export/transactions.csv", get(export_transactions))
        .route("/export/customers.csv", get(export_customers))
}

#[derive(Deserialize)]
struct RangeQuery {
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    /// day | week | month
    group: Option<String>,
}

fn range(q: &RangeQuery) -> AppResult<(NaiveDate, NaiveDate)> {
    let today = (Utc::now() + Duration::hours(5)).date_naive(); // Asia/Tashkent, UTC+5, no DST
    let to = q.to.unwrap_or(today);
    let from = q.from.unwrap_or(to - Duration::days(29));
    if from > to {
        return Err(AppError::bad("Boshlanish sanasi tugash sanasidan keyin bo'lmasligi kerak"));
    }
    if (to - from).num_days() > 366 * 3 {
        return Err(AppError::bad("Oraliq juda katta (ko'pi bilan 3 yil)"));
    }
    Ok((from, to))
}

#[derive(Serialize, sqlx::FromRow)]
struct PeriodRow {
    period: NaiveDate,
    debt: i64,
    paid: i64,
    debt_count: i64,
    payment_count: i64,
}

#[derive(Serialize, sqlx::FromRow)]
struct MethodRow {
    method: String,
    amount: i64,
}

#[derive(Serialize, sqlx::FromRow)]
struct TopDebtor {
    id: Uuid,
    full_name: String,
    phone: Option<String>,
    balance: i64,
}

#[derive(Serialize)]
struct Summary {
    from: NaiveDate,
    to: NaiveDate,
    group: String,
    rows: Vec<PeriodRow>,
    total_debt: i64,
    total_paid: i64,
    by_method: Vec<MethodRow>,
    top_debtors: Vec<TopDebtor>,
}

async fn summary(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<RangeQuery>,
) -> AppResult<Json<Summary>> {
    let shop_id = user.require_owner()?;
    let (from, to) = range(&q)?;
    let group = q.group.clone().unwrap_or_else(|| "day".into());
    if !["day", "week", "month"].contains(&group.as_str()) {
        return Err(AppError::bad("Guruhlash turi noto'g'ri"));
    }
    // Reversed operations are excluded: they never "happened" for reporting purposes.
    let rows: Vec<PeriodRow> = sqlx::query_as(
        "SELECT date_trunc($4, (created_at AT TIME ZONE 'Asia/Tashkent'))::date AS period,
                COALESCE(SUM(amount) FILTER (WHERE kind = 'debt'), 0)::BIGINT AS debt,
                COALESCE(SUM(amount) FILTER (WHERE kind = 'payment'), 0)::BIGINT AS paid,
                COUNT(*) FILTER (WHERE kind = 'debt') AS debt_count,
                COUNT(*) FILTER (WHERE kind = 'payment') AS payment_count
         FROM transactions
         WHERE shop_id = $1 AND NOT reversed AND kind <> 'reversal'
           AND (created_at AT TIME ZONE 'Asia/Tashkent')::date BETWEEN $2 AND $3
         GROUP BY 1 ORDER BY 1",
    )
    .bind(shop_id)
    .bind(from)
    .bind(to)
    .bind(&group)
    .fetch_all(&state.db)
    .await?;
    let by_method: Vec<MethodRow> = sqlx::query_as(
        "SELECT payment_method AS method, SUM(amount)::BIGINT AS amount FROM transactions
         WHERE shop_id = $1 AND kind = 'payment' AND NOT reversed
           AND (created_at AT TIME ZONE 'Asia/Tashkent')::date BETWEEN $2 AND $3
         GROUP BY 1 ORDER BY 2 DESC",
    )
    .bind(shop_id)
    .bind(from)
    .bind(to)
    .fetch_all(&state.db)
    .await?;
    let top_debtors: Vec<TopDebtor> = sqlx::query_as(
        "SELECT id, full_name, phone, balance FROM customers
         WHERE shop_id = $1 AND balance > 0 ORDER BY balance DESC LIMIT 10",
    )
    .bind(shop_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(Summary {
        from,
        to,
        group,
        total_debt: rows.iter().map(|r| r.debt).sum(),
        total_paid: rows.iter().map(|r| r.paid).sum(),
        rows,
        by_method,
        top_debtors,
    }))
}

/// CSV escaping for `;`-separated files (Excel in uz/ru locales uses `;`).
fn csv_field(s: &str) -> String {
    // Neutralise spreadsheet formula injection.
    let s = if s.starts_with(['=', '+', '-', '@']) && s.parse::<i64>().is_err() {
        format!("'{s}")
    } else {
        s.to_string()
    };
    if s.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

fn csv_response(filename: &str, rows: Vec<Vec<String>>) -> impl IntoResponse {
    let mut out = String::from("\u{FEFF}"); // BOM so Excel detects UTF-8
    for row in rows {
        out.push_str(&row.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(";"));
        out.push_str("\r\n");
    }
    (
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{filename}\"")),
        ],
        out,
    )
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "debt" => "Qarz",
        "payment" => "To'lov",
        _ => "Bekor qilish",
    }
}

fn method_label(m: Option<&str>) -> &'static str {
    match m {
        Some("cash") => "Naqd",
        Some("card") => "Karta",
        Some("transfer") => "O'tkazma",
        Some("other") => "Boshqa",
        _ => "",
    }
}

async fn export_transactions(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<RangeQuery>,
) -> AppResult<impl IntoResponse> {
    let shop_id = user.require_owner()?;
    let (from, to) = range(&q)?;
    #[allow(clippy::type_complexity)]
    let data: Vec<(
        DateTime<Utc>,
        String,
        Option<String>,
        String,
        i64,
        i64,
        i64,
        Option<String>,
        Option<String>,
        bool,
        String,
    )> = sqlx::query_as(
        "SELECT t.created_at, c.full_name, c.phone, t.kind, t.amount, t.delta, t.balance_after,
                t.payment_method, t.note, t.reversed, u.full_name
         FROM transactions t JOIN customers c ON c.id = t.customer_id JOIN users u ON u.id = t.created_by
         WHERE t.shop_id = $1 AND (t.created_at AT TIME ZONE 'Asia/Tashkent')::date BETWEEN $2 AND $3
         ORDER BY t.created_at",
    )
    .bind(shop_id)
    .bind(from)
    .bind(to)
    .fetch_all(&state.db)
    .await?;
    let mut rows = vec![vec![
        "Sana".into(),
        "Xaridor".into(),
        "Telefon".into(),
        "Operatsiya".into(),
        "Summa".into(),
        "Ta'sir".into(),
        "Qoldiq".into(),
        "To'lov turi".into(),
        "Izoh".into(),
        "Holat".into(),
        "Xodim".into(),
    ]];
    for (at, name, phone, kind, amount, delta, after, method, note, reversed, by) in data {
        rows.push(vec![
            (at + Duration::hours(5)).format("%d.%m.%Y %H:%M").to_string(),
            name,
            phone.unwrap_or_default(),
            kind_label(&kind).into(),
            amount.to_string(),
            delta.to_string(),
            after.to_string(),
            method_label(method.as_deref()).into(),
            note.unwrap_or_default(),
            if reversed { "Bekor qilingan".into() } else { String::new() },
            by,
        ]);
    }
    Ok(csv_response(&format!("operatsiyalar_{from}_{to}.csv"), rows))
}

async fn export_customers(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let shop_id = user.require_owner()?;
    let data: Vec<(String, Option<String>, Option<String>, i64, bool)> = sqlx::query_as(
        "SELECT full_name, phone, address, balance, archived FROM customers WHERE shop_id = $1 ORDER BY balance DESC, full_name",
    )
    .bind(shop_id)
    .fetch_all(&state.db)
    .await?;
    let mut rows =
        vec![vec!["Xaridor".into(), "Telefon".into(), "Manzil".into(), "Qarz".into(), "Holat".into()]];
    for (name, phone, address, balance, archived) in data {
        rows.push(vec![
            name,
            phone.unwrap_or_default(),
            address.unwrap_or_default(),
            balance.to_string(),
            if archived { "Arxiv".into() } else { "Faol".into() },
        ]);
    }
    Ok(csv_response("xaridorlar.csv", rows))
}

#[cfg(test)]
mod tests {
    use super::csv_field;

    #[test]
    fn csv_escaping() {
        assert_eq!(csv_field("Un"), "Un");
        assert_eq!(csv_field("a;b"), "\"a;b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_field("=SUM(A1)"), "'=SUM(A1)");
        assert_eq!(csv_field("-50000"), "-50000");
    }
}
