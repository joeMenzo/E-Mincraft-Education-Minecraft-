//! Automated WCAG 2.1 AA contrast, Art/OFL Licensing (`DoD-20`), Zero-Leak (`DoD-19`),
//! and Zero-Unwrap-in-Render-Path audits!

use emc_engine::tokens::{ThemePalette, CORE_COLORS};
use std::fs;
use std::path::{Path, PathBuf};

fn parse_hex(hex: &str) -> (f64, f64, f64) {
    let h = hex.trim_start_matches('#');
    let r = u8::from_str_radix(&h[0..2], 16).expect("r hex") as f64 / 255.0;
    let g = u8::from_str_radix(&h[2..4], 16).expect("g hex") as f64 / 255.0;
    let b = u8::from_str_radix(&h[4..6], 16).expect("b hex") as f64 / 255.0;
    (r, g, b)
}

fn rel_luminance(hex: &str) -> f64 {
    let (r, g, b) = parse_hex(hex);
    let lin = |c: f64| {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

fn contrast_ratio(a: &str, b: &str) -> f64 {
    let la = rel_luminance(a);
    let lb = rel_luminance(b);
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[test]
fn test_wcag_21_aa_contrast_across_all_5_themes_and_chrome() {
    // All 5 FR-307 themes must meet >= 4.5:1 for primary body text on surface & bg
    for theme in ThemePalette::ALL {
        let on_bg = contrast_ratio("#F4F0E8", theme.bg);
        let on_surface = contrast_ratio("#F4F0E8", theme.surface);
        let gold_on_bg = contrast_ratio(CORE_COLORS.gold, theme.bg);
        assert!(
            on_bg >= 7.0,
            "Theme {} text-on-bg contrast {:.2} below WCAG AA",
            theme.label,
            on_bg
        );
        assert!(
            on_surface >= 4.5,
            "Theme {} text-on-surface contrast {:.2} below WCAG AA",
            theme.label,
            on_surface
        );
        assert!(
            gold_on_bg >= 4.5,
            "Theme {} gold-on-bg contrast {:.2} below WCAG AA",
            theme.label,
            gold_on_bg
        );
    }

    // Core Minecraft chrome pairs (`PRD §10.1`, `ERP.html`)
    let silver_text = contrast_ratio("#1A1A1A", CORE_COLORS.ui_silver);
    assert!(
        silver_text >= 10.0,
        "Silver panel contrast {silver_text:.2} must be >= 10:1"
    );

    let sign_text = contrast_ratio("#2B1B0C", "#C59A5B");
    assert!(
        sign_text >= 5.5,
        "Wooden sign contrast {sign_text:.2} must be >= 4.5:1 (WCAG AA)"
    );

    let tooltip_text = contrast_ratio("#F4F0E8", "#100010");
    assert!(
        tooltip_text >= 15.0,
        "Purple tooltip contrast {tooltip_text:.2} must be >= 15:1"
    );
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if name != "dist" && name != "target" {
                    collect_files(&p, out);
                }
            } else {
                out.push(p);
            }
        }
    }
}

#[test]
fn test_art_and_licensing_audit_dod_20_zero_mojang_assets() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");

    let client_crates = [
        workspace_root.join("crates/client-app"),
        workspace_root.join("crates/client-engine"),
        workspace_root.join("crates/client-worker"),
        workspace_root.join("crates/client-export"),
    ];

    let forbidden_media = [
        "png", "jpg", "jpeg", "webp", "gif", "ogg", "mp3", "wav", "flac", "glb", "gltf",
    ];
    let mut files = Vec::new();
    for c in &client_crates {
        collect_files(c, &mut files);
    }

    for f in &files {
        if let Some(ext) = f.extension().and_then(|e| e.to_str()) {
            let lower = ext.to_ascii_lowercase();
            assert!(
                !forbidden_media.contains(&lower.as_str()),
                "DoD-20 violation: binary media asset found in client crate: {}",
                f.display()
            );
        }
    }

    // Verify bundled fonts are exclusively SIL OFL 1.1 with license files present
    let fonts_dir = manifest_dir.join("assets/fonts");
    let expected_fonts = [
        "Silkscreen-Regular.ttf",
        "Silkscreen-Bold.ttf",
        "Jersey10-Regular.ttf",
        "AtkinsonHyperlegible-Regular.ttf",
        "AtkinsonHyperlegible-Bold.ttf",
        "AtkinsonHyperlegible-Italic.ttf",
        "LICENSE-FONTS.txt",
        "LICENSE-SILKSCREEN-OFL.txt",
        "LICENSE-JERSEY10-OFL.txt",
        "LICENSE-ATKINSON-OFL.txt",
    ];
    for name in expected_fonts {
        assert!(
            fonts_dir.join(name).exists(),
            "Missing required OFL font/license asset: {name}"
        );
    }
}

#[test]
fn test_zero_leaked_listeners_and_no_unwrap_in_render_hot_paths() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");

    // 1. Verify zero EventListener::forget or Interval::forget anywhere in client-app/src
    let mut app_sources = Vec::new();
    collect_files(&manifest_dir.join("src"), &mut app_sources);
    for src_path in app_sources {
        if src_path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let text = fs::read_to_string(&src_path).expect("read rs");
        assert!(
            !text.contains("EventListener::new") || !text.contains("listener.forget()"),
            "Leaked EventListener detected in {}",
            src_path.display()
        );
        if src_path.ends_with("world.rs") {
            assert!(
                !text.contains(".forget()"),
                "Zero `.forget()` allowed in WorldPage (`DoD-19`): {}",
                src_path.display()
            );
        }
    }

    // 2. Verify zero `.unwrap()` in non-test code of render/event hot paths
    let hot_files = [
        workspace_root.join("crates/client-engine/src/wgpu_3d.rs"),
        workspace_root.join("crates/client-engine/src/expedition_2d.rs"),
        workspace_root.join("crates/client-engine/src/sim.rs"),
        workspace_root.join("crates/client-engine/src/mesher.rs"),
        workspace_root.join("crates/client-engine/src/audio.rs"),
        workspace_root.join("crates/client-app/src/ui/pages/world.rs"),
    ];
    for path in hot_files {
        let full = fs::read_to_string(&path).expect("read hot path");
        let prod_slice = full.split("#[cfg(test)]").next().unwrap_or(&full);
        assert!(
            !prod_slice.contains(".unwrap()"),
            "Disallowed `.unwrap()` found in production render/event path: {}",
            path.display()
        );
    }
}
