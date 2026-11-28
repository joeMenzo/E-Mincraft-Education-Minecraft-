//! Dedicated WASM Web Worker for off-thread chunk RLE decode and greedy meshing (`ADR-F02`).

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MeshJobHeader {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub generation: u32,
    pub cb_pattern_enabled: bool,
}
