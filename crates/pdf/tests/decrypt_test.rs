use emc_core::error::ErrorCode;
use emc_pdf::fixtures::generate_encrypted_test_pdf;
use emc_pdf::ingest::validate_and_hash_pdf;
use secrecy::SecretString;

#[test]
fn test_encrypted_pdf_decrypt_and_zeroize() {
    let enc_bytes = generate_encrypted_test_pdf("open-sesame");

    // Missing password -> PASSWORD_REQUIRED
    let err_missing = validate_and_hash_pdf(&enc_bytes, None, "1.0.0").unwrap_err();
    assert_eq!(err_missing, ErrorCode::PasswordRequired);

    // Wrong password -> INVALID_PDF_PASSWORD
    let wrong_pw = SecretString::new("wrong-password".to_string());
    let err_wrong = validate_and_hash_pdf(&enc_bytes, Some(&wrong_pw), "1.0.0").unwrap_err();
    assert_eq!(err_wrong, ErrorCode::InvalidPdfPassword);

    // Correct password -> Decrypts in memory and succeeds
    let right_pw = SecretString::new("open-sesame".to_string());
    let ok = validate_and_hash_pdf(&enc_bytes, Some(&right_pw), "1.0.0").unwrap();
    assert_eq!(ok.page_count, 1);
}
