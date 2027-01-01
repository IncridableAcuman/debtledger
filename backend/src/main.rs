use qarzdaftar::config::Config;
use qarzdaftar::state::AppState;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,tower_http=info,sqlx=warn".into()),
        )
        .init();

    let config = Config::from_env().unwrap_or_else(|e| {
        eprintln!("config error: {e}");
        std::process::exit(1);
    });
    let pool = connect_with_retry(&config).await;
    if let (Some(phone), Some(password)) = (&config.super_admin_phone, &config.super_admin_password) {
        if let Err(e) = qarzdaftar::seed_super_admin(&pool, phone, password).await {
            tracing::warn!("super admin seed failed: {e}");
        }
    }
    let addr = config.bind_addr.clone();
    let mut state = AppState::new(pool, config);
    if let Some(token) = state.config.telegram_bot_token.clone() {
        match qarzdaftar::telegram::Telegram::connect(&state.config.telegram_api_base, &token).await {
            Ok(tg) => {
                state = state.with_telegram(tg);
                qarzdaftar::telegram::jobs::spawn_all(state.clone());
            }
            Err(e) => tracing::error!("Telegram disabled: could not connect to bot ({e})"),
        }
    } else {
        tracing::info!("Telegram disabled (TELEGRAM_BOT_TOKEN not set)");
    }
    let app = qarzdaftar::app(state);
    let listener = tokio::net::TcpListener::bind(&addr).await.expect("bind failed");
    tracing::info!("QarzDaftar API listening on http://{addr}");
    axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>())
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("server error");
}

/// The database may be briefly unreachable at boot (Neon compute waking up, network blips during
/// a deploy). Each attempt already waits up to the pool's 30 s acquire timeout; give up after
/// five attempts (~3 minutes) so a broken DATABASE_URL fails the deploy instead of hanging it.
async fn connect_with_retry(config: &Config) -> sqlx::PgPool {
    let mut delay = std::time::Duration::from_secs(1);
    for attempt in 1..=5 {
        match qarzdaftar::connect_with(
            &config.database_url,
            config.database_migration_url.as_deref(),
            config.database_max_connections,
        )
        .await
        {
            Ok(pool) => return pool,
            Err(e) if attempt < 5 => {
                tracing::warn!("database not ready (attempt {attempt}/5): {e}; retrying in {delay:?}");
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(std::time::Duration::from_secs(20));
            }
            Err(e) => {
                eprintln!("database connection/migration failed: {e}");
                std::process::exit(1);
            }
        }
    }
    unreachable!()
}

/// Ctrl+C locally, SIGTERM from Docker/Render: stop accepting connections and finish in-flight requests.
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("shutdown signal received, draining connections");
}
