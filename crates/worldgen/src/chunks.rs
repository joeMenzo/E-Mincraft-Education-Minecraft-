//! `16x16x64` palette-indexed RLE voxel chunk generator and decoration re-roller (`NFR-03`, `FR-303`, `ADR-005`).
//! Generates distinct, authentic 3D voxel terrain & structures for all 5 canonical `WorldTheme` modes:
//! - `FloatingIslands`: sculpted sky islands with tapered rocky undersides, oak-plank sky bridges, and drifting clouds
//! - `RuinsAndDesertTemples`: golden sandstone dunes, temple pillars, mossy ruins, and obelisks
//! - `CrystalCavesLabs`: deepslate & mossy cavern halls, crystal glass spires, and vaulted stalactite ceilings
//! - `EnchantedForest`: lush mossy glades, tall 3D voxel trees with glowing lanterns, and wildflowers
//! - `ClassicOverworld`: rolling green hills, 3D oak trees, wildflowers, and trail lanterns

use crate::heightmap::Heightmap;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use emc_core::schemas::{ChunkData, Placement, RegionManifest, WorldManifest};
use emc_core::seed::WorldSeed;
use emc_core::theme::WorldTheme;
use rand::Rng;
use std::collections::HashSet;

// Palette indices shared across all themes (compact, 0..16 fits in u8 RLE)
const IDX_AIR: u8 = 0;
const IDX_BEDROCK: u8 = 1;
const IDX_DEEPSLATE: u8 = 2;
const IDX_STONE: u8 = 3;
const IDX_DIRT: u8 = 4;
const IDX_GRASS: u8 = 5;
const IDX_ORE: u8 = 6;
const IDX_FLOWER: u8 = 7;
const IDX_LANTERN: u8 = 8;
const IDX_SANDSTONE: u8 = 9;
const IDX_MOSSY_STONE: u8 = 10;
const IDX_CRYSTAL_GLASS: u8 = 11;
const IDX_CLOUD: u8 = 12;
const IDX_OAK_PLANKS: u8 = 13;
const IDX_OAK_LOG: u8 = 14;
const IDX_OAK_LEAVES: u8 = 15;
const IDX_COBBLESTONE: u8 = 16;

fn canonical_palette() -> Vec<String> {
    vec![
        "air".to_string(),             // 0
        "border_bedrock".to_string(),  // 1
        "deepslate".to_string(),       // 2
        "stone".to_string(),           // 3
        "dirt".to_string(),            // 4
        "grass_block".to_string(),     // 5
        "knowledge_ore".to_string(),   // 6
        "oak_sapling".to_string(),     // 7
        "lantern".to_string(),         // 8
        "sandstone_block".to_string(), // 9
        "mossy_stone".to_string(),     // 10
        "crystal_glass".to_string(),   // 11
        "cloud_block".to_string(),     // 12
        "oak_planks".to_string(),      // 13
        "oak_log".to_string(),         // 14
        "oak_leaves".to_string(),      // 15
        "cobblestone".to_string(),     // 16
    ]
}

fn parse_theme(raw: &str) -> WorldTheme {
    match raw {
        "floating_islands" => WorldTheme::FloatingIslands,
        "crystal_caves_labs" => WorldTheme::CrystalCavesLabs,
        "ruins_and_desert_temples" | "ruins_desert_temples" => WorldTheme::RuinsAndDesertTemples,
        "enchanted_forest" | "enchanted_forest_science" => WorldTheme::EnchantedForest,
        _ => WorldTheme::ClassicOverworld,
    }
}

