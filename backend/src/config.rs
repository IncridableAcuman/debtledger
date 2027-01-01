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
        })
    }
}
