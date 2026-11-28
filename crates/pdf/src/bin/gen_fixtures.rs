use emc_core::seed::WorldSeed;
use emc_pdf::fixtures::{
    generate_corrupt_pdf, generate_encrypted_test_pdf, generate_golden_50p_42sec_pdf,
    generate_m1_diverse_corpus, generate_math_table_figure_pdf, generate_mini_150w_pdf,
    generate_narrative_prose_pdf, generate_non_english_es_pdf, generate_non_pdf_bytes,
    generate_non_text_blueprint_pdf, generate_over_300_pages_pdf, generate_photosynthesis_50p_pdf,
    generate_rich_science_pdf, generate_scanned_image_only_pdf, generate_textbook_96p_42sec_pdf,
};
use std::fs;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = Path::new("fixtures/pdfs");
    let m1_dir = out_dir.join("m1_corpus");
    fs::create_dir_all(&m1_dir)?;

    let items: Vec<(&str, Vec<u8>)> = vec![
        ("photosynthesis_50p.pdf", generate_photosynthesis_50p_pdf()),
        ("golden_50p_42sec.pdf", generate_golden_50p_42sec_pdf()),
        ("mini_150w.pdf", generate_mini_150w_pdf()),
        ("narrative_prose.pdf", generate_narrative_prose_pdf()),
        ("textbook_96p_42sec.pdf", generate_textbook_96p_42sec_pdf()),
        (
            "encrypted_test.pdf",
            generate_encrypted_test_pdf("open-sesame"),
        ),
        ("rich_science.pdf", generate_rich_science_pdf()),
        ("math_table_figure.pdf", generate_math_table_figure_pdf()),
        ("scanned_image_only.pdf", generate_scanned_image_only_pdf()),
        ("corrupt.pdf", generate_corrupt_pdf()),
        ("not_a_pdf.txt", generate_non_pdf_bytes()),
        ("over_300_pages.pdf", generate_over_300_pages_pdf()),
        ("non_english_es.pdf", generate_non_english_es_pdf()),
        ("non_text_blueprint.pdf", generate_non_text_blueprint_pdf()),
    ];

    let mut seeds_report = String::new();
    for (name, bytes) in items {
        let path = out_dir.join(name);
        fs::write(&path, &bytes)?;
        let seed = WorldSeed::derive(&bytes, "1.0.0");
        seeds_report.push_str(&format!(
            "{name}: manifest={} display={} bytes={}\n",
            seed.to_manifest_hex(),
            seed.to_display_hex(),
            bytes.len()
        ));
    }

    for (name, bytes) in generate_m1_diverse_corpus() {
        let path = m1_dir.join(name);
        fs::write(&path, &bytes)?;
        let seed = WorldSeed::derive(&bytes, "1.0.0");
        seeds_report.push_str(&format!(
            "m1_corpus/{name}: manifest={} display={} bytes={}\n",
            seed.to_manifest_hex(),
            seed.to_display_hex(),
            bytes.len()
        ));
    }

    fs::write(out_dir.join("SEEDS.txt"), seeds_report)?;
    Ok(())
}
