#![allow(dead_code)]
//! Shared helpers for end-to-end API tests against a real Postgres (TEST_DATABASE_URL, default: the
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
pub async fn app() -> Router {
    app_and_pool().await.0
}

pub async fn app_and_pool() -> (Router, sqlx::PgPool) {
    let (state, pool) = state_and_pool().await;
    (qarzdaftar::app(state), pool)
}

pub async fn state_and_pool() -> (AppState, sqlx::PgPool) {
    let url = std::env::var("TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://qarz:qarz@127.0.0.1:5434/qarzdaftar_test".into());
    let pool = qarzdaftar::connect(&url).await.expect("test database unavailable (run `make db`)");
    let config = Config {
        database_url: url,
        database_migration_url: None,
        database_max_connections: 20,
        jwt_secret: "test-secret-test-secret".into(),
        bind_addr: String::new(),
        cors_origins: vec![],
        super_admin_phone: None,
        super_admin_password: None,
        cookie_secure: false,
        static_dir: None,
        telegram_bot_token: None,
        telegram_api_base: String::new(),
        public_url: None,
        trust_proxy: false,
        trust_proxy_hops: 1,
        client_ip_header: None,
        debug_client_ip: false,
        auth_rate_limit_per_ip: 30,
        public_rate_limit_per_ip: 120,
    };
    (AppState::new(pool.clone(), config), pool)
}

pub fn random_phone() -> String {
    let n = Uuid::new_v4().as_u128() % 1_000_000_000;
    format!("998{n:09}")
}

pub struct Resp {
    pub status: StatusCode,
    pub body: Value,
    pub set_cookie: Option<String>,
}

pub async fn call(app: &Router, method: &str, path: &str, token: Option<&str>, body: Option<Value>) -> Resp {
    call_with_cookie(app, method, path, token, body, None).await
}

pub async fn call_with_cookie(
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
    let body = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into()));
    Resp { status, body, set_cookie }
}

/// Registers a new shop; returns (access_token, refresh_cookie).
pub async fn register(app: &Router) -> (String, String) {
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

pub async fn new_customer(app: &Router, token: &str, name: &str) -> String {
    let r = call(app, "POST", "/api/customers", Some(token), Some(json!({ "full_name": name }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    r.body["id"].as_str().unwrap().to_string()
}

pub async fn balance(app: &Router, token: &str, customer: &str) -> i64 {
    let r = call(app, "GET", &format!("/api/customers/{customer}"), Some(token), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    r.body["balance"].as_i64().unwrap()
}
