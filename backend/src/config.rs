use std::env;

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub jwt_secret: String,
    pub bind_addr: String,
    pub cors_origins: Vec<String>,
    pub super_admin_phone: Option<String>,
    pub super_admin_password: Option<String>,
    pub cookie_secure: bool,
    pub static_dir: Option<String>,
    /// Telegram bot token from @BotFather. Telegram features are off when unset.
    pub telegram_bot_token: Option<String>,
    /// Override for tests (mock server). Default: https://api.telegram.org
    pub telegram_api_base: String,
    /// Public site URL (e.g. https://qarzdaftar.uz), used for statement links in messages.
    pub public_url: Option<String>,
    /// Behind a reverse proxy that sets X-Forwarded-For (Caddy): take the client IP from it.
    pub trust_proxy: bool,
    /// Login + registration requests allowed per client IP per 15 minutes.
    pub auth_rate_limit_per_ip: u32,
    /// Public statement requests allowed per client IP per minute.
    pub public_rate_limit_per_ip: u32,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let get = |k: &str| env::var(k).ok().filter(|v| !v.trim().is_empty());
        let jwt_secret = get("JWT_SECRET").ok_or("JWT_SECRET is required")?;
        if jwt_secret.len() < 16 {
            return Err("JWT_SECRET must be at least 16 characters".into());
        }
        Ok(Self {
            database_url: get("DATABASE_URL").ok_or("DATABASE_URL is required")?,
            jwt_secret,
            bind_addr: get("BIND_ADDR").unwrap_or_else(|| "127.0.0.1:8090".into()),
            cors_origins: get("CORS_ORIGINS")
                .map(|s| s.split(',').map(|o| o.trim().to_string()).filter(|o| !o.is_empty()).collect())
                .unwrap_or_default(),
            super_admin_phone: get("SUPER_ADMIN_PHONE"),
            super_admin_password: get("SUPER_ADMIN_PASSWORD"),
            cookie_secure: get("COOKIE_SECURE").map(|v| v == "true" || v == "1").unwrap_or(false),
            static_dir: get("STATIC_DIR"),
            telegram_bot_token: get("TELEGRAM_BOT_TOKEN"),
            telegram_api_base: get("TELEGRAM_API_BASE").unwrap_or_else(|| "https://api.telegram.org".into()),
            public_url: get("PUBLIC_URL").map(|u| u.trim_end_matches('/').to_string()),
            trust_proxy: get("TRUST_PROXY").map(|v| v == "true" || v == "1").unwrap_or(false),
            auth_rate_limit_per_ip: parse_num(get("AUTH_RATE_LIMIT_PER_IP"), 30)?,
            public_rate_limit_per_ip: parse_num(get("PUBLIC_RATE_LIMIT_PER_IP"), 120)?,
        })
    }
}

fn parse_num(v: Option<String>, default: u32) -> Result<u32, String> {
    match v {
        None => Ok(default),
        Some(s) => {
            s.trim().parse::<u32>().ok().filter(|n| *n > 0).ok_or_else(|| format!("invalid number: {s}"))
        }
    }
}
