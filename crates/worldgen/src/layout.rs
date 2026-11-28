//! Region polygon layout, biome assignment, and Rune Door gates (`§8.2`, `FR-306`).
use emc_core::schemas::{LandmarkType, RegionGate, RegionLandmark, RegionManifest, XZ};
use emc_core::theme::WorldTheme;

#[derive(Clone, Debug)]
pub struct ChapterSpec {
    pub chapter_ref: String,
    pub title: String,
    pub heading_refs: Vec<String>,
}

pub fn build_regions(
    chapters: &[ChapterSpec],
    size_x: u32,
    size_z: u32,
    theme: WorldTheme,
) -> Vec<RegionManifest> {
    let count = chapters.len().max(1);
    let sx = size_x as i32;
    let sz = size_z as i32;
    let margin = 4i32;
    let usable_x = (sx - 2 * margin).max(40);
    let usable_z = (sz - 2 * margin).max(40);

    let cols = ((count as f64).sqrt().ceil() as i32).max(1);
    let rows = ((count as i32) + cols - 1) / cols;
    let cell_w = (usable_x / cols).max(20);
    let cell_h = (usable_z / rows).max(20);

    let biomes = [
        theme.default_biome(),
        "crystal_forest",
        "meadow_hills",
        "sandstone_ruins",
        "enchanted_grove",
        "sky_archipelago",
    ];
    let landmark_types = [
        LandmarkType::Grove,
        LandmarkType::Tower,
        LandmarkType::Ruin,
        LandmarkType::LabBench,
    ];

    let mut regions = Vec::with_capacity(count);
    for idx in 0..count {
        let r_num = idx + 1;
        let col = (idx as i32) % cols;
        let row = (idx as i32) / cols;
        let x0 = (margin + col * cell_w).clamp(2, sx - 12);
        let z0 = (margin + row * cell_h).clamp(2, sz - 12);
        let x1 = (x0 + cell_w - 2).clamp(x0 + 10, sx - 2);
        let z1 = (z0 + cell_h - 2).clamp(z0 + 10, sz - 2);

        let mid_x = (x0 + x1) / 2;
        let mid_z = (z0 + z1) / 2;

        let (chapter_ref, name, headings) = if let Some(ch) = chapters.get(idx) {
            (
                ch.chapter_ref.clone(),
                ch.title.clone(),
                ch.heading_refs.clone(),
            )
        } else {
            (
                format!("ch_{r_num}"),
                format!("Region {r_num}: Discovery Grounds"),
                vec![format!("h_{r_num}_1")],
            )
        };

        let mut landmarks = Vec::new();
        for (h_idx, h_ref) in headings.iter().take(4).enumerate() {
            let lx = (x0 + 4 + (h_idx as i32 * 5)).clamp(x0 + 2, x1 - 2);
            let lz = (z0 + 4 + (h_idx as i32 * 4)).clamp(z0 + 2, z1 - 2);
            landmarks.push(RegionLandmark {
                landmark_type: landmark_types[(idx + h_idx) % landmark_types.len()],
                heading_ref: h_ref.clone(),
                at: [lx, lz],
            });
        }
        if landmarks.is_empty() {
            landmarks.push(RegionLandmark {
                landmark_type: landmark_types[idx % landmark_types.len()],
                heading_ref: format!("h_{r_num}_1"),
                at: [(x0 + mid_x) / 2, (z0 + mid_z) / 2],
            });
        }

        let gate_at: XZ = [x0 + 2, mid_z];
        let beacon_plaza: XZ = [mid_x, mid_z];

        regions.push(RegionManifest {
            id: format!("r{r_num}"),
            name: name.clone(),
            signpost_line: Some(format!("Welcome to {name}")),
            chapter_ref,
            biome: biomes[idx % biomes.len()].to_string(),
            polygon: vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]],
            gate: RegionGate {
                gate_type: "rune_door".to_string(),
                requires_learned_pct: if idx == 0 { 0 } else { 60 },
                at: gate_at,
            },
            landmarks,
            beacon_plaza,
            streamed_ready: true,
        });
    }

    regions
}
