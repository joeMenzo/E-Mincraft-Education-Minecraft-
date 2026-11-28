use crate::error::{AppError, AppResult};
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use chrono::{DateTime, Duration, Utc};
use emc_core::ErrorCode;
use rand_core::{OsRng, RngCore};

pub const PRESIGNED_URL_TTL_SECS: i64 = 300;

/// Encrypts raw PDF bytes at rest using AES-256-GCM with a fresh CSPRNG 96-bit nonce (`PRD.md` §11.5, `ADR-001`).
pub fn encrypt_blob_aes256gcm(
    master_kek: &[u8; 32],
    _document_id: &str,
    plaintext: &[u8],
) -> AppResult<(Vec<u8>, [u8; 12])> {
    let key = Key::<Aes256Gcm>::from_slice(master_kek);
    let cipher = Aes256Gcm::new(key);
    let mut nonce_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|_| AppError::new(ErrorCode::Internal))?;
    Ok((ciphertext, nonce_bytes))
}

/// Decrypts AES-256-GCM encrypted PDF bytes in memory when rebuilding a world (`FR-303`).
pub fn decrypt_blob_aes256gcm(
    master_kek: &[u8; 32],
    nonce_bytes: &[u8; 12],
    ciphertext: &[u8],
) -> AppResult<Vec<u8>> {
    let key = Key::<Aes256Gcm>::from_slice(master_kek);
    let cipher = Aes256Gcm::new(key);
    let nonce = Nonce::from_slice(nonce_bytes);
    cipher
        .decrypt(nonce, ciphertext)
        .map_err(|_| AppError::new(ErrorCode::CorruptOrInvalidPdf))
}

fn compute_export_mac(export_id: &str, exp_ts: i64, secret: &str) -> String {
    let key = blake3::derive_key("emc-signed-export-mac-v1", secret.as_bytes());
    let payload = format!("{export_id}:{exp_ts}");
    let mac = blake3::keyed_hash(&key, payload.as_bytes());
    mac.to_hex()[0..32].to_string()
}

/// Generates a 300-second keyed-MAC signed URL for exported artifacts (`PRD.md` §11.5, `CONTRACTS.md` §9).
pub fn generate_signed_export_url(
    public_base_url: &str,
    export_id: &str,
    secret: &str,
    now: DateTime<Utc>,
) -> (String, DateTime<Utc>) {
    let expires_at = now + Duration::seconds(PRESIGNED_URL_TTL_SECS);
    let exp_ts = expires_at.timestamp();
    let sig = compute_export_mac(export_id, exp_ts, secret);

    let url = format!(
        "{}/api/exports/{}?expires={}&sig={}",
        public_base_url.trim_end_matches('/'),
        export_id,
        exp_ts,
        sig
    );
    (url, expires_at)
}

/// Verifies a signed export URL's keyed MAC signature and expiration timestamp.
pub fn verify_signed_export_url(
    export_id: &str,
    expires_ts: i64,
    sig: &str,
    secret: &str,
    now: DateTime<Utc>,
) -> bool {
    if expires_ts < now.timestamp() {
        return false;
    }
    let expected = compute_export_mac(export_id, expires_ts, secret);
    if expected.len() != sig.len() {
        return false;
    }
    // Constant-time byte equality check
    let mut diff = 0u8;
    for (a, b) in expected.bytes().zip(sig.bytes()) {
        diff |= a ^ b;
    }
    diff == 0
}
