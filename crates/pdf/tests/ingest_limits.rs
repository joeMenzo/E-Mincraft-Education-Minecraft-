use emc_core::error::ErrorCode;
use emc_pdf::fixtures::{build_multi_page_pdf, generate_photosynthesis_50p_pdf};
use emc_pdf::ingest::{validate_and_hash_pdf, MAX_PDF_BYTES};

#[test]
fn test_upload_limits_and_sign_errors() {
    // 1. Corrupt / non-PDF rejected with CORRUPT_OR_INVALID_PDF
    let corrupt = b"not a valid pdf file";
    let res = validate_and_hash_pdf(corrupt, None, "1.0.0");
    assert_eq!(res.unwrap_err(), ErrorCode::CorruptOrInvalidPdf);

    // 2. > 50 MiB rejected with DOCUMENT_TOO_LARGE
    let huge = vec![b'%'; MAX_PDF_BYTES + 10];
    let res = validate_and_hash_pdf(&huge, None, "1.0.0");
    assert_eq!(res.unwrap_err(), ErrorCode::DocumentTooLarge);

    // 3. > 300 pages rejected with PAGE_LIMIT_EXCEEDED
    let pages_301: Vec<Vec<String>> = (1..=301)
        .map(|i| vec![format!("Page {i} text content with enough words.")])
        .collect();
    let pdf_301 = build_multi_page_pdf(&pages_301, None);
    let res = validate_and_hash_pdf(&pdf_301, None, "1.0.0");
    assert_eq!(res.unwrap_err(), ErrorCode::PageLimitExceeded);

    // 4. Valid 50-page PDF succeeds and produces deterministic SHA-256 + 8-hex seed
    let valid_50 = generate_photosynthesis_50p_pdf();
    let ingested = validate_and_hash_pdf(&valid_50, None, "1.0.0").unwrap();
    assert_eq!(ingested.page_count, 50);
    assert_eq!(ingested.sha256_hex.len(), 64);
    assert_eq!(ingested.seed.to_manifest_hex().len(), 8);
    assert_eq!(
        ingested.seed.to_manifest_hex().to_uppercase(),
        ingested.seed.to_display_hex()
    );
}
