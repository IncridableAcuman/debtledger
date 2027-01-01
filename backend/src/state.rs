use crate::config::Config;
use crate::ratelimit::Limiter;
use crate::telegram::Telegram;
use sqlx::PgPool;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<Config>,
    /// Failed logins per phone number.
    pub login_limiter: Arc<Limiter>,
    /// None when TELEGRAM_BOT_TOKEN is not configured.
    pub telegram: Option<Arc<Telegram>>,
}

impl AppState {
    pub fn new(db: PgPool, config: Config) -> Self {
        Self {
            db,
            config: Arc::new(config),
            login_limiter: Arc::new(Limiter::new(10, Duration::from_secs(15 * 60))),
            telegram: None,
        }
    }

    pub fn with_telegram(mut self, tg: Telegram) -> Self {
        self.telegram = Some(Arc::new(tg));
        self
    }
}
