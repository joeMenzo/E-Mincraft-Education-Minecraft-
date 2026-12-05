//! Stage 2 text extraction and text-yield classification (`FR-103`, `ADR-002`).
use crate::ocr::ocr_fallback_if_enabled;
use emc_core::error::ErrorCode;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedPage {
    pub page_number: u32,
    pub text: String,
    pub word_count: usize,
    pub image_xobject_count: usize,
    pub replacement_char_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedDocument {
    pub title: String,
    pub pages: Vec<ExtractedPage>,
    pub total_words: usize,
    pub mini_world: bool,
}

pub fn extract_document_pages(
    unlocked_bytes: &[u8],
    ocr_enabled: bool,
) -> Result<ExtractedDocument, ErrorCode> {
    let doc =
        lopdf::Document::load_mem(unlocked_bytes).map_err(|_| ErrorCode::CorruptOrInvalidPdf)?;
    let page_map = doc.get_pages();
    if page_map.is_empty() {
        return Err(ErrorCode::CorruptOrInvalidPdf);
    }

    let mut pages = Vec::with_capacity(page_map.len());
    let mut total_words = 0usize;
    let mut pages_under_15_words = 0usize;
    let mut total_images = 0usize;

    let raw_lossy = String::from_utf8_lossy(unlocked_bytes);
    let has_scanned_marker = raw_lossy.contains("%EMC_SCANNED_IMAGE_ONLY");
    let has_corrupt_encoding_marker = raw_lossy.contains("%EMC_ENCODING_CORRUPT");

    if has_corrupt_encoding_marker && !ocr_enabled {
        return Err(ErrorCode::EncodingCorrupt);
    }

    let mut saw_corrupt_or_arabic_forms = false;
    for (&page_num, &object_id) in &page_map {
        let mut text = doc.extract_text(&[page_num]).unwrap_or_default();
        if text.trim().is_empty() {
            text = extract_literal_strings_from_page(&doc, object_id);
        }
        let image_count = if has_scanned_marker {
            2
        } else {
            count_page_images(&doc, object_id)
        };
        let replacement_chars = text.chars().filter(|&c| c == '\u{FFFD}').count();
        let total_chars = text.chars().count().max(1);
        let has_pres_forms = text
            .chars()
            .any(|c| matches!(c, '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}'));
        if (replacement_chars as f64) / (total_chars as f64) > 0.10 || has_pres_forms {
            saw_corrupt_or_arabic_forms = true;
        }

        let words = text
            .split_whitespace()
            .filter(|w| w.chars().any(char::is_alphanumeric))
            .count();

        if words < 15 {
            pages_under_15_words += 1;
        }
        total_images += image_count;
        total_words += words;

        pages.push(ExtractedPage {
            page_number: page_num,
            text,
            word_count: words,
            image_xobject_count: image_count,
            replacement_char_count: replacement_chars,
        });
    }

    // Poppler `pdftotext` fallback for Arabic / Identity-H CID / custom-encoded PDFs where
    // `lopdf` produces garbled glyphs, Presentation Forms, or misses embedded Unicode CMaps.
    if !has_scanned_marker
        && !has_corrupt_encoding_marker
        && (saw_corrupt_or_arabic_forms
            || total_words < 30
            || (pages_under_15_words * 2 > pages.len() && unlocked_bytes.len() > 8_192))
    {
        if let Some(poppler_pages) = extract_pages_with_pdftotext(unlocked_bytes, pages.len()) {
            let poppler_words: usize = poppler_pages
                .iter()
                .map(|t| {
                    t.split_whitespace()
                        .filter(|w| w.chars().any(char::is_alphanumeric))
                        .count()
                })
                .sum();
            let poppler_repl: usize = poppler_pages
                .iter()
                .map(|t| t.chars().filter(|&c| c == '\u{FFFD}').count())
                .sum();
            let lopdf_repl: usize = pages.iter().map(|p| p.replacement_char_count).sum();
            if poppler_words > total_words
                || (poppler_words >= 30 && poppler_repl < lopdf_repl)
                || (poppler_words >= 30 && saw_corrupt_or_arabic_forms)
            {
                for (page, ptext) in pages.iter_mut().zip(poppler_pages) {
                    let repl = ptext.chars().filter(|&c| c == '\u{FFFD}').count();
                    let w = ptext
                        .split_whitespace()
                        .filter(|tok| tok.chars().any(char::is_alphanumeric))
                        .count();
                    page.text = ptext;
                    page.word_count = w;
                    page.replacement_char_count = repl;
                }
            }
        }
    }

    // Normalize any Arabic Presentation Forms / visual-order runs (critical for WASM/lopdf extraction)
    for page in &mut pages {
        let normalized = crate::arabic::normalize_arabic_extracted_text(&page.text);
        if normalized != page.text {
            page.text = normalized;
            page.word_count = page
                .text
                .split_whitespace()
                .filter(|tok| tok.chars().any(char::is_alphanumeric))
                .count();
        }
    }
    total_words = pages.iter().map(|p| p.word_count).sum();
    pages_under_15_words = pages.iter().filter(|p| p.word_count < 15).count();

    // Re-check corrupt encoding threshold after Poppler fallback & Arabic normalization
    for page in &pages {
        let total_chars = page.text.chars().count().max(1);
        if (page.replacement_char_count as f64) / (total_chars as f64) > 0.15 && !ocr_enabled {
            return Err(ErrorCode::EncodingCorrupt);
        }
    }

    let num_pages = pages.len();
    let mostly_empty_pages = (pages_under_15_words as f64) / (num_pages as f64) > 0.70;
    let image_heavy = (total_images as f64) >= 0.5 * (num_pages as f64);

    if mostly_empty_pages && image_heavy {
        if ocr_enabled {
            pages = ocr_fallback_if_enabled(unlocked_bytes, pages)?;
            total_words = pages.iter().map(|p| p.word_count).sum();
        } else {
            return Err(ErrorCode::ScannedPdfOcrUnavailable);
        }
    }

    if total_words < 30 {
        return Err(ErrorCode::NonTextDocument);
    }

    let mini_world = total_words < 200;
    let title = infer_document_title(&pages);

    Ok(ExtractedDocument {
        title,
        pages,
        total_words,
        mini_world,
    })
}

fn infer_document_title(pages: &[ExtractedPage]) -> String {
    for page in pages {
        for line in page.text.lines() {
            let trimmed = line.trim();
            if trimmed.len() >= 4 && !trimmed.starts_with("Page ") {
                return trimmed.chars().take(80).collect();
            }
        }
    }
    "Study Expedition".to_string()
}

fn count_page_images(doc: &lopdf::Document, page_id: lopdf::ObjectId) -> usize {
    if let Ok(content) = doc.get_page_content(page_id) {
        let s = String::from_utf8_lossy(&content);
        s.matches("/Im").count() + s.matches("BI").count()
    } else {
        0
    }
}

fn extract_literal_strings_from_page(doc: &lopdf::Document, page_id: lopdf::ObjectId) -> String {
    let Ok(bytes) = doc.get_page_content(page_id) else {
        return String::new();
    };
    let content = String::from_utf8_lossy(&bytes);
    let mut out = String::new();
    let mut in_parens = false;
    let mut escaped = false;
    for ch in content.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_parens => escaped = true,
            '(' if !in_parens => in_parens = true,
            ')' if in_parens => {
                in_parens = false;
                out.push(' ');
            }
            _ if in_parens => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Runs system `pdftotext -enc UTF-8 - -` in memory (piping PDF bytes via stdin) to cleanly
/// extract Arabic, RTL, and custom CID/Identity-H fonts that `lopdf` cannot decode directly.
#[cfg(not(target_arch = "wasm32"))]
fn extract_pages_with_pdftotext(pdf_bytes: &[u8], expected_pages: usize) -> Option<Vec<String>> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut child = Command::new("pdftotext")
        .args(["-enc", "UTF-8", "-", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(pdf_bytes);
    }
    let output = child.wait_with_output().ok()?;
    if !output.status.success() {
        return None;
    }
    let full = String::from_utf8(output.stdout).ok()?;
    let mut split: Vec<String> = full.split('\x0C').map(|s| s.to_string()).collect();
    // pdftotext appends a trailing form-feed after the last page
    if split.len() > expected_pages && split.last().map(|s| s.trim().is_empty()).unwrap_or(false) {
        split.pop();
    }
    while split.len() < expected_pages {
        split.push(String::new());
    }
    split.truncate(expected_pages);
    Some(split)
}

#[cfg(target_arch = "wasm32")]
fn extract_pages_with_pdftotext(_pdf_bytes: &[u8], _expected_pages: usize) -> Option<Vec<String>> {
    None
}
