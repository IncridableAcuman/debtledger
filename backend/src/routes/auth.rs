use crate::audit;
use crate::auth::{self, AuthUser, Role};
use crate::error::{AppError, AppResult};
use crate::ratelimit::ClientIp;
use crate::state::AppState;
use crate::validate;
use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

const REFRESH_COOKIE: &str = "qd_refresh";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/register", post(register))
        .route("/login", post(login))
        .route("/refresh", post(refresh))
        .route("/logout", post(logout))
        .route("/me", get(me))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct UserDto {
    pub id: Uuid,
    pub full_name: String,
    pub phone: String,
    pub is_super_admin: bool,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct ShopDto {
    pub id: Uuid,
    pub name: String,
    pub address: Option<String>,
    pub phone: Option<String>,
    pub plan: String,
    pub is_active: bool,
    pub tg_notify_transactions: bool,
    pub tg_reminders_enabled: bool,
    pub tg_reminder_days: i32,
    pub tg_daily_summary: bool,
}

pub const SHOP_COLUMNS: &str =
    "id, name, address, phone, plan, is_active, tg_notify_transactions, tg_reminders_enabled, tg_reminder_days, tg_daily_summary";

#[derive(sqlx::FromRow)]
struct MembershipRow {
    #[sqlx(flatten)]
    shop: ShopDto,
    role: String,
}

#[derive(Serialize)]
pub struct SessionDto {
    pub access_token: String,
    pub user: UserDto,
    pub shop: Option<ShopDto>,
    pub role: Option<Role>,
}

#[derive(Serialize)]
pub struct MeDto {
    pub user: UserDto,
    pub shop: Option<ShopDto>,
    pub role: Option<Role>,
}

#[derive(Deserialize)]
struct RegisterReq {
    shop_name: String,
    full_name: String,
    phone: String,
    password: String,
}

#[derive(Deserialize)]
struct LoginReq {
    phone: String,
    password: String,
}

async fn load_membership(conn: &mut PgConnection, user_id: Uuid) -> AppResult<Option<(ShopDto, Role)>> {
    let row: Option<MembershipRow> = sqlx::query_as(
        "SELECT s.id, s.name, s.address, s.phone, s.plan, s.is_active, s.tg_notify_transactions,
                s.tg_reminders_enabled, s.tg_reminder_days, s.tg_daily_summary, m.role
         FROM shop_members m JOIN shops s ON s.id = m.shop_id WHERE m.user_id = $1",
    )
    .bind(user_id)
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|r| (r.shop, Role::parse(&r.role).unwrap_or(Role::Seller))))
}

/// Issue access token + rotate a fresh refresh token into the cookie jar.
async fn start_session(
    state: &AppState,
    conn: &mut PgConnection,
    jar: CookieJar,
    user: UserDto,
) -> AppResult<(CookieJar, Json<SessionDto>)> {
    let membership = load_membership(&mut *conn, user.id).await?;
    if let Some((shop, _)) = &membership {
        if !shop.is_active && !user.is_super_admin {
            return Err(AppError::Forbidden(
                "Do'kon faoliyati to'xtatilgan. Administratorga murojaat qiling".into(),
            ));
        }
    }
    let (shop, role) = match membership {
        Some((s, r)) => (Some(s), Some(r)),
        None => (None, None),
    };
    let access_token = auth::issue_access_token(
        &state.config.jwt_secret,
        user.id,
        shop.as_ref().map(|s| s.id),
        role,
        user.is_super_admin,
    )?;

    let refresh = auth::random_token(32);
    sqlx::query("INSERT INTO refresh_tokens (id, user_id, token_hash, expires_at) VALUES ($1, $2, $3, $4)")
        .bind(Uuid::new_v4())
        .bind(user.id)
        .bind(auth::sha256_hex(&refresh))
        .bind(Utc::now() + Duration::days(auth::REFRESH_TTL_DAYS))
        .execute(&mut *conn)
        .await?;

    let cookie = Cookie::build((REFRESH_COOKIE, refresh))
        .http_only(true)
        .secure(state.config.cookie_secure)
        .same_site(SameSite::Strict)
        .path("/api/auth")
        .max_age(time_days(auth::REFRESH_TTL_DAYS))
        .build();
    Ok((jar.add(cookie), Json(SessionDto { access_token, user, shop, role })))
}