/// Regenerates chunks for one stored region (HTTP `GET /worlds/{id}/regions/{rid}`).
pub fn generate_region_chunks_for_manifest(
    manifest: &WorldManifest,
    region_id: &str,
) -> Vec<ChunkData> {
    let seed =
        WorldSeed::from_hex(&manifest.seed).unwrap_or_else(|| WorldSeed::from_u32(0x9f27c0de));
    let heightmap = Heightmap::generate(seed, manifest.size.x, manifest.size.z);
    let region = match manifest.regions.iter().find(|r| r.id == region_id) {
        Some(region) => region,
        None => return Vec::new(),
    };
    let theme = parse_theme(&manifest.theme);
    generate_region_chunks_with_theme(
        seed,
        manifest.decoration_nonce,
        &heightmap,
        region,
        &manifest.placements,
        theme,
        [manifest.spawn.x, manifest.spawn.z],
        &manifest.regions,
    )
}

/// Backwards-compatible entry point used by existing determinism/RLE unit tests.
pub fn generate_region_chunks(
    seed: WorldSeed,
    decoration_nonce: u32,
    heightmap: &Heightmap,
    region: &RegionManifest,
    placements: &[Placement],
) -> Vec<ChunkData> {
    generate_region_chunks_with_theme(
        seed,
        decoration_nonce,
        heightmap,
        region,
        placements,
        WorldTheme::ClassicOverworld,
        [(heightmap.size_x / 2) as i32, (heightmap.size_z / 2) as i32],
        std::slice::from_ref(region),
    )
}

#[derive(Clone, Copy)]
struct IslandAnchor {
    x: f32,
    z: f32,
    radius: f32,
}

fn collect_island_anchors(
    spawn: [i32; 2],
    regions: &[RegionManifest],
    placements: &[Placement],
) -> Vec<IslandAnchor> {
    let mut anchors = vec![IslandAnchor {
        x: spawn[0] as f32,
        z: spawn[1] as f32,
        radius: 13.5,
    }];
    for r in regions {
        anchors.push(IslandAnchor {
            x: r.beacon_plaza[0] as f32,
            z: r.beacon_plaza[1] as f32,
            radius: 11.5,
        });
        anchors.push(IslandAnchor {
            x: r.gate.at[0] as f32,
            z: r.gate.at[1] as f32,
            radius: 7.5,
        });
        for lm in &r.landmarks {
            anchors.push(IslandAnchor {
                x: lm.at[0] as f32,
                z: lm.at[1] as f32,
                radius: 7.5,
            });
        }
    }
    for p in placements {
        match p {
            Placement::KuCluster { cluster, .. } => {
                if let Some(first) = cluster.first() {
                    anchors.push(IslandAnchor {
                        x: first[0] as f32,
                        z: first[2] as f32,
                        radius: 8.5,
                    });
                }
            }
            Placement::Structure { at, .. } => {
                anchors.push(IslandAnchor {
                    x: at[0] as f32,
                    z: at[1] as f32,
                    radius: 8.0,
                });
            }
        }
    }
    anchors
}

/// Deterministic spatial hash in `0..1000` for decorations/clouds/trees (invariant across chunk borders).
fn hash_xz(seed_u32: u32, nonce: u32, x: i32, z: i32) -> u32 {
    let mut h = seed_u32.wrapping_mul(0x9E37_79B1)
        ^ nonce.wrapping_mul(0x85EB_CA77)
        ^ (x as u32).wrapping_mul(0xC2B2_AE3D)
        ^ (z as u32).wrapping_mul(0x27D4_EB2F);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h % 1000
}

/// Distance from point `(px, pz)` to line segment `(ax, az)-(bx, bz)`.
fn dist_to_segment(px: f32, pz: f32, ax: f32, az: f32, bx: f32, bz: f32) -> f32 {
    let dx = bx - ax;
    let dz = bz - az;
    let len_sq = dx * dx + dz * dz;
    if len_sq < 1e-4 {
        return ((px - ax).powi(2) + (pz - az).powi(2)).sqrt();
    }
    let t = (((px - ax) * dx + (pz - az) * dz) / len_sq).clamp(0.0, 1.0);
    let proj_x = ax + t * dx;
    let proj_z = az + t * dz;
    ((px - proj_x).powi(2) + (pz - proj_z).powi(2)).sqrt()
}

