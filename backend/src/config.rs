use std::env;

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    /// Optional separate URL used only for migrations (e.g. Neon's direct, non-pooled endpoint
    /// when DATABASE_URL points at the PgBouncer pooler). Defaults to DATABASE_URL.
    pub database_migration_url: Option<String>,
    /// Upper bound of the SQLx pool. Keep it well under the database's connection limit.
    pub database_max_connections: u32,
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
    /// Number of trusted proxies that append to X-Forwarded-For (Caddy: 1). The client IP is the
    /// entry this many positions from the right.
    pub trust_proxy_hops: u32,
    /// Single-value header set (overwritten) by a trusted edge with the client IP, e.g.
    /// `true-client-ip` on Render (Cloudflare). Takes precedence over X-Forwarded-For.
    pub client_ip_header: Option<String>,
    /// Log raw proxy headers with the resolved client IP (temporary, for live verification).
    pub debug_client_ip: bool,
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
            database_migration_url: get("DATABASE_MIGRATION_URL"),
            database_max_connections: parse_num(get("DATABASE_MAX_CONNECTIONS"), 10)?,
            jwt_secret,
            // BIND_ADDR wins; otherwise PORT (set by Render/Heroku-style platforms) on all interfaces.
            bind_addr: get("BIND_ADDR")
                .or_else(|| get("PORT").map(|p| format!("0.0.0.0:{}", p.trim())))
                .unwrap_or_else(|| "127.0.0.1:8090".into()),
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
            trust_proxy_hops: parse_num(get("TRUST_PROXY_HOPS"), 1)?,
            client_ip_header: client_ip_header(get("CLIENT_IP_HEADER"))?,
            debug_client_ip: get("DEBUG_CLIENT_IP").map(|v| v == "true" || v == "1").unwrap_or(false),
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

/// CLIENT_IP_HEADER must name a single-value header. Multi-hop headers are rejected: their left-most
/// entries are written by the client, so "trusting" them would let anyone pick their own IP.
fn client_ip_header(v: Option<String>) -> Result<Option<String>, String> {
    let Some(name) = v.map(|h| h.trim().to_ascii_lowercase()) else { return Ok(None) };
    if matches!(name.as_str(), "x-forwarded-for" | "forwarded" | "via") {
        return Err(format!(
            "CLIENT_IP_HEADER={name} is not allowed; use TRUST_PROXY_HOPS for X-Forwarded-For"
        ));
    }
    axum::http::HeaderName::from_bytes(name.as_bytes())
        .map_err(|_| format!("CLIENT_IP_HEADER={name} is not a valid header name"))?;
    Ok(Some(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_ip_header_validation() {
        assert_eq!(client_ip_header(None), Ok(None));
        assert_eq!(client_ip_header(Some(" True-Client-IP ".into())), Ok(Some("true-client-ip".into())));
        assert!(client_ip_header(Some("X-Forwarded-For".into())).is_err());
        assert!(client_ip_header(Some("forwarded".into())).is_err());
        assert!(client_ip_header(Some("bad header".into())).is_err());
    }
}