fn time_days(days: i64) -> time::Duration {
    time::Duration::days(days)
}

async fn register(
    State(state): State<AppState>,
    ip: ClientIp,
    jar: CookieJar,
    Json(req): Json<RegisterReq>,
) -> AppResult<(CookieJar, Json<SessionDto>)> {
    ip.check(&state.auth_ip_limiter)?;
    let shop_name = validate::required(&req.shop_name, "Do'kon nomi", 120)?;
    let full_name = validate::required(&req.full_name, "Ism-familiya", 120)?;
    let phone = validate::phone(&req.phone)?;
    validate::password(&req.password)?;
    let hash = auth::hash_password(&req.password)?;

    let mut tx = state.db.begin().await?;
    let exists: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM users WHERE phone = $1").bind(&phone).fetch_optional(&mut *tx).await?;
    if exists.is_some() {
        return Err(AppError::Conflict("Bu telefon raqami bilan foydalanuvchi ro'yxatdan o'tgan".into()));
    }
    let user_id = Uuid::new_v4();
    let shop_id = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, phone, full_name, password_hash) VALUES ($1, $2, $3, $4)")
        .bind(user_id)
        .bind(&phone)
        .bind(&full_name)
        .bind(&hash)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO shops (id, name, phone) VALUES ($1, $2, $3)")
        .bind(shop_id)
        .bind(&shop_name)
        .bind(&phone)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO shop_members (shop_id, user_id, role) VALUES ($1, $2, 'owner')")
        .bind(shop_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    audit::record(
        &mut tx,
        Some(shop_id),
        Some(user_id),
        "shop.register",
        "shop",
        Some(shop_id),
        json!({ "name": shop_name }),
    )
    .await?;

    let user = UserDto { id: user_id, full_name, phone, is_super_admin: false };
    let result = start_session(&state, &mut tx, jar, user).await?;
    tx.commit().await?;
    Ok(result)
}

