//! End-to-end API tests against a real Postgres (TEST_DATABASE_URL, default: the
//! docker-compose `qarzdaftar_test` database). Every test registers its own shop, so tests
//! are independent and can run in parallel against one database.

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use qarzdaftar::config::Config;
use qarzdaftar::state::AppState;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

/// Each #[tokio::test] has its own runtime, so each gets its own pool
/// (a pool must not outlive the runtime that created it).
async fn app() -> Router {
    app_and_pool().await.0
}

async fn app_and_pool() -> (Router, sqlx::PgPool) {
    let url = std::env::var("TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://qarz:qarz@127.0.0.1:5434/qarzdaftar_test".into());
    let pool = qarzdaftar::connect(&url).await.expect("test database unavailable (run `make db`)");
    let config = Config {
        database_url: url,
        jwt_secret: "test-secret-test-secret".into(),
        bind_addr: String::new(),
        cors_origins: vec![],
        super_admin_phone: None,
        super_admin_password: None,
        cookie_secure: false,
        static_dir: None,
    };
    (qarzdaftar::app(AppState::new(pool.clone(), config)), pool)
}

fn random_phone() -> String {
    let n = Uuid::new_v4().as_u128() % 1_000_000_000;
    format!("998{n:09}")
}

struct Resp {
    status: StatusCode,
    body: Value,
    set_cookie: Option<String>,
}

async fn call(app: &Router, method: &str, path: &str, token: Option<&str>, body: Option<Value>) -> Resp {
    call_with_cookie(app, method, path, token, body, None).await
}

async fn call_with_cookie(
    app: &Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
    cookie: Option<&str>,
) -> Resp {
    let mut req = Request::builder().method(method).uri(path);
    if let Some(t) = token {
        req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    if let Some(c) = cookie {
        req = req.header(header::COOKIE, c);
    }
    let req = match body {
        Some(b) => req.header(header::CONTENT_TYPE, "application/json").body(Body::from(b.to_string())),
        None => req.body(Body::empty()),
    }
    .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let set_cookie = res
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap().to_string());
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into()));
    Resp { status, body, set_cookie }
}

