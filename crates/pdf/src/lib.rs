pub mod arabic;
pub mod decrypt;
pub mod extract;
pub mod fixtures;
pub mod ingest;
pub mod lang;
pub mod ocr;
pub mod segment;

pub use arabic::normalize_arabic_extracted_text;
pub use extract::{extract_document_pages, ExtractedDocument, ExtractedPage};
pub use fixtures::*;
pub use ingest::{
    ingest_pdf_bytes, validate_and_hash_pdf, IngestOptions, IngestedDocument, IngestedPdf,
    MAX_PDF_BYTES, MAX_PDF_PAGES, MAX_PDF_UPLOAD_BYTES,
};
pub use lang::{detect_document_language, LanguageDetection};
pub use segment::{segment_document, DocumentSection, SegmentedDocument};

/// Alias used by the build orchestrator for a segmented source section.
pub use segment::DocumentSection as ExtractedSection;