async fn login(
    State(state): State<AppState>,
    ip: ClientIp,
    jar: CookieJar,
    Json(req): Json<LoginReq>,
) -> AppResult<(CookieJar, Json<SessionDto>)> {
    ip.check(&state.auth_ip_limiter)?;
    let invalid = || AppError::BadRequest("Telefon raqami yoki parol noto'g'ri".into());
    let phone = validate::phone(&req.phone).map_err(|_| invalid())?;
    if state.login_limiter.is_blocked(&phone) {
        return Err(AppError::TooManyRequests(
            "Juda ko'p urinish. 15 daqiqadan so'ng qayta urinib ko'ring".into(),
        ));
    }
    let mut conn = state.db.acquire().await?;
    let row: Option<(Uuid, String, String, bool, bool)> = sqlx::query_as(
        "SELECT id, full_name, password_hash, is_super_admin, is_active FROM users WHERE phone = $1",
    )
    .bind(&phone)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((id, full_name, hash, is_super_admin, is_active)) = row else {
        // Spend comparable time to avoid user enumeration by timing.
        let _ = auth::verify_password(
            &req.password,
            "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHQ$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        );
        state.login_limiter.hit(&phone);
        return Err(invalid());
    };
    if !auth::verify_password(&req.password, &hash) {
        state.login_limiter.hit(&phone);
        return Err(invalid());
    }
    state.login_limiter.reset(&phone);
    if !is_active {
        return Err(AppError::Forbidden("Hisobingiz bloklangan".into()));
    }
    start_session(&state, &mut conn, jar, UserDto { id, full_name, phone, is_super_admin }).await
}

async fn refresh(State(state): State<AppState>, jar: CookieJar) -> AppResult<(CookieJar, Json<SessionDto>)> {
    let token = jar.get(REFRESH_COOKIE).map(|c| c.value().to_string()).ok_or(AppError::Unauthorized)?;
    let token_hash = auth::sha256_hex(&token);
    let mut tx = state.db.begin().await?;
    // Rotation: the presented token is revoked atomically; reuse of a revoked token fails.
    let row: Option<(Uuid,)> = sqlx::query_as(
        "UPDATE refresh_tokens SET revoked_at = now(), replaced_at = now()
         WHERE token_hash = $1 AND revoked_at IS NULL AND expires_at > now()
         RETURNING user_id",
    )
    .bind(&token_hash)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((user_id,)) = row else {
        detect_reuse(&mut tx, &token_hash).await?;
        tx.commit().await?;
        return Err(AppError::Unauthorized);
    };
    let user: Option<(Uuid, String, String, bool, bool)> =
        sqlx::query_as("SELECT id, full_name, phone, is_super_admin, is_active FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some((id, full_name, phone, is_super_admin, true)) = user else {
        return Err(AppError::Unauthorized);
    };
    let result =
        start_session(&state, &mut tx, jar, UserDto { id, full_name, phone, is_super_admin }).await?;
    tx.commit().await?;
    Ok(result)
}

/// Seconds during which presenting a just-rotated token is treated as a benign race (two requests
/// refreshing at the same moment) rather than theft.
const REUSE_GRACE_SECONDS: i32 = 30;

/// A refresh token that was already rotated is being presented again. Either the legitimate client
/// or an attacker holds a stale copy, and we cannot tell which: revoke every session of the user
/// (OWASP refresh-token reuse detection) and record it in the audit log.
async fn detect_reuse(conn: &mut PgConnection, token_hash: &str) -> AppResult<()> {
    let reused: Option<(Uuid,)> = sqlx::query_as(
        "SELECT user_id FROM refresh_tokens
         WHERE token_hash = $1 AND replaced_at IS NOT NULL
           AND replaced_at < now() - make_interval(secs => $2)",
    )
    .bind(token_hash)
    .bind(REUSE_GRACE_SECONDS)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((user_id,)) = reused else { return Ok(()) };
    let revoked =
        sqlx::query("UPDATE refresh_tokens SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL")
            .bind(user_id)
            .execute(&mut *conn)
            .await?
            .rows_affected();
    let shop: Option<(Uuid,)> = sqlx::query_as("SELECT shop_id FROM shop_members WHERE user_id = $1")
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?;
    tracing::warn!(%user_id, revoked, "refresh token reuse detected; all sessions revoked");
    audit::record(
        conn,
        shop.map(|s| s.0),
        Some(user_id),
        "auth.refresh_token_reuse",
        "user",
        Some(user_id),
        json!({ "revoked_sessions": revoked }),
    )
    .await?;
    Ok(())
}

async fn logout(
    State(state): State<AppState>,
    jar: CookieJar,
) -> AppResult<(CookieJar, Json<serde_json::Value>)> {
    if let Some(c) = jar.get(REFRESH_COOKIE) {
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = now() WHERE token_hash = $1 AND revoked_at IS NULL",
        )
        .bind(auth::sha256_hex(c.value()))
        .execute(&state.db)
        .await?;
    }
    let removal = Cookie::build((REFRESH_COOKIE, "")).path("/api/auth").build();
    Ok((jar.remove(removal), Json(json!({ "ok": true }))))
}

async fn me(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<MeDto>> {
    let mut conn = state.db.acquire().await?;
    let u: UserDto = sqlx::query_as("SELECT id, full_name, phone, is_super_admin FROM users WHERE id = $1")
        .bind(user.user_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(AppError::Unauthorized)?;
    let membership = load_membership(&mut conn, user.user_id).await?;
    let (shop, role) = match membership {
        Some((s, r)) => (Some(s), Some(r)),
        None => (None, None),
    };
    Ok(Json(MeDto { user: u, shop, role }))
}
