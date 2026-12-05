use emc_core::error::{ErrorCode, SignErrorEnvelope};

#[test]
fn test_en_and_ar_locale_catalogs_cover_all_24_error_codes() {
    let all_codes = [
        ErrorCode::DocumentTooLarge,
        ErrorCode::PageLimitExceeded,
        ErrorCode::CorruptOrInvalidPdf,
        ErrorCode::PasswordRequired,
        ErrorCode::InvalidPdfPassword,
        ErrorCode::ScannedPdfOcrUnavailable,
        ErrorCode::ScannedPdfOcrFailed,
        ErrorCode::NonTextDocument,
        ErrorCode::EncodingCorrupt,
        ErrorCode::ContentPolicyRefusal,
        ErrorCode::Unauthenticated,
        ErrorCode::Forbidden,
        ErrorCode::GuardianRequiresDiamondPickaxe,
        ErrorCode::InsightCrystalRequiresIron,
        ErrorCode::RegionLocked,
        ErrorCode::NotFound,
        ErrorCode::RevisionConflict,
        ErrorCode::InvalidAttemptNonce,
        ErrorCode::SourceDeletedRebuildUnavailable,
        ErrorCode::ValidationFailed,
        ErrorCode::PlanUploadLimitReached,
        ErrorCode::PaymentRequired,
        ErrorCode::RateLimited,
        ErrorCode::LlmStageTimeout,
        ErrorCode::ManifestValidationFailed,
        ErrorCode::Internal,
    ];

    for code in all_codes {
        let en = SignErrorEnvelope::from_code(code, None, "en", "trace-1");
        let ar = SignErrorEnvelope::from_code(code, None, "ar", "trace-2");
        assert!(!en.error.sign_title.is_empty());
        assert!(!en.error.sign_body.is_empty());
        assert!(!ar.error.sign_title.is_empty());
        assert!(!ar.error.sign_body.is_empty());
        assert_ne!(en.error.sign_title, "Workshop Notice");
        assert_ne!(ar.error.sign_title, "Workshop Notice");
    }
}