/// Evaluates how deep a Floating Island extends below `surf_y` at `(wx, wz)`,
/// returning `Some((depth_below_surf, is_bridge))` or `None` for open sky void.
fn floating_island_column(
    wx: i32,
    wz: i32,
    seed_u32: u32,
    spawn: [i32; 2],
    anchors: &[IslandAnchor],
) -> Option<(i32, bool)> {
    let fx = wx as f32;
    let fz = wz as f32;
    // Organic coastline wobble so islands look hand-sculpted rather than sterile circles
    let wobble = ((fx * 0.21 + (seed_u32 & 0xFF) as f32).sin()
        + (fz * 0.19 - ((seed_u32 >> 8) & 0xFF) as f32).cos())
        * 1.4;

    let mut best_norm = f32::INFINITY;
    for a in anchors {
        let dist = ((fx - a.x).powi(2) + (fz - a.z).powi(2)).sqrt();
        let eff_r = (a.radius + wobble).max(4.5);
        let norm = dist / eff_r;
        if norm < best_norm {
            best_norm = norm;
        }
    }

    if best_norm <= 1.0 {
        // Tapered rocky underside: deep cone near center (8..9 blocks), thin rim (2 blocks) at edge!
        let factor = (1.0 - best_norm * best_norm).max(0.0);
        let depth = 2 + (factor * 7.5).round() as i32;
        return Some((depth, false));
    }

    // Check sky-bridges connecting spawn hub to every island anchor (3 blocks wide, super walkable!)
    let sx = spawn[0] as f32;
    let sz = spawn[1] as f32;
    for a in anchors.iter().skip(1) {
        if dist_to_segment(fx, fz, sx, sz, a.x, a.z) <= 1.65 {
            return Some((1, true));
        }
    }
    // Also connect neighboring anchors sequentially so the archipelago forms a scenic sky loop!
    for win in anchors.windows(2) {
        let a = win[0];
        let b = win[1];
        let sep = ((a.x - b.x).powi(2) + (a.z - b.z).powi(2)).sqrt();
        if sep < 52.0 && dist_to_segment(fx, fz, a.x, a.z, b.x, b.z) <= 1.55 {
            return Some((1, true));
        }
    }

    None
}

