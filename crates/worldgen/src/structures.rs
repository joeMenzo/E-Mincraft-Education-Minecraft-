//! The Library spawn hub (`FR-308`), Coverage Board, and regional structures (`§8.2`).
use emc_core::schemas::{Placement, RegionManifest, SpawnPoint, StructurePlacementType, XZ};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryHubStructure {
    pub spawn: SpawnPoint,
    pub monument_at: XZ,
    pub coverage_board_at: XZ,
    pub tutorial_signs: Vec<(XZ, String)>,
}

pub fn build_library_hub(size_x: u32, size_z: u32, document_title: &str) -> LibraryHubStructure {
    let cx = (size_x / 2) as i32;
    let cz = (size_z / 2) as i32;
    let spawn = SpawnPoint {
        x: cx,
        y: 34,
        z: cz,
        structure: "library_hub".to_string(),
        document_title: Some(document_title.to_string()),
    };

    LibraryHubStructure {
        spawn,
        monument_at: [cx, cz - 4],
        coverage_board_at: [cx + 4, cz - 4],
        tutorial_signs: vec![
            (
                [cx - 3, cz - 2],
                "Hold LMB to mine glowing Knowledge Ores!".to_string(),
            ),
            (
                [cx, cz - 2],
                "Press E to open your Codex and review cards.".to_string(),
            ),
            (
                [cx + 3, cz - 2],
                "Learn 60% of a region to unlock the next Rune Door!".to_string(),
            ),
        ],
    }
}

pub fn build_structure_placements(
    regions: &[RegionManifest],
    ku_counts_per_region: &[usize],
    size_x: u32,
    size_z: u32,
) -> Vec<Placement> {
    let mut out = Vec::new();
    for (idx, region) in regions.iter().enumerate() {
        let ku_count = ku_counts_per_region.get(idx).copied().unwrap_or(1);
        let chest_count = (ku_count / 3).max(1);
        let base_x = region.beacon_plaza[0];
        let base_z = region.beacon_plaza[1];

        for c in 0..chest_count {
            let cx = (base_x + 3 + (c as i32 * 3)).clamp(2, size_x as i32 - 3);
            let cz = (base_z - 3 + (c as i32 * 2)).clamp(2, size_z as i32 - 3);
            out.push(Placement::Structure {
                structure_type: StructurePlacementType::QuizChest,
                region: Some(region.id.clone()),
                at: [cx, cz],
            });
        }

        out.push(Placement::Structure {
            structure_type: StructurePlacementType::ChapterStone,
            region: Some(region.id.clone()),
            at: [
                (region.gate.at[0] + 1).clamp(2, size_x as i32 - 3),
                region.gate.at[1].clamp(2, size_z as i32 - 3),
            ],
        });
    }

    // Place the Knowledge Guardian Shrine in the final region (or world corner)
    let shrine_at = if let Some(last) = regions.last() {
        [
            (last.beacon_plaza[0] + 4).clamp(4, size_x as i32 - 4),
            (last.beacon_plaza[1] + 4).clamp(4, size_z as i32 - 4),
        ]
    } else {
        [size_x as i32 - 10, size_z as i32 - 10]
    };
    out.push(Placement::Structure {
        structure_type: StructurePlacementType::GuardianShrine,
        region: None,
        at: shrine_at,
    });

    out
}
