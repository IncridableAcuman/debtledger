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
use sqlx::{Connection, PgConnection, PgPool};
use state::AppState;
use std::time::Duration;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::{SetResponseHeader, SetResponseHeaderLayer};
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;
use uuid::Uuid;

/// Connect and apply migrations (tests and local development).
pub async fn connect(database_url: &str) -> Result<PgPool, sqlx::Error> {
    connect_with(database_url, None, 20).await
}

/// Connect with production pool settings and apply migrations.
///
/// Tuned for serverless Postgres (Neon): the compute may be suspended, so the first acquire can
/// take a few seconds (long acquire timeout); idle connections are dropped before the server or
/// pooler closes them, and every connection is pinged before use (SQLx default).
/// `migration_url` runs migrations over a separate direct connection: SQLx takes a session-level
/// advisory lock, which is not safe through a transaction-mode pooler (PgBouncer).
pub async fn connect_with(
    database_url: &str,
    migration_url: Option<&str>,
    max_connections: u32,
) -> Result<PgPool, sqlx::Error> {
    let pool = PgPoolOptions::new()
        .max_connections(max_connections)
        .min_connections(0)
        .acquire_timeout(Duration::from_secs(30))
        .idle_timeout(Some(Duration::from_secs(240)))
        .max_lifetime(Some(Duration::from_secs(30 * 60)))
        .connect(database_url)
        .await?;
    match migration_url {
        Some(url) => {
            let mut conn = PgConnection::connect(url).await?;
            sqlx::migrate!("./migrations").run(&mut conn).await?;
            conn.close().await?;
        }
        None => sqlx::migrate!("./migrations").run(&pool).await?,
    }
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
        // Unknown API paths are JSON 404s, not the SPA's index.html.
        .fallback(|| async { error::AppError::NotFound("Topilmadi".into()) })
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
        // Vite's hashed bundles never change under the same name: cache them for a year.
        let assets = SetResponseHeader::overriding(
            ServeDir::new(format!("{dir}/assets")),
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=31536000, immutable"),
        );
        // index.html, sw.js, manifest: always revalidate so a new deploy is picked up immediately.
        let spa = SetResponseHeader::if_not_present(
            ServeDir::new(&dir).fallback(ServeFile::new(index)),
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-cache"),
        );
        router = router.nest_service("/assets", assets).fallback_service(spa);
    }
    if state.config.cookie_secure {
        // Served over HTTPS only (Render / Caddy terminate TLS): tell browsers never to downgrade.
        router = router.layer(SetResponseHeaderLayer::overriding(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        ));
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
        // No request may hold a worker (and a DB connection) forever; answers 408 on expiry.
        .layer(TimeoutLayer::with_status_code(
            axum::http::StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(60),
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
