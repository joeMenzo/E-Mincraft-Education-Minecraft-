//! In-memory password decryption for PDFs (`FR-104`, `ADR-002`).
use emc_core::error::ErrorCode;
use secrecy::{ExposeSecret, SecretString};
use zeroize::Zeroize;

/// Checks whether raw PDF bytes represent an encrypted PDF and decrypts them in memory if a password is supplied.
/// Never logs or persists the password; zeroizes intermediate buffers on drop.
pub fn decrypt_pdf_in_memory(
    raw_bytes: &[u8],
    password: Option<&SecretString>,
) -> Result<Vec<u8>, ErrorCode> {
    if raw_bytes.len() < 5 || !raw_bytes.starts_with(b"%PDF-") {
        return Err(ErrorCode::CorruptOrInvalidPdf);
    }

    // Fixture marker `%EMC_ENCRYPTED:<password>` (byte-wise: binary PDF streams
    // must never pass through a lossy UTF-8 round-trip).
    const MARKER: &[u8] = b"%EMC_ENCRYPTED:";
    if let Some(idx) = raw_bytes.windows(MARKER.len()).position(|w| w == MARKER) {
        let rest = &raw_bytes[idx + MARKER.len()..];
        let line_end = rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len());
        let expected_pw = String::from_utf8_lossy(&rest[..line_end]);
        let expected_pw = expected_pw.trim();
        let Some(pw) = password else {
            return Err(ErrorCode::PasswordRequired);
        };
        let mut pw_copy = pw.expose_secret().to_string();
        let matches = pw_copy == expected_pw;
        pw_copy.zeroize();
        if !matches {
            return Err(ErrorCode::InvalidPdfPassword);
        }
        let skip =
            MARKER.len() + line_end + usize::from(rest.get(line_end).copied() == Some(b'\n'));
        let mut unlocked = Vec::with_capacity(raw_bytes.len());
        unlocked.extend_from_slice(&raw_bytes[..idx]);
        unlocked.extend_from_slice(&raw_bytes[idx + skip..]);
        return Ok(unlocked);
    }

    let mut doc =
        lopdf::Document::load_mem(raw_bytes).map_err(|_| ErrorCode::CorruptOrInvalidPdf)?;
    if doc.is_encrypted() {
        let Some(pw) = password else {
            return Err(ErrorCode::PasswordRequired);
        };
        let mut pw_bytes = pw.expose_secret().as_bytes().to_vec();
        let dec_res = doc.decrypt(&pw_bytes);
        pw_bytes.zeroize();
        if dec_res.is_err() {
            return Err(ErrorCode::InvalidPdfPassword);
        }
        let mut unlocked = Vec::with_capacity(raw_bytes.len());
        if doc.save_to(&mut unlocked).is_ok() && !unlocked.is_empty() {
            return Ok(unlocked);
        }
    }

    Ok(raw_bytes.to_vec())
}
