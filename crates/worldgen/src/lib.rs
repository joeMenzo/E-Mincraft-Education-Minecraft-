pub mod chunks;
pub mod heightmap;
pub mod layout;
pub mod pathfinding;
pub mod placement;
pub mod structures;

use crate::heightmap::Heightmap;
use crate::layout::{build_regions, ChapterSpec};
use crate::pathfinding::ensure_all_targets_reachable;
use crate::placement::place_ku_clusters;
use crate::structures::{build_library_hub, build_structure_placements};
use emc_core::schemas::{
    CoverageReport, ManifestValidation, Placement, WorldManifest, MINI_WORLD_NOTICE, XZ,
};
use emc_core::seed::WorldSeed;
use emc_core::theme::WorldTheme;
use emc_core::world_math::{world_dimensions_for_ku_count, MIN_WORLD_SIDE};

pub use crate::chunks::generate_region_chunks_for_manifest;
pub use crate::layout::ChapterSpec as ChapterBlueprint;
pub use crate::placement::KuPlacementInput;

#[derive(Clone, Debug)]
pub struct WorldBuildInput {
    pub world_id: String,
    pub document_id: String,
    pub document_title: String,
    pub seed: WorldSeed,
    pub decoration_nonce: u32,
    pub pipeline_version: String,
    pub mini_world: bool,
    pub theme: WorldTheme,
    pub coverage: CoverageReport,
    pub chapters: Vec<ChapterSpec>,
    pub kus: Vec<KuPlacementInput>,
}

/// Deterministic Stage 10 World Architect (`FR-301..308`, `§8.1..8.4`, `ADR-005`).
pub fn build_world_manifest(input: &WorldBuildInput) -> (WorldManifest, Heightmap) {
    let size = world_dimensions_for_ku_count(input.kus.len());
    let mut heightmap = Heightmap::generate(input.seed, size.x, size.z);
    let library = build_library_hub(size.x, size.z, &input.document_title);
    let mut regions = build_regions(&input.chapters, size.x, size.z, input.theme);

    let (mut placements, centroids) =
        place_ku_clusters(input.seed, &heightmap, &regions, &input.kus);

    // Ensure every region's beacon_plaza is within 40 blocks of all KUs assigned to that region
    // by centering the region's beacon_plaza on the mean of its KU centroids if present.
    let mut ku_counts_per_region = vec![0usize; regions.len()];
    for (idx, ku) in input.kus.iter().enumerate() {
        if let Some(count) = ku_counts_per_region.get_mut(ku.region_index) {
            *count += 1;
        }
        if let (Some(region), Some(&c)) = (regions.get_mut(ku.region_index), centroids.get(idx)) {
            region.beacon_plaza = c;
        }
    }

    let struct_placements =
        build_structure_placements(&regions, &ku_counts_per_region, size.x, size.z);
    placements.extend(struct_placements);

    // Collect all target XZ coordinates (clusters, landmarks, quiz chests, beacons, guardian shrine)
    let mut targets: Vec<XZ> = Vec::new();
    targets.extend_from_slice(&centroids);
    for r in &regions {
        targets.push(r.beacon_plaza);
        targets.push(r.gate.at);
        for lm in &r.landmarks {
            targets.push(lm.at);
        }
    }
    for p in &placements {
        if let Placement::Structure { at, .. } = p {
            targets.push(*at);
        }
    }

    let spawn_xz = [library.spawn.x, library.spawn.z];
    let all_reachable = ensure_all_targets_reachable(&mut heightmap, spawn_xz, &targets);
    let min_size_ok = size.x >= MIN_WORLD_SIDE && size.z >= MIN_WORLD_SIDE && size.y == 64;
    let placed_ku_count = placements
        .iter()
        .filter(|p| matches!(p, Placement::KuCluster { .. }))
        .count();
    let all_kus_placed = placed_ku_count == input.kus.len();

    let manifest = WorldManifest {
        world_id: input.world_id.clone(),
        document_id: input.document_id.clone(),
        seed: input.seed.to_manifest_hex(),
        seed_display: Some(input.seed.to_display_hex()),
        decoration_nonce: input.decoration_nonce,
        pipeline_version: input.pipeline_version.clone(),
        mini_world: input.mini_world,
        mini_world_notice: if input.mini_world {
            Some(MINI_WORLD_NOTICE.to_string())
        } else {
            None
        },
        size,
        theme: input.theme.as_str().to_string(),
        spawn: library.spawn,
        coverage: input.coverage.clone(),
        regions,
        placements,
        validation: ManifestValidation {
            min_size_ok,
            all_kus_placed,
            all_reachable,
        },
    };

    (manifest, heightmap)
}
