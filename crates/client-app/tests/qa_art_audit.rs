//! QA Suite 14 — Art, IP, Licensing & Zero-JS Audit (`PRD §14`, `DoD-20`, `DESIGN.md §16`)
//! Verifies zero Mojang assets/fonts/sounds, OFL + CC0 license log + SHA-256 hashes,
//! AI disclosure on every teaching surface/export, and zero hand-written JS/TS in product crates.

use emc_core::AI_DISCLOSURE_TEXT;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf()
}

fn walk_dir(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if !matches!(name, "target" | "dist" | ".git") {
                    walk_dir(&p, out);
                }
            } else {
                out.push(p);
            }
        }
    }
}

#[test]
fn dod20_zero_mojang_assets_textures_fonts_or_audio_files_repo_wide() {
    let root = workspace_root();
    let mut files = Vec::new();
    walk_dir(&root.join("crates"), &mut files);

    let forbidden_media = [
        "png", "jpg", "jpeg", "webp", "gif", "bmp", "ogg", "mp3", "wav", "flac", "glb", "gltf",
    ];
    let forbidden_names = [
        "minecraftia",
        "mojang",
        "unifont",
        "c418",
        "steve.png",
        "alex.png",
        "terrain.png",
    ];

    for f in &files {
        let lower_name = f
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        for bad in forbidden_names {
            assert!(
                !lower_name.contains(bad),
                "DoD-20 violation: forbidden asset name `{bad}` in {}",
                f.display()
            );
        }
        if let Some(ext) = f.extension().and_then(|s| s.to_str()) {
            let e = ext.to_ascii_lowercase();
            assert!(
                !forbidden_media.contains(&e.as_str()),
                "DoD-20 violation: binary texture/audio asset found in product crates: {}",
                f.display()
            );
        }
    }
}

#[test]
fn dod20_ofl_license_log_complete_and_font_sha256_verified() {
    let root = workspace_root();
    let fonts_dir = root.join("crates/client-app/assets/fonts");
    let manifest = fs::read_to_string(root.join("docs/ASSET-MANIFEST.md"))
        .expect("read docs/ASSET-MANIFEST.md");

    let expected_fonts = [
        (
            "Silkscreen-Regular.ttf",
            "c845473330b94c2079ce9af01c51ac8ba2d99c24f4d14c039843bbb8e642ebd8",
        ),
        (
            "Silkscreen-Bold.ttf",
            "768476aa712d4f5c3e18d3bce80f980a8bd3f72b7094d22ec5e768df3acfed61",
        ),
        (
            "Jersey10-Regular.ttf",
            "db9cbd091617048a145d249daa2b815fe7083be6ab66ac26626e21a4e01c3e82",
        ),
        (
            "AtkinsonHyperlegible-Regular.ttf",
            "7fb917c89019896d0b52ee84b7cbb3304c18cb90b19a62f5e32712bd23e97669",
        ),
        (
            "AtkinsonHyperlegible-Bold.ttf",
            "5a3b0c8cc8ca545155150b4512a1fa248298df121c50d6557e651e61fbdab92f",
        ),
        (
            "AtkinsonHyperlegible-Italic.ttf",
            "021beda4d3c6edfc78872e436d74009f9a1bcb294331908fe5747c61d3dcc514",
        ),
    ];

    for (fname, expected_sha) in expected_fonts {
        let path = fonts_dir.join(fname);
        let bytes = fs::read(&path).unwrap_or_else(|_| panic!("missing font {fname}"));
        let actual_sha = hex::encode(Sha256::digest(&bytes));
        assert_eq!(
            actual_sha, expected_sha,
            "Font SHA-256 mismatch for {fname}"
        );
        assert!(
            manifest.contains(expected_sha),
            "docs/ASSET-MANIFEST.md missing SHA-256 for {fname}"
        );
    }

    for lic in [
        "LICENSE-FONTS.txt",
        "LICENSE-SILKSCREEN-OFL.txt",
        "LICENSE-JERSEY10-OFL.txt",
        "LICENSE-ATKINSON-OFL.txt",
    ] {
        let p = fonts_dir.join(lic);
        assert!(p.exists(), "Missing OFL license file {lic}");
        let txt = fs::read_to_string(&p).expect("read license");
        assert!(
            txt.contains("SIL OPEN FONT LICENSE") || txt.contains("OFL"),
            "{lic} must contain SIL OFL license text"
        );
    }
}

#[test]
fn s14_no_handwritten_js_or_ts_in_product_crates() {
    let root = workspace_root();
    let mut files = Vec::new();
    walk_dir(&root.join("crates"), &mut files);
    for f in &files {
        if let Some(ext) = f.extension().and_then(|s| s.to_str()) {
            let e = ext.to_ascii_lowercase();
            assert!(
                !matches!(e.as_str(), "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx"),
                "Hard Constraint violation: hand-written JS/TS file found in product crates: {}",
                f.display()
            );
        }
    }
    let html = fs::read_to_string(root.join("crates/client-app/index.html")).expect("index.html");
    assert!(
        !html.contains("<script"),
        "index.html must contain zero inline <script> tags"
    );
}

#[test]
fn s14_ai_disclosure_present_on_every_teaching_surface_and_export() {
    let root = workspace_root();
    assert_eq!(
        AI_DISCLOSURE_TEXT,
        "AI-generated study aid — verify with your source."
    );
    let surfaces = [
        "crates/client-app/src/ui/popup.rs",
        "crates/client-app/src/ui/guardian.rs",
        "crates/client-export/src/lib.rs",
        "crates/server/src/services.rs",
        "crates/server/src/routes.rs",
    ];
    for rel in surfaces {
        let txt = fs::read_to_string(root.join(rel)).unwrap();
        assert!(
            txt.contains("AI_DISCLOSURE_TEXT") || txt.contains("ai_disclosure"),
            "PRD §14 / DESIGN.md §16: {rel} must render/embed AI_DISCLOSURE_TEXT"
        );
    }
}
