// SQL rows are read into tuples; that is clearer here than one-off structs.
#![allow(clippy::type_complexity)]

pub mod audit;
pub mod auth;
pub mod config;
pub mod error;
pub mod ledger;
pub mod ratelimit;
pub mod routes;
pub mod state;
pub mod telegram;
pub mod validate;

use axum::http::{header, HeaderName, HeaderValue, Method};
use axum::routing::get;
use axum::{Json, Router};
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use state::AppState;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;
use uuid::Uuid;

pub async fn connect(database_url: &str) -> Result<PgPool, sqlx::Error> {
    let pool = PgPoolOptions::new().max_connections(20).connect(database_url).await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

/// Create or update the platform super admin from env (idempotent).
pub async fn seed_super_admin(pool: &PgPool, phone: &str, password: &str) -> Result<(), String> {
    let phone = validate::phone(phone).map_err(|e| e.to_string())?;
    let hash = auth::hash_password(password).map_err(|e| e.to_string())?;
    sqlx::query(
        "INSERT INTO users (id, phone, full_name, password_hash, is_super_admin)
         VALUES ($1, $2, 'Super Admin', $3, TRUE)
         ON CONFLICT (phone) DO UPDATE SET is_super_admin = TRUE",
    )
    .bind(Uuid::new_v4())
    .bind(&phone)
    .bind(&hash)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Content-Security-Policy for the SPA and the API. Everything is same-origin; inline `style`
/// attributes are used by a couple of components (progress bars), scripts are never inline.
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
    connect-src 'self'; font-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";

pub fn app(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(|| async { Json(serde_json::json!({ "status": "ok" })) }))
        .nest("/auth", routes::auth::router())
        .nest("/shop", routes::shop::router())
        .nest("/customers", routes::customers::router())
        .nest("/transactions", routes::transactions::router())
        .nest("/dashboard", routes::dashboard::router())
        .nest("/reports", routes::reports::router())
        .nest("/staff", routes::staff::router())
        .nest("/audit-logs", routes::audit_logs::router())
        .nest("/admin", routes::admin::router())
        .nest("/telegram", routes::telegram::router())
        .nest("/public", routes::public::router())
        // Financial data must not be stored by browsers or intermediate caches.
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ));

    let origins: Vec<HeaderValue> = state.config.cors_origins.iter().filter_map(|o| o.parse().ok()).collect();
    let cors = CorsLayer::new()
        .allow_origin(origins)
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::PATCH, Method::DELETE])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
        .allow_credentials(true);

    let mut router = Router::new().nest("/api", api);
    if let Some(dir) = state.config.static_dir.clone() {
        let index = format!("{dir}/index.html");
        router = router.fallback_service(ServeDir::new(&dir).not_found_service(ServeFile::new(index)));
    }
    router
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY")))
        .layer(SetResponseHeaderLayer::overriding(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(CSP),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("permissions-policy"),
            HeaderValue::from_static("camera=(), microphone=(), geolocation=(), payment=()"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
