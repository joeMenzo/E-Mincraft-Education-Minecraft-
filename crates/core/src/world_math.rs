use crate::schemas::WorldSize;
use serde::{Deserialize, Serialize};

/// Mutable-dimension view used by the world manifest (PRD §20.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldDimensions {
    pub x: u32,
    pub z: u32,
    pub y: u32,
}

pub const WORLD_HEIGHT: u32 = 64;
pub const CHUNK_SIDE: u32 = 16;
pub const MIN_WORLD_SIDE: u32 = 100;
pub const MAX_WORLD_SIDE: u32 = 256;
pub const MAX_WORLD_KUS: usize = 260;
pub const MIN_CLUSTER_SPACING_BLOCKS: f64 = 12.0;
pub const MAX_PATH_DISTANCE_BLOCKS: f64 = 40.0;

pub const fn world_dimensions_for_ku_count(ku_count: usize) -> WorldSize {
    let side = match ku_count {
        0..=25 => 100,
        26..=80 => 128,
        81..=200 => 192,
        _ => 256,
    };
    WorldSize {
        x: side,
        z: side,
        y: WORLD_HEIGHT,
    }
}

pub fn distance_2d(a: [i32; 2], b: [i32; 2]) -> f64 {
    let dx = f64::from(a[0] - b[0]);
    let dz = f64::from(a[1] - b[1]);
    (dx * dx + dz * dz).sqrt()
}

pub const fn block_to_chunk(x: i32, z: i32) -> (i32, i32) {
    (
        x.div_euclid(CHUNK_SIDE as i32),
        z.div_euclid(CHUNK_SIDE as i32),
    )
}
