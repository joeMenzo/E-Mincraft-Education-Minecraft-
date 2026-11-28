//! QA Fixture Corpus & PDF Ingestion Tests (`FR-101..106`, `§13 rows 1–9`)
//! Verifies every committed fixture in `fixtures/pdfs/` plus real `lopdf` encrypted PDF handling.

use emc_core::error::ErrorCode;
use emc_pdf::{ingest_pdf_bytes, IngestOptions};
use lopdf::{dictionary, Document, Object};
use secrecy::SecretString;
use std::fs;
use std::path::PathBuf;

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .unwrap()
        .join("fixtures/pdfs")
}

#[test]
fn fr101_fr105_committed_fixture_corpus_all_present_and_parse_as_expected() {
    let dir = fixtures_dir();
    let expected = [
        "photosynthesis_50p.pdf",
        "golden_50p_42sec.pdf",
        "textbook_96p_42sec.pdf",
        "mini_150w.pdf",
        "narrative_prose.pdf",
        "rich_science.pdf",
        "math_table_figure.pdf",
        "scanned_image_only.pdf",
        "encrypted_test.pdf",
        "corrupt.pdf",
        "not_a_pdf.txt",
        "over_300_pages.pdf",
        "non_english_es.pdf",
        "non_text_blueprint.pdf",
        "SEEDS.txt",
    ];
    for f in expected {
        assert!(dir.join(f).exists(), "Missing committed fixture: {f}");
    }
    let m1_count = fs::read_dir(dir.join("m1_corpus"))
        .expect("m1_corpus dir")
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("pdf"))
        .count();
    assert_eq!(m1_count, 10, "M1 corpus must have 10 committed PDFs");

    // Verify golden_50p_42sec.pdf -> 50 pages, 42 substantive sections
    let g50 = fs::read(dir.join("golden_50p_42sec.pdf")).unwrap();
    let doc50 = ingest_pdf_bytes(&g50, &IngestOptions::default()).unwrap();
    assert_eq!(doc50.extraction.page_count, 50);
    assert_eq!(doc50.extraction.coverage_report.sections_total, 42);
    assert_eq!(doc50.extraction.coverage_report.covered, 42);

    // Verify non_english_es.pdf triggers language confirmation
    let es = fs::read(dir.join("non_english_es.pdf")).unwrap();
    let doc_es = ingest_pdf_bytes(&es, &IngestOptions::default()).unwrap();
    assert_eq!(doc_es.language.iso_code, "es");
    assert!(doc_es.language.requires_confirmation);
}

#[test]
fn fr104_real_lopdf_encrypted_pdf_must_reject_wrong_password() {
    // Construct a PDF with a real PDF /Encrypt dictionary in trailer (so lopdf::Document::is_encrypted() == true)
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page_id)],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    let encrypt_id = doc.add_object(dictionary! {
        "Filter" => "Standard",
        "V" => 2,
        "R" => 3,
        "Length" => 128,
        "P" => -4,
        "O" => Object::string_literal(vec![0u8; 32]),
        "U" => Object::string_literal(vec![0u8; 32]),
    });
    doc.trailer.set("Root", catalog_id);
    doc.trailer.set("Encrypt", encrypt_id);
    let mut raw = Vec::new();
    doc.save_to(&mut raw).unwrap();

    // Wrong password MUST return Err(ErrorCode::InvalidPdfPassword) — never accept arbitrary passwords!
    let wrong = SecretString::new("completely-wrong-password-123".to_string());
    let res = emc_pdf::decrypt::decrypt_pdf_in_memory(&raw, Some(&wrong));
    assert_eq!(
        res.unwrap_err(),
        ErrorCode::InvalidPdfPassword,
        "FR-104 security bug: decrypt_pdf_in_memory accepted an arbitrary wrong password for a real /Encrypt PDF!"
    );
}
