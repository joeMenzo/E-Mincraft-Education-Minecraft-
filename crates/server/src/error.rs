use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use emc_core::error::{ErrorCode, SignErrorEnvelope};
use std::fmt;

/// Application error mapped to Minecraft sign-styled JSON envelopes (`docs/CONTRACTS.md` §5).
#[derive(Debug, Clone)]
pub struct AppError {
    pub code: ErrorCode,
    pub custom_body: Option<String>,
    pub locale: String,
    pub retry_after_secs: Option<u32>,
}

impl AppError {
    pub fn new(code: ErrorCode) -> Self {
        Self {
            code,
            custom_body: None,
            locale: "en".to_string(),
            retry_after_secs: None,
        }
    }

    pub fn with_message(code: ErrorCode, msg: impl Into<String>) -> Self {
        Self {
            code,
            custom_body: Some(msg.into()),
            locale: "en".to_string(),
            retry_after_secs: None,
        }
    }

    pub fn rate_limited(retry_after_secs: u32) -> Self {
        Self {
            code: ErrorCode::RateLimited,
            custom_body: None,
            locale: "en".to_string(),
            retry_after_secs: Some(retry_after_secs),
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {}",
            self.code.as_str(),
            self.custom_body.as_deref().unwrap_or("error")
        )
    }
}

impl std::error::Error for AppError {}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let trace_id = uuid::Uuid::now_v7().to_string();
        let envelope =
            SignErrorEnvelope::from_code(self.code, self.custom_body, &self.locale, trace_id);
        let status = StatusCode::from_u16(envelope.error.http_status)
            .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut resp = (status, Json(envelope)).into_response();
        if let Some(secs) = self.retry_after_secs {
            if let Ok(val) = HeaderValue::from_str(&secs.to_string()) {
                resp.headers_mut().insert(header::RETRY_AFTER, val);
            }
        }
        resp
    }
}

pub type AppResult<T> = Result<T, AppError>;
