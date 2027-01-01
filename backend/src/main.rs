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
    let pool = qarzdaftar::connect(&config.database_url).await.expect("database connection/migration failed");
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
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .expect("server error");
}
