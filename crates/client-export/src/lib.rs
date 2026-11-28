//! Pure-Rust SVG→PNG rasterizer (`resvg` + `tiny-skia`) for Mind Maps, Atlas, and Certificates (`ADR-F03`).

use std::sync::Arc;

const ATKINSON_REGULAR_TTF: &[u8] =
    include_bytes!("../../client-app/assets/fonts/AtkinsonHyperlegible-Regular.ttf");
const ATKINSON_BOLD_TTF: &[u8] =
    include_bytes!("../../client-app/assets/fonts/AtkinsonHyperlegible-Bold.ttf");

/// Rasterizes a standalone SVG string to PNG bytes at the requested integer scale (`1..=3`),
/// clamping the output dimensions safely to `max_dim` pixels per side.
pub fn render_svg_to_png(svg_xml: &str, scale: u8, max_dim: u32) -> Result<Vec<u8>, String> {
    let mut fontdb = usvg::fontdb::Database::new();
    fontdb.load_font_data(ATKINSON_REGULAR_TTF.to_vec());
    fontdb.load_font_data(ATKINSON_BOLD_TTF.to_vec());

    let opts = usvg::Options {
        fontdb: Arc::new(fontdb),
        font_family: "Atkinson Hyperlegible".to_string(),
        ..Default::default()
    };

    let tree = usvg::Tree::from_str(svg_xml, &opts).map_err(|e| format!("SVG parse error: {e}"))?;
    let base_w = tree.size().width().ceil().max(1.0);
    let base_h = tree.size().height().ceil().max(1.0);

    let clamped_scale = f32::from(scale.clamp(1, 3));
    let max_d = max_dim.clamp(64, 4096) as f32;
    let eff_scale = clamped_scale.min(max_d / base_w.max(base_h)).max(0.25);

    let px_w = (base_w * eff_scale).round().max(1.0) as u32;
    let px_h = (base_h * eff_scale).round().max(1.0) as u32;

    let mut pixmap = tiny_skia::Pixmap::new(px_w, px_h)
        .ok_or_else(|| format!("Failed to allocate {px_w}x{px_h} pixmap"))?;

    let transform = tiny_skia::Transform::from_scale(eff_scale, eff_scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    pixmap
        .encode_png()
        .map_err(|e| format!("PNG encode error: {e}"))
}

/// Generates a Minecraft-framed "World Mastered" certificate SVG (`PRD §8.5`, `DoD-15`)
/// ready to be rasterized via [`render_svg_to_png`].
pub fn build_certificate_svg(
    world_title: &str,
    score_pct: u8,
    kus_mastered: usize,
    seed_display: &str,
    date_iso: &str,
) -> String {
    let title_esc = escape_xml(world_title);
    let seed_esc = escape_xml(seed_display);
    let date_esc = escape_xml(date_iso);
    let disclosure_esc = escape_xml(emc_core::AI_DISCLOSURE_TEXT);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="960" height="600" viewBox="0 0 960 600">
  <rect width="960" height="600" fill="#1C1926"/>
  <rect x="16" y="16" width="928" height="568" fill="#2B2B33" stroke="#F5C542" stroke-width="6"/>
  <rect x="28" y="28" width="904" height="544" fill="none" stroke="#000000" stroke-width="4"/>
  <rect x="32" y="32" width="896" height="84" fill="#6F4C2E"/>
  <rect x="32" y="112" width="896" height="8" fill="#6FCF4A"/>
  <text x="480" y="84" text-anchor="middle" font-family="Atkinson Hyperlegible" font-weight="bold" font-size="34" fill="#F5C542">E-MINECRAFT — WORLD MASTERED</text>
  <text x="480" y="180" text-anchor="middle" font-family="Atkinson Hyperlegible" font-size="20" fill="#E8E4DC">This certifies completion of the Knowledge Guardian Trial for</text>
  <rect x="100" y="210" width="760" height="84" fill="#C59A5B" stroke="#000000" stroke-width="4"/>
  <text x="480" y="262" text-anchor="middle" font-family="Atkinson Hyperlegible" font-weight="bold" font-size="28" fill="#2B1B0C">{title_esc}</text>
  <text x="260" y="360" text-anchor="middle" font-family="Atkinson Hyperlegible" font-weight="bold" font-size="24" fill="#80F040">Guardian Score: {score_pct}%</text>
  <text x="700" y="360" text-anchor="middle" font-family="Atkinson Hyperlegible" font-weight="bold" font-size="24" fill="#4AEDD9">Concepts Mastered: {kus_mastered}</text>
  <text x="480" y="450" text-anchor="middle" font-family="Atkinson Hyperlegible" font-size="18" fill="#B6B2A8">World Seed: {seed_esc}  |  Awarded: {date_esc}</text>
  <text x="480" y="530" text-anchor="middle" font-family="Atkinson Hyperlegible" font-size="15" fill="#9B6BFF">{disclosure_esc}</text>
</svg>"##
    )
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_render_svg_to_png_produces_valid_png_signature() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="60" viewBox="0 0 120 60">
            <rect width="120" height="60" fill="#2B2B33"/>
            <rect x="4" y="4" width="112" height="52" fill="#6FCF4A"/>
            <text x="12" y="34" font-family="Atkinson Hyperlegible" font-size="14" fill="#FFFFFF">E-MINECRAFT</text>
        </svg>"##;
        let png = render_svg_to_png(svg, 2, 4096).expect("png render succeeds");
        assert!(png.len() > 100);
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    }

    #[test]
    fn test_world_mastered_certificate_rasterizes_to_png() {
        let svg = build_certificate_svg(
            "Photosynthesis & Light Reactions",
            90,
            32,
            "9F27C0DE",
            "2026-11-25",
        );
        let png = render_svg_to_png(&svg, 2, 2048).expect("certificate png renders");
        assert!(png.len() > 2000);
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    }
}