/// Registers a new shop; returns (access_token, refresh_cookie).
async fn register(app: &Router) -> (String, String) {
    let r = call(
        app,
        "POST",
        "/api/auth/register",
        None,
        Some(json!({ "shop_name": "Test do'kon", "full_name": "Ega", "phone": random_phone(), "password": "parol1234" })),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    (r.body["access_token"].as_str().unwrap().to_string(), r.set_cookie.unwrap())
}

async fn new_customer(app: &Router, token: &str, name: &str) -> String {
    let r = call(app, "POST", "/api/customers", Some(token), Some(json!({ "full_name": name }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    r.body["id"].as_str().unwrap().to_string()
}

async fn balance(app: &Router, token: &str, customer: &str) -> i64 {
    let r = call(app, "GET", &format!("/api/customers/{customer}"), Some(token), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    r.body["balance"].as_i64().unwrap()
}

#[tokio::test]
async fn debt_payment_and_reversal_flow() {
    let (app, pool) = app_and_pool().await;
    let (token, _) = register(&app).await;
    let c = new_customer(&app, &token, "Aliyev Sardor").await;

    // Debt with items: 2 kg un × 8000 + 1 yog' × 18000 + 3 kg shakar × 15000 = 79 000
    let r = call(&app, "POST", "/api/transactions/debt", Some(&token), Some(json!({
        "customer_id": c,
        "items": [
            { "name": "Un", "quantity": 2, "unit": "kg", "unit_price": 8000 },
            { "name": "Yog'", "quantity": "1", "unit": "dona", "unit_price": 18000 },
            { "name": "Shakar", "quantity": 3, "unit": "kg", "unit_price": 15000 }
        ]
    }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["amount"], 79000);
    assert_eq!(r.body["items"].as_array().unwrap().len(), 3);
    assert_eq!(balance(&app, &token, &c).await, 79000);

    // Amount that disagrees with the items is rejected.
    let r = call(&app, "POST", "/api/transactions/debt", Some(&token), Some(json!({
        "customer_id": c, "amount": 100, "items": [{ "name": "Non", "quantity": 1, "unit_price": 4000 }]
    }))).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // Plain amount debt.
    let r = call(&app, "POST", "/api/transactions/debt", Some(&token), Some(json!({ "customer_id": c, "amount": 21000 }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["balance_after"], 100000);

    // Partial payment.
    let r = call(&app, "POST", "/api/transactions/payment", Some(&token), Some(json!({ "customer_id": c, "amount": 60000, "method": "cash" }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let payment_id = r.body["id"].as_str().unwrap().to_string();
    assert_eq!(balance(&app, &token, &c).await, 40000);

    // Overpayment and bad method rejected.
    let r = call(&app, "POST", "/api/transactions/payment", Some(&token), Some(json!({ "customer_id": c, "amount": 40001, "method": "cash" }))).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = call(&app, "POST", "/api/transactions/payment", Some(&token), Some(json!({ "customer_id": c, "amount": 100, "method": "bitcoin" }))).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // Reverse the payment: balance goes back, original flagged, can't reverse twice.
    let r = call(&app, "POST", &format!("/api/transactions/{payment_id}/reverse"), Some(&token), Some(json!({ "reason": "Xato summa" }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["kind"], "reversal");
    assert_eq!(balance(&app, &token, &c).await, 100000);
    let r = call(&app, "POST", &format!("/api/transactions/{payment_id}/reverse"), Some(&token), Some(json!({ "reason": "yana" }))).await;
    assert_eq!(r.status, StatusCode::CONFLICT);

    // History is complete (nothing deleted) and newest first.
    let r = call(&app, "GET", &format!("/api/customers/{c}/transactions"), Some(&token), None).await;
    let kinds: Vec<&str> = r.body.as_array().unwrap().iter().map(|t| t["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, vec!["reversal", "payment", "debt", "debt"]);

    // The database itself refuses to delete or rewrite ledger rows.
    let del = sqlx::query("DELETE FROM transactions WHERE id = $1::uuid").bind(&payment_id).execute(&pool).await;
    assert!(del.is_err());
    let upd = sqlx::query("UPDATE transactions SET amount = 1 WHERE id = $1::uuid").bind(&payment_id).execute(&pool).await;
    assert!(upd.is_err());

    // Archive only with zero balance.
    let r = call(&app, "POST", &format!("/api/customers/{c}/archive"), Some(&token), None).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn client_id_makes_writes_idempotent() {
    let app = app().await;
    let (token, _) = register(&app).await;
    let c = new_customer(&app, &token, "Offline xaridor").await;
    let client_id = Uuid::new_v4();
    let body = json!({ "customer_id": c, "amount": 50000, "client_id": client_id });
    let a = call(&app, "POST", "/api/transactions/debt", Some(&token), Some(body.clone())).await;
    let b = call(&app, "POST", "/api/transactions/debt", Some(&token), Some(body)).await;
    assert_eq!(a.status, StatusCode::OK);
    assert_eq!(b.status, StatusCode::OK);
    assert_eq!(a.body["id"], b.body["id"]);
    assert_eq!(balance(&app, &token, &c).await, 50000);
}

#[tokio::test]
async fn concurrent_payments_never_overdraw() {
    let app = app().await;
    let (token, _) = register(&app).await;
    let c = new_customer(&app, &token, "Parallel").await;
    call(&app, "POST", "/api/transactions/debt", Some(&token), Some(json!({ "customer_id": c, "amount": 10000 }))).await;

    let mut handles = vec![];
    for _ in 0..20 {
        let (app, token, c) = (app.clone(), token.clone(), c.clone());
        handles.push(tokio::spawn(async move {
            call(&app, "POST", "/api/transactions/payment", Some(&token), Some(json!({ "customer_id": c, "amount": 1000, "method": "cash" })))
                .await
                .status
        }));
    }
    let mut ok = 0;
    for h in handles {
        if h.await.unwrap() == StatusCode::OK {
            ok += 1;
        }
    }
    assert_eq!(ok, 10);
    assert_eq!(balance(&app, &token, &c).await, 0);
}

#[tokio::test]
async fn shops_are_isolated() {
    let app = app().await;
    let (a, _) = register(&app).await;
    let (b, _) = register(&app).await;
    let c = new_customer(&app, &a, "A xaridori").await;

    assert_eq!(call(&app, "GET", &format!("/api/customers/{c}"), Some(&b), None).await.status, StatusCode::NOT_FOUND);
    let r = call(&app, "POST", "/api/transactions/debt", Some(&b), Some(json!({ "customer_id": c, "amount": 1000 }))).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = call(&app, "GET", "/api/customers", Some(&b), None).await;
    assert_eq!(r.body["total"], 0);
    // No token at all.
    assert_eq!(call(&app, "GET", "/api/customers", None, None).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn seller_permissions() {
    let app = app().await;
    let (owner, _) = register(&app).await;
    let seller_phone = random_phone();
    let r = call(&app, "POST", "/api/staff", Some(&owner), Some(json!({ "full_name": "Sotuvchi", "phone": seller_phone, "password": "sotuvchi123" }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let seller_id = r.body["user_id"].as_str().unwrap().to_string();

    let r = call(&app, "POST", "/api/auth/login", None, Some(json!({ "phone": seller_phone, "password": "sotuvchi123" }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["role"], "seller");
    let seller = r.body["access_token"].as_str().unwrap().to_string();

    let c = new_customer(&app, &seller, "Sotuvchi qo'shgan").await;
    let r = call(&app, "POST", "/api/transactions/debt", Some(&seller), Some(json!({ "customer_id": c, "amount": 5000 }))).await;
    assert_eq!(r.status, StatusCode::OK);
    let tx = r.body["id"].as_str().unwrap().to_string();
    call(&app, "POST", "/api/transactions/debt", Some(&owner), Some(json!({ "customer_id": c, "amount": 7000 }))).await;

    // Seller cannot reverse, see reports, staff or audit.
    let r = call(&app, "POST", &format!("/api/transactions/{tx}/reverse"), Some(&seller), Some(json!({ "reason": "x" }))).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    for path in ["/api/reports/summary", "/api/staff", "/api/audit-logs", "/api/admin/shops"] {
        assert_eq!(call(&app, "GET", path, Some(&seller), None).await.status, StatusCode::FORBIDDEN, "{path}");
    }
    // Seller's journal shows only their own operations; owner sees both.
    let r = call(&app, "GET", "/api/transactions", Some(&seller), None).await;
    assert_eq!(r.body["total"], 1);
    let r = call(&app, "GET", "/api/transactions", Some(&owner), None).await;
    assert_eq!(r.body["total"], 2);
    // Seller does not get the public share token.
    let r = call(&app, "GET", &format!("/api/customers/{c}"), Some(&seller), None).await;
    assert!(r.body["share_token"].is_null());

    // Deactivated seller cannot log in.
    let r = call(&app, "DELETE", &format!("/api/staff/{seller_id}"), Some(&owner), None).await;
    assert_eq!(r.status, StatusCode::OK);
    let r = call(&app, "POST", "/api/auth/login", None, Some(json!({ "phone": seller_phone, "password": "sotuvchi123" }))).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn public_statement_and_overdue() {
    let app = app().await;
    let (token, _) = register(&app).await;
    let c = new_customer(&app, &token, "Muddatli").await;
    let yesterday = (chrono::Utc::now() + chrono::Duration::hours(5) - chrono::Duration::days(1)).date_naive();
    let r = call(&app, "POST", "/api/transactions/debt", Some(&token), Some(json!({
        "customer_id": c, "amount": 30000, "due_date": yesterday, "note": "ichki izoh"
    }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);

    let r = call(&app, "GET", "/api/dashboard", Some(&token), None).await;
    assert_eq!(r.body["stats"]["overdue_count"], 1);
    assert_eq!(r.body["stats"]["overdue_amount"], 30000);
    assert_eq!(r.body["stats"]["total_debt"], 30000);
    assert_eq!(r.body["stats"]["today_debt"], 30000);
    let r = call(&app, "GET", "/api/customers?filter=overdue", Some(&token), None).await;
    assert_eq!(r.body["total"], 1);

    let r = call(&app, "GET", &format!("/api/customers/{c}"), Some(&token), None).await;
    let share = r.body["share_token"].as_str().unwrap().to_string();
    let r = call(&app, "GET", &format!("/api/public/statement/{share}"), None, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["balance"], 30000);
    assert!(!r.body.to_string().contains("ichki izoh"), "internal notes must not leak");

    // Rotating the token invalidates the old link.
    call(&app, "POST", &format!("/api/customers/{c}/share-token"), Some(&token), None).await;
    let r = call(&app, "GET", &format!("/api/public/statement/{share}"), None, None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // Pay it off -> no longer overdue.
    call(&app, "POST", "/api/transactions/payment", Some(&token), Some(json!({ "customer_id": c, "amount": 30000, "method": "card" }))).await;
    let r = call(&app, "GET", "/api/dashboard", Some(&token), None).await;
    assert_eq!(r.body["stats"]["overdue_count"], 0);
}

#[tokio::test]
async fn refresh_token_rotation() {
    let app = app().await;
    let (_, cookie) = register(&app).await;
    let r = call_with_cookie(&app, "POST", "/api/auth/refresh", None, None, Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    let new_cookie = r.set_cookie.unwrap();
    assert_ne!(new_cookie, cookie);
    // The old token was rotated out.
    let r = call_with_cookie(&app, "POST", "/api/auth/refresh", None, None, Some(&cookie)).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = call_with_cookie(&app, "POST", "/api/auth/refresh", None, None, Some(&new_cookie)).await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn reports_and_csv() {
    let app = app().await;
    let (token, _) = register(&app).await;
    let c = new_customer(&app, &token, "Hisobot; \"xaridor\"").await;
    call(&app, "POST", "/api/transactions/debt", Some(&token), Some(json!({ "customer_id": c, "amount": 80000 }))).await;
    call(&app, "POST", "/api/transactions/payment", Some(&token), Some(json!({ "customer_id": c, "amount": 30000, "method": "card" }))).await;

    let r = call(&app, "GET", "/api/reports/summary?group=month", Some(&token), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["total_debt"], 80000);
    assert_eq!(r.body["total_paid"], 30000);
    assert_eq!(r.body["by_method"][0]["method"], "card");

    let r = call(&app, "GET", "/api/reports/export/transactions.csv", Some(&token), None).await;
    assert_eq!(r.status, StatusCode::OK);
    let csv = r.body.as_str().unwrap();
    assert!(csv.contains("\"Hisobot; \"\"xaridor\"\"\""));
    assert!(csv.contains("-30000"));
}
