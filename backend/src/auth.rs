//! Password hashing, JWT access tokens, refresh tokens and the `AuthUser` extractor.

use crate::error::{AppError, AppResult};
use crate::state::AppState;
use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use base64::Engine;
use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const ACCESS_TTL_MINUTES: i64 = 15;
pub const REFRESH_TTL_DAYS: i64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Owner,
    Seller,
}

impl Role {
    pub fn parse(s: &str) -> Option<Role> {
        match s {
            "owner" => Some(Role::Owner),
            "seller" => Some(Role::Seller),
            _ => None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    pub shop: Option<Uuid>,
    pub role: Option<Role>,
    #[serde(default)]
    pub sa: bool,
    pub exp: i64,
}

pub fn hash_password(password: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::Internal(format!("hash: {e}")))
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .map(|parsed| Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok())
        .unwrap_or(false)
}

pub fn issue_access_token(
    secret: &str,
    user_id: Uuid,
    shop: Option<Uuid>,
    role: Option<Role>,
    super_admin: bool,
) -> AppResult<String> {
    let claims = Claims {
        sub: user_id,
        shop,
        role,
        sa: super_admin,
        exp: (Utc::now() + Duration::minutes(ACCESS_TTL_MINUTES)).timestamp(),
    };
    encode(&Header::default(), &claims, &EncodingKey::from_secret(secret.as_bytes()))
        .map_err(|e| AppError::Internal(format!("jwt: {e}")))
}

/// Random URL-safe token (used for refresh tokens and public share links).
pub fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(buf)
}

pub fn sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Authenticated caller, decoded from `Authorization: Bearer <jwt>`.
#[derive(Clone, Debug)]
pub struct AuthUser {
    pub user_id: Uuid,
    pub shop_id: Option<Uuid>,
    pub role: Option<Role>,
    pub super_admin: bool,
}

impl AuthUser {
    /// Shop context is required for every tenant-scoped endpoint.
    pub fn shop(&self) -> AppResult<Uuid> {
        self.shop_id.ok_or_else(|| AppError::Forbidden("Siz hech qaysi do'konga biriktirilmagansiz".into()))
    }
    pub fn is_owner(&self) -> bool {
        self.role == Some(Role::Owner)
    }
    pub fn require_owner(&self) -> AppResult<Uuid> {
        let shop = self.shop()?;
        if !self.is_owner() {
            return Err(AppError::Forbidden("Bu amal faqat do'kon egasi uchun".into()));
        }
        Ok(shop)
    }
    pub fn require_super_admin(&self) -> AppResult<()> {
        if !self.super_admin {
            return Err(AppError::forbidden());
        }
        Ok(())
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or(AppError::Unauthorized)?;
        let token = header.strip_prefix("Bearer ").ok_or(AppError::Unauthorized)?;
        let data = decode::<Claims>(
            token,
            &DecodingKey::from_secret(state.config.jwt_secret.as_bytes()),
            &Validation::default(),
        )
        .map_err(|_| AppError::Unauthorized)?;
        let c = data.claims;
        // The JWT alone is not enough: re-check the account, membership, role and shop status on
        // every request, so deactivating a seller or suspending a shop takes effect immediately
        // instead of when the (15 min) access token expires. One primary-key lookup.
        let row: Option<(bool, bool, Option<Uuid>, Option<String>, Option<bool>)> = sqlx::query_as(
            "SELECT u.is_active, u.is_super_admin, m.shop_id, m.role, s.is_active
             FROM users u
             LEFT JOIN shop_members m ON m.user_id = u.id
             LEFT JOIN shops s ON s.id = m.shop_id
             WHERE u.id = $1",
        )
        .bind(c.sub)
        .fetch_optional(&state.db)
        .await?;
        let Some((user_active, super_admin, shop_id, role, shop_active)) = row else {
            return Err(AppError::Unauthorized);
        };
        let role = role.as_deref().and_then(Role::parse);
        let still_valid = user_active
            && super_admin == c.sa
            && shop_id == c.shop
            && role == c.role
            && (shop_active != Some(false) || super_admin);
        if !still_valid {
            // The client refreshes; the refresh path re-applies the same rules.
            return Err(AppError::Unauthorized);
        }
        Ok(AuthUser { user_id: c.sub, shop_id, role, super_admin })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_roundtrip() {
        let h = hash_password("secret-pass").unwrap();
        assert!(verify_password("secret-pass", &h));
        assert!(!verify_password("wrong-pass", &h));
        assert!(!verify_password("x", "not-a-hash"));
    }

    #[test]
    fn tokens_are_random_and_hashable() {
        let a = random_token(32);
        let b = random_token(32);
        assert_ne!(a, b);
        assert_eq!(sha256_hex("abc").len(), 64);
    }
}
