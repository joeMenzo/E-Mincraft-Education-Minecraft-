//! 4-neighbor A* foot reachability validator (`|Δy| <= 1` per step, `§8.4`, `FR-304`).
use crate::heightmap::Heightmap;
use emc_core::schemas::XZ;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashSet};

#[derive(Copy, Clone, Eq, PartialEq)]
struct Node {
    f_score: i32,
    g_score: i32,
    pos: XZ,
}

impl Ord for Node {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f_score
            .cmp(&self.f_score)
            .then_with(|| other.g_score.cmp(&self.g_score))
    }
}

impl PartialOrd for Node {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Checks if `goal` is reachable on foot from `start` over `heightmap` where every 4-neighbor step has `|Δy| <= 1`
/// and avoids outer bedrock borders (`x == 0`, `z == 0`, `x == size_x - 1`, `z == size_z - 1`).
pub fn is_reachable_astar(heightmap: &Heightmap, start: XZ, goal: XZ) -> bool {
    let sx = heightmap.size_x as i32;
    let sz = heightmap.size_z as i32;
    let s = [start[0].clamp(1, sx - 2), start[1].clamp(1, sz - 2)];
    let g = [goal[0].clamp(1, sx - 2), goal[1].clamp(1, sz - 2)];
    if s == g {
        return true;
    }

    let mut open = BinaryHeap::new();
    let mut visited = HashSet::new();

    open.push(Node {
        f_score: manhattan(s, g),
        g_score: 0,
        pos: s,
    });
    visited.insert(s);

    let dirs = [[1, 0], [-1, 0], [0, 1], [0, -1]];
    while let Some(curr) = open.pop() {
        if curr.pos == g {
            return true;
        }
        let cy = heightmap.get(curr.pos[0], curr.pos[1]);
        for d in dirs {
            let nx = curr.pos[0] + d[0];
            let nz = curr.pos[1] + d[1];
            if nx <= 0 || nz <= 0 || nx >= sx - 1 || nz >= sz - 1 {
                continue;
            }
            let next_pos = [nx, nz];
            if visited.contains(&next_pos) {
                continue;
            }
            let ny = heightmap.get(nx, nz);
            if (ny - cy).abs() <= 1 {
                visited.insert(next_pos);
                let next_g = curr.g_score + 1;
                open.push(Node {
                    f_score: next_g + manhattan(next_pos, g),
                    g_score: next_g,
                    pos: next_pos,
                });
            }
        }
    }
    false
}

/// Validates and carves gentle stepped paths from `spawn` to every target coordinate so 100% of targets are reachable.
pub fn ensure_all_targets_reachable(heightmap: &mut Heightmap, spawn: XZ, targets: &[XZ]) -> bool {
    for &target in targets {
        if !is_reachable_astar(heightmap, spawn, target) {
            carve_stepped_path(heightmap, spawn, target);
        }
        if !is_reachable_astar(heightmap, spawn, target) {
            return false;
        }
    }
    true
}

fn carve_stepped_path(heightmap: &mut Heightmap, start: XZ, goal: XZ) {
    let mut x = start[0].clamp(1, heightmap.size_x as i32 - 2);
    let mut z = start[1].clamp(1, heightmap.size_z as i32 - 2);
    let gx = goal[0].clamp(1, heightmap.size_x as i32 - 2);
    let gz = goal[1].clamp(1, heightmap.size_z as i32 - 2);
    let y = heightmap.get(x, z);

    while x != gx {
        x += if gx > x { 1 } else { -1 };
        heightmap.set(x, z, y);
    }
    while z != gz {
        z += if gz > z { 1 } else { -1 };
        heightmap.set(x, z, y);
    }
}

const fn manhattan(a: XZ, b: XZ) -> i32 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs()
}
