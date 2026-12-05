use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;
use thiserror::Error;

/// All 24 sign-styled error codes defined in `docs/CONTRACTS.md` §5.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    DocumentTooLarge,
    PageLimitExceeded,
    CorruptOrInvalidPdf,
    PasswordRequired,
    InvalidPdfPassword,
    ScannedPdfOcrUnavailable,
    ScannedPdfOcrFailed,
    NonTextDocument,
    EncodingCorrupt,
    ContentPolicyRefusal,
    Unauthenticated,
    Forbidden,
    GuardianRequiresDiamondPickaxe,
    InsightCrystalRequiresIron,
    RegionLocked,
    NotFound,
    RevisionConflict,
    InvalidAttemptNonce,
    SourceDeletedRebuildUnavailable,
    ValidationFailed,
    PlanUploadLimitReached,
    PaymentRequired,
    RateLimited,
    LlmStageTimeout,
    ManifestValidationFailed,
    Internal,
}

impl ErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DocumentTooLarge => "DOCUMENT_TOO_LARGE",
            Self::PageLimitExceeded => "PAGE_LIMIT_EXCEEDED",
            Self::CorruptOrInvalidPdf => "CORRUPT_OR_INVALID_PDF",
            Self::PasswordRequired => "PASSWORD_REQUIRED",
            Self::InvalidPdfPassword => "INVALID_PDF_PASSWORD",
            Self::ScannedPdfOcrUnavailable => "SCANNED_PDF_OCR_UNAVAILABLE",
            Self::ScannedPdfOcrFailed => "SCANNED_PDF_OCR_FAILED",
            Self::NonTextDocument => "NON_TEXT_DOCUMENT",
            Self::EncodingCorrupt => "ENCODING_CORRUPT",
            Self::ContentPolicyRefusal => "CONTENT_POLICY_REFUSAL",
            Self::Unauthenticated => "UNAUTHENTICATED",
            Self::Forbidden => "FORBIDDEN",
            Self::GuardianRequiresDiamondPickaxe => "GUARDIAN_REQUIRES_DIAMOND_PICKAXE",
            Self::InsightCrystalRequiresIron => "INSIGHT_CRYSTAL_REQUIRES_IRON",
            Self::RegionLocked => "REGION_LOCKED",
            Self::NotFound => "NOT_FOUND",
            Self::RevisionConflict => "REVISION_CONFLICT",
            Self::InvalidAttemptNonce => "INVALID_ATTEMPT_NONCE",
            Self::SourceDeletedRebuildUnavailable => "SOURCE_DELETED_REBUILD_UNAVAILABLE",
            Self::ValidationFailed => "VALIDATION_FAILED",
            Self::PlanUploadLimitReached => "PLAN_UPLOAD_LIMIT_REACHED",
            Self::PaymentRequired => "PAYMENT_REQUIRED",
            Self::RateLimited => "RATE_LIMITED",
            Self::LlmStageTimeout => "LLM_STAGE_TIMEOUT",
            Self::ManifestValidationFailed => "MANIFEST_VALIDATION_FAILED",
            Self::Internal => "INTERNAL",
        }
    }

    pub const fn http_status(self) -> u16 {
        match self {
            Self::ValidationFailed => 400,
            Self::Unauthenticated => 401,
            Self::PaymentRequired => 402,
            Self::Forbidden
            | Self::GuardianRequiresDiamondPickaxe
            | Self::InsightCrystalRequiresIron
            | Self::RegionLocked
            | Self::PlanUploadLimitReached => 403,
            Self::NotFound => 404,
            Self::RevisionConflict
            | Self::InvalidAttemptNonce
            | Self::SourceDeletedRebuildUnavailable => 409,
            Self::DocumentTooLarge => 413,
            Self::PageLimitExceeded
            | Self::CorruptOrInvalidPdf
            | Self::PasswordRequired
            | Self::InvalidPdfPassword
            | Self::ScannedPdfOcrUnavailable
            | Self::ScannedPdfOcrFailed
            | Self::NonTextDocument
            | Self::EncodingCorrupt
            | Self::ContentPolicyRefusal => 422,
            Self::RateLimited => 429,
            Self::LlmStageTimeout | Self::ManifestValidationFailed | Self::Internal => 500,
        }
    }

    pub const fn retryable(self) -> bool {
        matches!(
            self,
            Self::PasswordRequired
                | Self::InvalidPdfPassword
                | Self::RevisionConflict
                | Self::InvalidAttemptNonce
                | Self::RateLimited
                | Self::LlmStageTimeout
                | Self::ManifestValidationFailed
                | Self::Internal
        )
    }

    pub const fn suggested_action(self) -> Option<&'static str> {
        match self {
            Self::DocumentTooLarge => Some("compress_or_split"),
            Self::PageLimitExceeded => Some("split_pdf"),
            Self::CorruptOrInvalidPdf | Self::EncodingCorrupt | Self::ContentPolicyRefusal => {
                Some("choose_another_file")
            }
            Self::PasswordRequired | Self::InvalidPdfPassword => Some("enter_password"),
            Self::ScannedPdfOcrUnavailable | Self::ScannedPdfOcrFailed => Some("upload_text_pdf"),
            Self::NonTextDocument => Some("cancel"),
            Self::Unauthenticated => Some("sign_in"),
            Self::GuardianRequiresDiamondPickaxe => Some("keep_mastering"),
            Self::InsightCrystalRequiresIron => Some("keep_learning"),
            Self::RegionLocked => Some("learn_previous_region"),
            Self::RevisionConflict => Some("refetch_progress"),
            Self::InvalidAttemptNonce => Some("refetch_quiz"),
            Self::SourceDeletedRebuildUnavailable => Some("reopen"),
            Self::RateLimited => Some("wait"),
            Self::PlanUploadLimitReached => Some("upgrade_plan"),
            Self::PaymentRequired => Some("complete_checkout"),
            Self::LlmStageTimeout | Self::ManifestValidationFailed => Some("retry_build"),
            Self::Internal => Some("retry"),
            Self::Forbidden | Self::NotFound | Self::ValidationFailed => None,
        }
    }

    pub fn localized_copy(self, locale: &str) -> (String, String) {
        self.localized_strings(locale)
    }

    pub fn localized_strings(self, locale: &str) -> (String, String) {
        let catalog = match locale {
            "ar" => ar_catalog(),
            _ => en_catalog(),
        };
        if let Some(entry) = catalog.errors.get(self.as_str()) {
            (entry.sign_title.clone(), entry.sign_body.clone())
        } else {
            (
                "Workshop Notice".to_string(),
                format!("Error code: {}", self.as_str()),
            )
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
struct LocaleCatalog {
    errors: HashMap<String, SignCopy>,
}

#[derive(Clone, Debug, Deserialize)]
struct SignCopy {
    sign_title: String,
    sign_body: String,
}

fn en_catalog() -> &'static LocaleCatalog {
    static EN: OnceLock<LocaleCatalog> = OnceLock::new();
    EN.get_or_init(|| {
        let raw = include_str!("../locales/en.json");
        serde_json::from_str(raw).unwrap_or_else(|_| LocaleCatalog {
            errors: HashMap::new(),
        })
    })
}

fn ar_catalog() -> &'static LocaleCatalog {
    static AR: OnceLock<LocaleCatalog> = OnceLock::new();
    AR.get_or_init(|| {
        let raw = include_str!("../locales/ar.json");
        serde_json::from_str(raw).unwrap_or_else(|_| LocaleCatalog {
            errors: HashMap::new(),
        })
    })
}

/// Sign-styled error payload (`docs/CONTRACTS.md` §5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignErrorDetail {
    pub code: String,
    pub http_status: u16,
    pub sign_title: String,
    pub sign_body: String,
    pub retryable: bool,
    pub suggested_action: Option<String>,
    pub trace_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignErrorEnvelope {
    pub error: SignErrorDetail,
}

impl SignErrorEnvelope {
    pub fn from_code(
        code: ErrorCode,
        custom_body: Option<String>,
        locale: &str,
        trace_id: impl Into<String>,
    ) -> Self {
        let (sign_title, default_body) = code.localized_strings(locale);
        Self {
            error: SignErrorDetail {
                code: code.as_str().to_string(),
                http_status: code.http_status(),
                sign_title,
                sign_body: custom_body.unwrap_or(default_body),
                retryable: code.retryable(),
                suggested_action: code.suggested_action().map(str::to_string),
                trace_id: trace_id.into(),
            },
        }
    }
}

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("{code:?}: {message}")]
    Domain { code: ErrorCode, message: String },
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}
