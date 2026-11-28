use emc_pdf::lang::detect_document_language;

#[test]
fn test_language_detection_and_confirm() {
    let en = detect_document_language(
        "Inside every plant leaf, tiny thylakoid panels capture sunlight and split water molecules to release oxygen.",
        false,
        false,
    );
    assert_eq!(en.iso_code, "en");
    assert!(!en.requires_confirmation);

    let es = detect_document_language(
        "La fotosíntesis es el proceso metabólico mediante el cual las plantas convierten la energía luminosa del sol en energía química.",
        false,
        false,
    );
    assert_ne!(es.iso_code, "en");
    assert!(es.requires_confirmation);

    let es_forced = detect_document_language(
        "La fotosíntesis es el proceso metabólico mediante el cual las plantas convierten la energía luminosa del sol en energía química.",
        false,
        true,
    );
    assert!(!es_forced.requires_confirmation);
}
