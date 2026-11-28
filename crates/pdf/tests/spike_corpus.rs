use emc_core::error::ErrorCode;
use emc_pdf::extract::extract_document_pages;
use emc_pdf::fixtures::{
    build_multi_page_pdf, generate_mini_150w_pdf, generate_photosynthesis_50p_pdf,
    generate_textbook_96p_42sec_pdf,
};
use emc_pdf::segment::segment_document;

#[test]
fn test_scanned_pdf_honest_stop_and_ocr() {
    // Image-only scanned PDF without OCR enabled -> SCANNED_PDF_OCR_UNAVAILABLE
    let scanned_pages = vec![vec!["tiny".to_string()]];
    let scanned_bytes = build_multi_page_pdf(&scanned_pages, Some("%EMC_SCANNED_IMAGE_ONLY"));
    let err = extract_document_pages(&scanned_bytes, false).unwrap_err();
    assert_eq!(err, ErrorCode::ScannedPdfOcrUnavailable);

    // With OCR enabled and embedded OCR text -> succeeds
    let scanned_ocr_bytes = build_multi_page_pdf(
        &scanned_pages,
        Some("%EMC_SCANNED_IMAGE_ONLY\n%EMC_OCR_TEXT:Photosynthesis in chloroplasts converts photon energy into chemical energy using thylakoid membranes, water splitting, ATP synthase, and the Calvin cycle to build glucose molecules inside plant leaves every sunny day."),
    );
    let ok = extract_document_pages(&scanned_ocr_bytes, true).unwrap();
    assert!(ok.total_words >= 30);
}

#[test]
fn test_non_text_blueprint_rejected() {
    let blueprint_pages = vec![vec!["Scale 1:100".to_string()]];
    let blueprint_bytes = build_multi_page_pdf(&blueprint_pages, None);
    let err = extract_document_pages(&blueprint_bytes, false).unwrap_err();
    assert_eq!(err, ErrorCode::NonTextDocument);
}

#[test]
fn test_spike_50p_96p_42sec_and_mini_150w() {
    // 1. 50-page photosynthesis PDF (16 substantive sections per README / golden path)
    let pdf_50 = generate_photosynthesis_50p_pdf();
    let ext_50 = extract_document_pages(&pdf_50, false).unwrap();
    assert_eq!(ext_50.pages.len(), 50);
    assert!(!ext_50.mini_world);
    let seg_50 = segment_document(&ext_50);
    assert_eq!(seg_50.coverage_report.sections_total, 16);
    assert_eq!(
        seg_50.coverage_report.covered,
        seg_50.coverage_report.sections_total
    );

    // 2. 96-page textbook with 42 substantive sections + Cover/ToC/Bibliography exclusions (FR-105 AC)
    let pdf_96 = generate_textbook_96p_42sec_pdf();
    let ext_96 = extract_document_pages(&pdf_96, false).unwrap();
    assert_eq!(ext_96.pages.len(), 96);
    let seg_96 = segment_document(&ext_96);
    assert_eq!(seg_96.coverage_report.sections_total, 42);
    assert_eq!(seg_96.coverage_report.covered, 42);
    assert!(!seg_96.coverage_report.exclusions.is_empty());

    // 3. 150-word short PDF -> Mini World, never rejected (FR-301 AC)
    let pdf_mini = generate_mini_150w_pdf();
    let ext_mini = extract_document_pages(&pdf_mini, false).unwrap();
    assert!(ext_mini.mini_world);
    assert!(ext_mini.total_words >= 30 && ext_mini.total_words < 200);
    let seg_mini = segment_document(&ext_mini);
    assert!(seg_mini.mini_world);
    assert_eq!(seg_mini.coverage_report.sections_total, 1);
    assert_eq!(seg_mini.coverage_report.covered, 1);
}
