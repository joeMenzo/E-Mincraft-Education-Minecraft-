use crate::error::{AppError, AppResult};
use crate::state::AppState;
use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::extract::FromRequestParts;
use axum::http::header;
use axum::http::request::Parts;
use chrono::{DateTime, Utc};
use emc_core::{Clock, ErrorCode, OffsetClock};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const TOKEN_TTL_SECS: u64 = 60 * 60 * 24 * 30; // 30 days

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtClaims {
    pub sub: Uuid,
    pub auth_kind: String,
    pub exp: usize,
    pub iat: usize,
    #[serde(default)]
    pub ver: u64,
}

#[derive(Debug, Clone)]
pub struct AuthContext {
    pub user_id: Uuid,
    pub auth_kind: String,
    pub clock_offset_secs: i64,
    pub raw_token: String,
}

impl AuthContext {
    pub fn now_utc(&self) -> DateTime<Utc> {
        OffsetClock {
            offset_secs: self.clock_offset_secs,
        }
        .now_utc()
    }
}

pub fn issue_jwt(user_id: Uuid, auth_kind: &str, secret: &str) -> AppResult<String> {
    issue_jwt_with_version(user_id, auth_kind, 0, secret)
}

pub fn issue_jwt_with_version(
    user_id: Uuid,
    auth_kind: &str,
    session_version: u64,
    secret: &str,
) -> AppResult<String> {
    let now = Utc::now().timestamp().max(0) as usize;
    let claims = JwtClaims {
        sub: user_id,
        auth_kind: auth_kind.to_string(),
        iat: now,
        exp: now + (TOKEN_TTL_SECS as usize),
        ver: session_version,
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|_| AppError::new(ErrorCode::Internal))
}

pub fn verify_jwt(token: &str, secret: &str) -> AppResult<JwtClaims> {
    let data = decode::<JwtClaims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(),
    )
    .map_err(|_| AppError::new(ErrorCode::Unauthenticated))?;
    Ok(data.claims)
}

pub fn hash_password_argon2(password: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    argon2
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| AppError::new(ErrorCode::Internal))
}

pub fn verify_password_argon2(password: &str, hash_str: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash_str) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

#[axum::async_trait]
impl FromRequestParts<AppState> for AuthContext {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| AppError::new(ErrorCode::Unauthenticated))?;

        let token = auth_header
            .strip_prefix("Bearer ")
            .or_else(|| auth_header.strip_prefix("bearer "))
            .ok_or_else(|| AppError::new(ErrorCode::Unauthenticated))?
            .trim();

        if state.inner.revoked_tokens.read().contains(token) {
            return Err(AppError::new(ErrorCode::Unauthenticated));
        }

        let claims = verify_jwt(token, &state.config.jwt_secret)?;

        // Check if user account was deleted or session was invalidated (e.g. password reset)
        if let Some(u) = state.inner.users.read().get(&claims.sub) {
            if u.deleted_at.is_some() || u.session_version != claims.ver {
                return Err(AppError::new(ErrorCode::Unauthenticated));
            }
        }

        // ADR-006 / INC-05: Support injectable debug clock offset header in non-production environments
        let clock_offset_secs = if !state.config.is_production() {
            parts
                .headers
                .get("x-emc-debug-clock-offset-secs")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0)
        } else {
            0
        };

        Ok(AuthContext {
            user_id: claims.sub,
            auth_kind: claims.auth_kind,
            clock_offset_secs,
            raw_token: token.to_string(),
        })
    }
}
