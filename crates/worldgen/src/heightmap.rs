//! Deterministic ChaCha20 terrain heightmap (`y in [0, 63]`) with flat spawn plaza and gentle slopes (`ADR-005`).
use emc_core::seed::WorldSeed;
use rand::Rng;

#[derive(Clone, Debug)]
pub struct Heightmap {
    pub size_x: u32,
    pub size_z: u32,
    pub heights: Vec<i32>,
}

impl Heightmap {
    pub fn generate(seed: WorldSeed, size_x: u32, size_z: u32) -> Self {
        let mut rng = seed.curriculum_rng();
        let phase_x: i32 = rng.gen_range(0..1024);
        let phase_z: i32 = rng.gen_range(0..1024);

        let cx = (size_x / 2) as i32;
        let cz = (size_z / 2) as i32;
        let mut heights = vec![33i32; (size_x * size_z) as usize];

        for z in 0..(size_z as i32) {
            for x in 0..(size_x as i32) {
                let idx = (z as u32 * size_x + x as u32) as usize;
                // Keep a 24x24 flat Library plaza around spawn `(cx, cz)` at y = 33
                if (x - cx).abs() <= 12 && (z - cz).abs() <= 12 {
                    heights[idx] = 33;
                    continue;
                }
                // Deterministic integer wave height in [32, 35] so adjacent steps differ by at most 1
                let wx = ((x + phase_x).div_euclid(12)) & 1;
                let wz = ((z + phase_z).div_euclid(12)) & 1;
                heights[idx] = 33 + wx - wz;
            }
        }

        let mut hm = Self {
            size_x,
            size_z,
            heights,
        };
        hm.smooth_slopes();
        hm
    }

    pub fn get(&self, x: i32, z: i32) -> i32 {
        let cx = x.clamp(0, self.size_x as i32 - 1) as u32;
        let cz = z.clamp(0, self.size_z as i32 - 1) as u32;
        self.heights[(cz * self.size_x + cx) as usize]
    }

    pub fn set(&mut self, x: i32, z: i32, y: i32) {
        if x >= 0 && x < self.size_x as i32 && z >= 0 && z < self.size_z as i32 {
            let idx = (z as u32 * self.size_x + x as u32) as usize;
            self.heights[idx] = y.clamp(1, 60);
        }
    }

    /// Grades terrain so every 4-neighbor step has `|Δy| <= 1` (guarantees A* foot reachability).
    pub fn smooth_slopes(&mut self) {
        let sx = self.size_x as i32;
        let sz = self.size_z as i32;
        for _ in 0..4 {
            for z in 0..sz {
                for x in 0..sx {
                    let h = self.get(x, z);
                    if x + 1 < sx {
                        let nh = self.get(x + 1, z);
                        if (nh - h).abs() > 1 {
                            let target = if nh > h { h + 1 } else { h - 1 };
                            self.set(x + 1, z, target);
                        }
                    }
                    if z + 1 < sz {
                        let nh = self.get(x, z + 1);
                        if (nh - h).abs() > 1 {
                            let target = if nh > h { h + 1 } else { h - 1 };
                            self.set(x, z + 1, target);
                        }
                    }
                }
            }
        }
    }

    pub fn is_border_bedrock(&self, x: i32, y: i32, z: i32) -> bool {
        y <= 0 || x <= 0 || z <= 0 || x >= self.size_x as i32 - 1 || z >= self.size_z as i32 - 1
    }
}