#[allow(clippy::too_many_arguments)]
pub fn generate_region_chunks_with_theme(
    seed: WorldSeed,
    decoration_nonce: u32,
    heightmap: &Heightmap,
    region: &RegionManifest,
    placements: &[Placement],
    theme: WorldTheme,
    spawn: [i32; 2],
    all_regions: &[RegionManifest],
) -> Vec<ChunkData> {
    let mut min_x = heightmap.size_x as i32;
    let mut max_x = 0i32;
    let mut min_z = heightmap.size_z as i32;
    let mut max_z = 0i32;
    for pt in &region.polygon {
        min_x = min_x.min(pt[0]);
        max_x = max_x.max(pt[0]);
        min_z = min_z.min(pt[1]);
        max_z = max_z.max(pt[1]);
    }

    let cx_start = min_x.div_euclid(16);
    let cx_end = max_x.div_euclid(16);
    let cz_start = min_z.div_euclid(16);
    let cz_end = max_z.div_euclid(16);

    let mut curriculum_footprints: HashSet<(i32, i32)> = HashSet::new();
    for p in placements {
        match p {
            Placement::KuCluster { cluster, .. } => {
                for b in cluster {
                    curriculum_footprints.insert((b[0], b[2]));
                }
            }
            Placement::Structure { at, .. } => {
                curriculum_footprints.insert((at[0], at[1]));
            }
        }
    }

    let island_anchors = if theme == WorldTheme::FloatingIslands {
        collect_island_anchors(spawn, all_regions, placements)
    } else {
        Vec::new()
    };

    let mut dec_rng = seed.decoration_rng(decoration_nonce);
    let mut chunks = Vec::new();
    let palette = canonical_palette();

    for cz in cz_start..=cz_end {
        for cx in cx_start..=cx_end {
            let mut voxels = vec![IDX_AIR; 16 * 16 * 64];
            let mut set_v = |lx: usize, lz: usize, y: i32, v: u8| {
                if (0..64).contains(&y) {
                    voxels[(lx * 16 + lz) * 64 + (y as usize)] = v;
                }
            };
            let mut tree_sites: Vec<(usize, usize, i32)> = Vec::new();
            let mut pillar_sites: Vec<(usize, usize, i32, u8)> = Vec::new();

            for lx in 0..16usize {
                for lz in 0..16usize {
                    let wx = cx * 16 + (lx as i32);
                    let wz = cz * 16 + (lz as i32);
                    let surf_y = heightmap.get(wx, wz);
                    let is_curr = curriculum_footprints.contains(&(wx, wz));
                    let near_spawn = (wx - spawn[0]).abs() <= 4 && (wz - spawn[1]).abs() <= 4;
                    let dec_roll: u8 = dec_rng.gen_range(0..100);
                    let h_dec = hash_xz(seed.seed_u32, decoration_nonce, wx, wz);

                    match theme {
                        WorldTheme::FloatingIslands => {
                            if let Some((depth, is_bridge)) = floating_island_column(
                                wx,
                                wz,
                                seed.seed_u32,
                                spawn,
                                &island_anchors,
                            ) {
                                if is_bridge {
                                    // Suspended oak-plank sky bridge connecting floating islands!
                                    set_v(lx, lz, surf_y, IDX_OAK_PLANKS);
                                    if !is_curr && (wx + wz).rem_euclid(9) == 0 && h_dec < 220 {
                                        set_v(lx, lz, surf_y + 1, IDX_LANTERN);
                                    }
                                } else {
                                    let bottom_y = (surf_y - depth).max(4);
                                    for y in bottom_y..=surf_y {
                                        let v = if y == surf_y {
                                            IDX_GRASS
                                        } else if y == surf_y - 1 {
                                            IDX_DIRT
                                        } else if y > bottom_y + 1 {
                                            IDX_STONE
                                        } else {
                                            IDX_DEEPSLATE
                                        };
                                        set_v(lx, lz, y, v);
                                    }
                                    if is_curr {
                                        set_v(lx, lz, surf_y + 1, IDX_ORE);
                                    } else if !near_spawn
                                        && (2..=13).contains(&lx)
                                        && (2..=13).contains(&lz)
                                        && depth >= 6
                                        && h_dec < 14
                                    {
                                        tree_sites.push((lx, lz, surf_y + 1));
                                    } else if !near_spawn && dec_roll < 3 {
                                        set_v(lx, lz, surf_y + 1, IDX_FLOWER);
                                    } else if !near_spawn && dec_roll == 3 {
                                        set_v(lx, lz, surf_y + 1, IDX_LANTERN);
                                    }
                                }
                            } else {
                                // Open sky void between islands + fluffy drifting cloud banks below & high above!
                                let c_wave =
                                    ((wx as f32) * 0.11).sin() * ((wz as f32) * 0.11).cos();
                                if c_wave > 0.42 {
                                    set_v(lx, lz, 12, IDX_CLOUD);
                                    if c_wave > 0.62 {
                                        set_v(lx, lz, 13, IDX_CLOUD);
                                    }
                                }
                                let hi_wave = ((wx as f32) * 0.08 + 1.7).cos()
                                    * ((wz as f32) * 0.09 - 0.9).sin();
                                if hi_wave > 0.58 {
                                    set_v(lx, lz, 51, IDX_CLOUD);
                                }
                            }
                        }

                        WorldTheme::RuinsAndDesertTemples => {
                            for y in 0..64 {
                                let v = if heightmap.is_border_bedrock(wx, y, wz) {
                                    IDX_BEDROCK
                                } else if y < surf_y - 4 {
                                    IDX_DEEPSLATE
                                } else if y < surf_y - 2 {
                                    IDX_STONE
                                } else if y <= surf_y {
                                    IDX_SANDSTONE
                                } else if y == surf_y + 1 && is_curr {
                                    IDX_ORE
                                } else {
                                    IDX_AIR
                                };
                                if v != IDX_AIR {
                                    set_v(lx, lz, y, v);
                                }
                            }
                            if !is_curr && !near_spawn {
                                if (2..=13).contains(&lx) && (2..=13).contains(&lz) && h_dec < 10 {
                                    pillar_sites.push((lx, lz, surf_y + 1, IDX_SANDSTONE));
                                } else if dec_roll == 4 {
                                    set_v(lx, lz, surf_y + 1, IDX_LANTERN);
                                } else if dec_roll < 3 {
                                    set_v(lx, lz, surf_y + 1, IDX_MOSSY_STONE);
                                }
                            }
                        }

                        WorldTheme::CrystalCavesLabs => {
                            let ceil_y = (56
                                + (((wx as f32) * 0.16).sin() * 2.5
                                    + ((wz as f32) * 0.16).cos() * 2.5)
                                    .round() as i32)
                                .clamp(52, 61);
                            for y in 0..64 {
                                let v = if heightmap.is_border_bedrock(wx, y, wz) {
                                    IDX_BEDROCK
                                } else if y >= ceil_y {
                                    if y == ceil_y && h_dec < 90 {
                                        IDX_CRYSTAL_GLASS
                                    } else {
                                        IDX_DEEPSLATE
                                    }
                                } else if y < surf_y - 2 {
                                    IDX_DEEPSLATE
                                } else if y < surf_y {
                                    IDX_STONE
                                } else if y == surf_y {
                                    if h_dec < 280 {
                                        IDX_MOSSY_STONE
                                    } else {
                                        IDX_DEEPSLATE
                                    }
                                } else if y == surf_y + 1 && is_curr {
                                    IDX_ORE
                                } else {
                                    IDX_AIR
                                };
                                if v != IDX_AIR {
                                    set_v(lx, lz, y, v);
                                }
                            }
                            if !is_curr && !near_spawn {
                                if (2..=13).contains(&lx) && (2..=13).contains(&lz) && h_dec < 15 {
                                    pillar_sites.push((lx, lz, surf_y + 1, IDX_CRYSTAL_GLASS));
                                } else if dec_roll < 3 {
                                    set_v(lx, lz, surf_y + 1, IDX_LANTERN);
                                }
                            }
                        }

                        WorldTheme::EnchantedForest => {
                            for y in 0..64 {
                                let v = if heightmap.is_border_bedrock(wx, y, wz) {
                                    IDX_BEDROCK
                                } else if y < surf_y - 3 {
                                    IDX_DEEPSLATE
                                } else if y < surf_y - 1 {
                                    IDX_STONE
                                } else if y == surf_y - 1 {
                                    IDX_DIRT
                                } else if y == surf_y {
                                    if h_dec < 160 {
                                        IDX_MOSSY_STONE
                                    } else {
                                        IDX_GRASS
                                    }
                                } else if y == surf_y + 1 && is_curr {
                                    IDX_ORE
                                } else {
                                    IDX_AIR
                                };
                                if v != IDX_AIR {
                                    set_v(lx, lz, y, v);
                                }
                            }
                            if !is_curr && !near_spawn {
                                if (2..=13).contains(&lx) && (2..=13).contains(&lz) && h_dec < 18 {
                                    tree_sites.push((lx, lz, surf_y + 1));
                                } else if dec_roll < 5 {
                                    set_v(lx, lz, surf_y + 1, IDX_FLOWER);
                                } else if dec_roll == 5 {
                                    set_v(lx, lz, surf_y + 1, IDX_LANTERN);
                                }
                            }
                        }

                        WorldTheme::ClassicOverworld => {
                            for y in 0..64 {
                                let v = if heightmap.is_border_bedrock(wx, y, wz) {
                                    IDX_BEDROCK
                                } else if y < surf_y - 3 {
                                    IDX_DEEPSLATE
                                } else if y < surf_y - 1 {
                                    IDX_STONE
                                } else if y == surf_y - 1 {
                                    IDX_DIRT
                                } else if y == surf_y {
                                    IDX_GRASS
                                } else if y == surf_y + 1 && is_curr {
                                    IDX_ORE
                                } else if y == surf_y + 1 && !is_curr && !near_spawn && dec_roll < 4
                                {
                                    IDX_FLOWER
                                } else if y == surf_y + 1
                                    && !is_curr
                                    && !near_spawn
                                    && dec_roll == 4
                                {
                                    IDX_LANTERN
                                } else {
                                    IDX_AIR
                                };
                                if v != IDX_AIR {
                                    set_v(lx, lz, y, v);
                                }
                            }
                            if !is_curr
                                && !near_spawn
                                && (2..=13).contains(&lx)
                                && (2..=13).contains(&lz)
                                && h_dec < 8
                            {
                                tree_sites.push((lx, lz, surf_y + 1));
                            }
                        }
                    }
                }
            }

            // Stamp 3D voxel trees cleanly inside chunk bounds
            for (tx, tz, base_y) in tree_sites {
                let trunk_h = if theme == WorldTheme::EnchantedForest {
                    5
                } else {
                    4
                };
                for dy in 0..trunk_h {
                    set_v(tx, tz, base_y + dy, IDX_OAK_LOG);
                }
                let canopy_y = base_y + trunk_h - 1;
                for dx in -2i32..=2 {
                    for dz in -2i32..=2 {
                        let nx = tx as i32 + dx;
                        let nz = tz as i32 + dz;
                        if !(0..16).contains(&nx) || !(0..16).contains(&nz) {
                            continue;
                        }
                        if dx.abs() + dz.abs() <= 3 {
                            if !(dx == 0 && dz == 0) {
                                set_v(nx as usize, nz as usize, canopy_y, IDX_OAK_LEAVES);
                            }
                            if dx.abs() + dz.abs() <= 2 {
                                set_v(nx as usize, nz as usize, canopy_y + 1, IDX_OAK_LEAVES);
                            }
                        }
                    }
                }
                set_v(tx, tz, canopy_y + 2, IDX_OAK_LEAVES);
                if theme == WorldTheme::EnchantedForest {
                    set_v(tx + 1, tz, canopy_y - 1, IDX_LANTERN);
                }
            }

            // Stamp Desert Temple pillars or Crystal Spires
            for (px, pz, base_y, mat) in pillar_sites {
                let h = if mat == IDX_CRYSTAL_GLASS { 5 } else { 4 };
                for dy in 0..h {
                    set_v(px, pz, base_y + dy, mat);
                }
                if mat == IDX_SANDSTONE {
                    set_v(px, pz, base_y, IDX_COBBLESTONE);
                    set_v(px, pz, base_y + h, IDX_LANTERN);
                } else {
                    // Crystalline cluster shoulders
                    set_v(px + 1, pz, base_y, mat);
                    set_v(px, pz + 1, base_y + 1, mat);
                }
            }

            let rle_bytes = encode_rle(&voxels);
            chunks.push(ChunkData {
                cx,
                cz,
                palette: palette.clone(),
                rle_base64: BASE64.encode(rle_bytes),
            });
        }
    }

    chunks
}

pub fn encode_rle(voxels: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if voxels.is_empty() {
        return out;
    }
    let mut current = voxels[0];
    let mut run_len = 1u16;
    for &v in &voxels[1..] {
        if v == current && run_len < u16::MAX {
            run_len += 1;
        } else {
            out.push(current);
            out.extend_from_slice(&run_len.to_le_bytes());
            current = v;
            run_len = 1;
        }
    }
    out.push(current);
    out.extend_from_slice(&run_len.to_le_bytes());
    out
}

pub fn decode_rle(rle: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 2 < rle.len() {
        let val = rle[i];
        let count = u16::from_le_bytes([rle[i + 1], rle[i + 2]]) as usize;
        out.resize(out.len() + count, val);
        i += 3;
    }
    out
}
