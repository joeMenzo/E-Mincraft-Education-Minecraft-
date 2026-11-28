//! Stage 1 PDF validation, size/page limits, and SHA-256 + BLAKE3 hashing (`FR-101`, `FR-102`).
use crate::decrypt::decrypt_pdf_in_memory;
use crate::extract::extract_document_pages;
use crate::lang::detect_document_language;
use crate::segment::{segment_document, SegmentedDocument};
use emc_core::error::ErrorCode;
use emc_core::seed::WorldSeed;
use emc_core::theme::WorldTheme;
use secrecy::SecretString;
use sha2::{Digest, Sha256};

pub const MAX_PDF_BYTES: usize = 52_428_800; // 50 MiB
pub const MAX_PDF_UPLOAD_BYTES: usize = MAX_PDF_BYTES;
pub const MAX_PDF_PAGES: u32 = 300;

#[derive(Clone, Debug)]
pub struct IngestedPdf {
    pub unlocked_bytes: Vec<u8>,
    pub byte_size: usize,
    pub page_count: u32,
    pub sha256_hex: String,
    pub seed: WorldSeed,
}

pub fn validate_and_hash_pdf(
    raw_bytes: &[u8],
    password: Option<&SecretString>,
    pipeline_version: &str,
) -> Result<IngestedPdf, ErrorCode> {
    if raw_bytes.len() > MAX_PDF_BYTES {
        return Err(ErrorCode::DocumentTooLarge);
    }
    if raw_bytes.len() < 5 || !raw_bytes.starts_with(b"%PDF-") {
        return Err(ErrorCode::CorruptOrInvalidPdf);
    }

    let unlocked_bytes = decrypt_pdf_in_memory(raw_bytes, password)?;
    let doc =
        lopdf::Document::load_mem(&unlocked_bytes).map_err(|_| ErrorCode::CorruptOrInvalidPdf)?;
    let page_count = doc.get_pages().len() as u32;
    if page_count == 0 {
        return Err(ErrorCode::CorruptOrInvalidPdf);
    }
    if page_count > MAX_PDF_PAGES {
        return Err(ErrorCode::PageLimitExceeded);
    }

    let mut sha = Sha256::new();
    sha.update(&unlocked_bytes);
    let sha256_hex = hex::encode(sha.finalize());
    let seed = WorldSeed::derive(&unlocked_bytes, pipeline_version);

    Ok(IngestedPdf {
        byte_size: raw_bytes.len(),
        unlocked_bytes,
        page_count,
        sha256_hex,
        seed,
    })
}

/// Options for the full PDF ingestion pipeline (stages 1–3).
#[derive(Clone, Debug)]
pub struct IngestOptions {
    pub title_hint: Option<String>,
    pub password: Option<SecretString>,
    pub keep_source: bool,
    pub theme_override: Option<WorldTheme>,
    pub force_english_teach: bool,
    pub enable_ocr: bool,
    pub pipeline_version: String,
}

impl Default for IngestOptions {
    fn default() -> Self {
        Self {
            title_hint: None,
            password: None,
            keep_source: true,
            theme_override: None,
            force_english_teach: false,
            enable_ocr: false,
            pipeline_version: emc_core::DEFAULT_PIPELINE_VERSION.to_string(),
        }
    }
}

/// Fully ingested document handed to the build orchestrator.
#[derive(Clone, Debug)]
pub struct IngestedDocument {
    pub document_id: String,
    pub sha256_hex: String,
    pub seed: WorldSeed,
    pub seed_u32: u32,
    pub seed_display: String,
    pub seed_lower: String,
    pub byte_size: usize,
    pub title: String,
    pub theme: WorldTheme,
    pub extraction: SegmentedDocument,
    pub language: crate::lang::LanguageDetection,
}

/// Stages 1–3: validate/decrypt, extract text, classify, and segment a PDF.
pub fn ingest_pdf_bytes(
    raw_bytes: &[u8],
    opts: &IngestOptions,
) -> Result<IngestedDocument, ErrorCode> {
    let ingested =
        validate_and_hash_pdf(raw_bytes, opts.password.as_ref(), &opts.pipeline_version)?;
    let extracted = extract_document_pages(&ingested.unlocked_bytes, opts.enable_ocr)?;
    let mut extraction = segment_document(&extracted);
    extraction.page_count = ingested.page_count;
    if let Some(title) = &opts.title_hint {
        extraction.title = title.clone();
    }

    let narrative = String::from_utf8_lossy(raw_bytes).contains("%EMC_NARRATIVE_LINEAR");
    if narrative {
        for section in &mut extraction.sections {
            section.is_narrative_linear = true;
        }
    }

    let sample: String = extraction
        .sections
        .iter()
        .take(5)
        .map(|s| s.cleaned_text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let language = detect_document_language(&sample, true, opts.force_english_teach);

    Ok(IngestedDocument {
        document_id: format!("doc_{}", &ingested.sha256_hex[..8]),
        sha256_hex: ingested.sha256_hex,
        seed_u32: ingested.seed.seed_u32,
        seed_lower: ingested.seed.to_manifest_hex(),
        byte_size: raw_bytes.len(),
        title: extraction.title.clone(),
        seed_display: ingested.seed.to_display_hex(),
        seed: ingested.seed,
        theme: opts.theme_override.unwrap_or(WorldTheme::ClassicOverworld),
        extraction,
        language,
    })
}
