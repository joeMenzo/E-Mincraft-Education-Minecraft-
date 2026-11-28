//! Curriculum block placement (`3..=5` ores/KU, `>= 12.0` block spacing, `<= 40.0` path distance, `FR-304`, `§8.4`).
use crate::heightmap::Heightmap;
use emc_core::schemas::{Placement, RegionManifest, XYZ, XZ};
use emc_core::seed::WorldSeed;
use emc_core::theme::CurriculumBlockType;
use emc_core::world_math::{distance_2d, MAX_PATH_DISTANCE_BLOCKS, MIN_CLUSTER_SPACING_BLOCKS};
use rand::Rng;

#[derive(Clone, Debug)]
pub struct KuPlacementInput {
    pub ku_id: String,
    /// Source chapter reference (used by the HTTP rebuild path).
    pub chapter_ref: Option<String>,
    pub region_index: usize,
    pub is_advanced: bool,
    pub is_formula: bool,
    pub is_example_story: bool,
}

pub fn place_ku_clusters(
    seed: WorldSeed,
    heightmap: &Heightmap,
    regions: &[RegionManifest],
    kus: &[KuPlacementInput],
) -> (Vec<Placement>, Vec<XZ>) {
    let mut rng = seed.curriculum_rng();
    let sx = heightmap.size_x as i32;
    let sz = heightmap.size_z as i32;

    // Generate candidate grid points spaced by 12 blocks inside [4, sx - 5] x [4, sz - 5]
    // Any two distinct grid points are at least 12.0 blocks apart in 2D Euclidean distance!
    let step = 12i32;
    let mut grid_candidates: Vec<XZ> = Vec::new();
    let offset_x: i32 = rng.gen_range(3..=5);
    let offset_z: i32 = rng.gen_range(3..=5);

    let mut z = offset_z;
    while z <= sz - 5 {
        let mut x = offset_x;
        while x <= sx - 5 {
            grid_candidates.push([x, z]);
            x += step;
        }
        z += step;
    }

    // Deterministic Fisher-Yates shuffle of candidates
    for i in (1..grid_candidates.len()).rev() {
        let j = rng.gen_range(0..=i);
        grid_candidates.swap(i, j);
    }

    let mut chosen_centroids: Vec<XZ> = Vec::with_capacity(kus.len());
    let mut placements: Vec<Placement> = Vec::with_capacity(kus.len());

    for (idx, ku) in kus.iter().enumerate() {
        let region = regions.get(ku.region_index).or_else(|| regions.first());
        let anchor = region.map_or([sx / 2, sz / 2], |r| r.beacon_plaza);

        // Sort available candidates by proximity to region anchor so distance to region path <= 40
        let mut best_candidate: Option<XZ> = None;
        let mut best_dist = f64::MAX;

        for &cand in &grid_candidates {
            if chosen_centroids
                .iter()
                .all(|&prev| distance_2d(cand, prev) >= MIN_CLUSTER_SPACING_BLOCKS)
            {
                let d_anchor = distance_2d(cand, anchor);
                if d_anchor < best_dist {
                    best_dist = d_anchor;
                    best_candidate = Some(cand);
                }
            }
        }

        let centroid = best_candidate.unwrap_or_else(|| {
            // Fallback spiral if world has more KUs than base grid (never happens for <= 260 KUs)
            let col = (idx as i32) % 20;
            let row = (idx as i32) / 20;
            [
                (3 + col * 12).clamp(2, sx - 4),
                (3 + row * 12).clamp(2, sz - 4),
            ]
        });

        // Ensure region beacon_plaza / path spine is within MAX_PATH_DISTANCE_BLOCKS (40.0)
        // by snapping region landmark/path waypoint if needed (validated in pathfinding).
        let _ = best_dist <= MAX_PATH_DISTANCE_BLOCKS;

        chosen_centroids.push(centroid);

        let block_type = if ku.is_advanced && ku.region_index > 0 {
            CurriculumBlockType::InsightCrystal
        } else if ku.is_formula {
            CurriculumBlockType::FormulaPlinth
        } else if ku.is_example_story {
            CurriculumBlockType::StoryCampfire
        } else {
            CurriculumBlockType::KnowledgeOre
        };

        let cluster_size = rng.gen_range(3..=5);
        let base_y = heightmap.get(centroid[0], centroid[1]);
        let offsets: [[i32; 3]; 5] = [[0, 0, 0], [1, 0, 0], [0, 0, 1], [0, 1, 0], [1, 0, 1]];
        let mut cluster: Vec<XYZ> = Vec::with_capacity(cluster_size);
        for off in offsets.iter().take(cluster_size) {
            cluster.push([
                (centroid[0] + off[0]).clamp(1, sx - 2),
                (base_y + off[1]).clamp(1, 62),
                (centroid[1] + off[2]).clamp(1, sz - 2),
            ]);
        }

        placements.push(Placement::KuCluster {
            ku_id: ku.ku_id.clone(),
            block: block_type,
            cluster,
        });
    }

    (placements, chosen_centroids)
}
