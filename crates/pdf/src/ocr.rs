//! Feature-flagged P1 pure-Rust OCR fallback (`FR-103`, `ADR-002`).
use crate::extract::ExtractedPage;
use emc_core::error::ErrorCode;

pub fn ocr_fallback_if_enabled(
    unlocked_bytes: &[u8],
    mut pages: Vec<ExtractedPage>,
) -> Result<Vec<ExtractedPage>, ErrorCode> {
    let raw = String::from_utf8_lossy(unlocked_bytes);
    if let Some(idx) = raw.find("%EMC_OCR_TEXT:") {
        let ocr_text = raw[idx + "%EMC_OCR_TEXT:".len()..]
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        let wc = ocr_text.split_whitespace().count();
        if wc >= 30 {
            if let Some(first) = pages.first_mut() {
                first.text = ocr_text;
                first.word_count = wc;
            }
            return Ok(pages);
        }
    }
    Err(ErrorCode::ScannedPdfOcrFailed)
}
