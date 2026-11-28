//! Renderer-agnostic `WorldSimulation` shared identically by 3D `wgpu` and 2D Expedition Map (`ADR-F04`).
//! Handles damped pointer-lock camera, WASD/Jump/Sneak/Sprint, AABB collision, cozy fall respawn (`FR-403`),
//! DDA raycast, 10-stage hold-to-break (`FR-405`), placement validation (`FR-406`), pooled particles,
//! Gribb-Hartmann frustum culling, and rolling 120-frame `FrameBudgetMonitor`.

use crate::tokens::parse_hex_rgba;
use crate::world::{BlockBinding, VoxelId, WorldState};
use emc_core::{ToolTier, WorldManifest};
use glam::{Mat4, Vec2, Vec3, Vec4};
use rand_chacha::ChaCha20Rng;
use rand_core::{RngCore, SeedableRng};
use std::collections::VecDeque;

pub const PLAYER_EYE_HEIGHT: f32 = 1.62;
pub const PLAYER_HALF_WIDTH: f32 = 0.30;
pub const PLAYER_HEIGHT: f32 = 1.80;
pub const MAX_INTERACT_REACH: f32 = 5.0;

#[derive(Clone, Debug, Default)]
pub struct InputState {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
    pub attack_held: bool,
    pub look_delta: Vec2,
    pub key_look_delta: Vec2,
}

impl InputState {
    /// Exact input teardown required on popup open AND close (`PRD §13 Row 16`, `FRONTEND-PLAN §5.2`).
    pub fn clear_all(&mut self) {
        self.forward = false;
        self.backward = false;
        self.left = false;
        self.right = false;
        self.jump = false;
        self.sneak = false;
        self.sprint = false;
        self.attack_held = false;
        self.look_delta = Vec2::ZERO;
        self.key_look_delta = Vec2::ZERO;
    }
}

#[derive(Clone, Debug)]
pub struct PlayerCamera {
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub target_yaw: f32,
    pub target_pitch: f32,
    pub on_ground: bool,
    pub fov_deg: f32,
    pub sensitivity: f32,
}

impl Default for PlayerCamera {
    fn default() -> Self {
        Self {
            position: Vec3::new(50.5, 36.0, 50.5),
            velocity: Vec3::ZERO,
            yaw: 0.0,
            pitch: -0.15,
            target_yaw: 0.0,
            target_pitch: -0.15,
            on_ground: false,
            fov_deg: 72.0,
            sensitivity: 0.0022,
        }
    }
}

impl PlayerCamera {
    pub fn eye_pos(&self) -> Vec3 {
        self.position + Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0)
    }

    pub fn forward_dir(&self) -> Vec3 {
        let cp = self.pitch.cos();
        Vec3::new(self.yaw.sin() * cp, self.pitch.sin(), -self.yaw.cos() * cp).normalize_or_zero()
    }

    pub fn right_dir(&self) -> Vec3 {
        Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin()).normalize_or_zero()
    }

    pub fn view_matrix(&self) -> Mat4 {
        let eye = self.eye_pos();
        Mat4::look_to_rh(eye, self.forward_dir(), Vec3::Y)
    }

    pub fn proj_matrix(&self, aspect: f32, far: f32) -> Mat4 {
        Mat4::perspective_rh(
            self.fov_deg.to_radians(),
            aspect.max(0.1),
            0.1,
            far.max(32.0),
        )
    }

    pub fn apply_mouse_delta(&mut self, dx: f32, dy: f32) {
        self.target_yaw += dx * self.sensitivity;
        self.target_pitch = (self.target_pitch - dy * self.sensitivity).clamp(-1.535, 1.535);
    }

    pub fn set_yaw_pitch(&mut self, yaw: f32, pitch: f32) {
        let clamped_pitch = pitch.clamp(-1.535, 1.535);
        self.yaw = yaw;
        self.pitch = clamped_pitch;
        self.target_yaw = yaw;
        self.target_pitch = clamped_pitch;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetBlock {
    pub pos: [i32; 3],
    pub adjacent_place_pos: [i32; 3],
    pub voxel: VoxelId,
    pub region_id: String,
    pub binding: Option<BlockBinding>,
}

/// Hold-to-break state machine (`FR-405`).
#[derive(Clone, Debug, Default)]
pub struct BreakProgressState {
    pub target: Option<[i32; 3]>,
    pub elapsed_ms: f32,
    pub duration_ms: f32,
    pub stage: u8, // 0 = idle, 1..=10 cracking
}

impl BreakProgressState {
    pub fn cancel(&mut self) {
        self.target = None;
        self.elapsed_ms = 0.0;
        self.duration_ms = 0.0;
        self.stage = 0;
    }
}

/// Pickaxe break speed multiplier (`FR-405`, `§9.2`).
pub const fn pickaxe_speed_multiplier(tier: ToolTier) -> f32 {
    match tier {
        ToolTier::Wooden => 1.0,
        ToolTier::Stone => 1.45,
        ToolTier::Iron => 2.0,
        ToolTier::Diamond => 2.6,
    }
}

pub fn break_duration_ms(voxel: VoxelId, tier: ToolTier) -> f32 {
    (voxel.base_break_ms() / pickaxe_speed_multiplier(tier)).max(120.0)
}

#[derive(Clone, Copy, Debug)]
pub struct Particle {
    pub pos: Vec3,
    pub vel: Vec3,
    pub color: [f32; 4],
    pub size: f32,
    pub life: f32,
    pub max_life: f32,
    pub is_xp_orb: bool,
    pub is_pickup: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Frustum {
    planes: [Vec4; 6],
}

impl Frustum {
    /// Gribb-Hartmann frustum plane extraction from view-projection matrix.
    pub fn from_view_proj(vp: Mat4) -> Self {
        let r0 = vp.row(0);
        let r1 = vp.row(1);
        let r2 = vp.row(2);
        let r3 = vp.row(3);
        let raw = [
            r3 + r0, // Left
            r3 - r0, // Right
            r3 + r1, // Bottom
            r3 - r1, // Top
            r2,      // Near (wgpu 0..1 depth)
            r3 - r2, // Far
        ];
        let mut planes = [Vec4::ZERO; 6];
        for (i, p) in raw.into_iter().enumerate() {
            let len = Vec3::new(p.x, p.y, p.z).length().max(1e-6);
            planes[i] = p / len;
        }
        Self { planes }
    }

    pub fn intersects_aabb(&self, min: [f32; 3], max: [f32; 3]) -> bool {
        for p in &self.planes {
            let px = if p.x >= 0.0 { max[0] } else { min[0] };
            let py = if p.y >= 0.0 { max[1] } else { min[1] };
            let pz = if p.z >= 0.0 { max[2] } else { min[2] };
            if p.x * px + p.y * py + p.z * pz + p.w < 0.0 {
                return false;
            }
        }
        true
    }
}

/// Rolling 120-frame frame-time monitor (`NFR-03`, `FRONTEND-PLAN §2.4`).
#[derive(Clone, Debug, Default)]
pub struct FrameBudgetMonitor {
    samples_ms: VecDeque<f32>,
    slow_streak_secs: f32,
    pub suggest_lite: bool,
}

impl FrameBudgetMonitor {
    pub fn record_frame(&mut self, dt_secs: f32) {
        let ms = (dt_secs * 1000.0).clamp(0.1, 250.0);
        if self.samples_ms.len() >= 120 {
            self.samples_ms.pop_front();
        }
        self.samples_ms.push_back(ms);
        if ms > 33.3 {
            self.slow_streak_secs += dt_secs;
            if self.slow_streak_secs >= 5.0 {
                self.suggest_lite = true;
            }
        } else {
            self.slow_streak_secs = (self.slow_streak_secs - dt_secs * 0.5).max(0.0);
        }
    }

    pub fn avg_fps(&self) -> f32 {
        if self.samples_ms.is_empty() {
            return 60.0;
        }
        let avg_ms: f32 = self.samples_ms.iter().sum::<f32>() / (self.samples_ms.len() as f32);
        (1000.0 / avg_ms.max(0.1)).min(240.0)
    }

    pub fn p95_ms(&self) -> f32 {
        if self.samples_ms.is_empty() {
            return 0.0;
        }
        let mut sorted: Vec<f32> = self.samples_ms.iter().copied().collect();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let idx = ((sorted.len() as f32) * 0.95).floor() as usize;
        sorted[idx.min(sorted.len() - 1)]
    }
}

/// Events produced by `WorldSimulation::step()` for the Leptos gameplay loop to act on.
#[derive(Clone, Debug)]
pub enum SimEvent {
    BlockBroken(TargetBlock),
    CrackStageAdvanced { pos: [i32; 3], stage: u8 },
    CozyRespawned { at: [f32; 3] },
    RegionEntered(String),
}

/// Complete renderer-agnostic simulation state.
pub struct WorldSimulation {
    pub world: WorldState,
    pub player: PlayerCamera,
    pub input: InputState,
    pub paused: bool,
    pub reduced_motion: bool,
    pub tool_tier: ToolTier,
    pub target: Option<TargetBlock>,
    pub break_state: BreakProgressState,
    pub waypoint: Option<[f32; 3]>,
    pub beacon_respawns: Vec<[f32; 3]>,
    pub spawn_point: [f32; 3],
    pub current_region_id: String,
    pub particles: Vec<Particle>,
    pub elapsed_secs: f32,
    pub budget: FrameBudgetMonitor,
    rng: ChaCha20Rng,
}

impl WorldSimulation {
    pub fn from_manifest(manifest: &WorldManifest) -> Self {
        let world = WorldState::from_manifest(manifest);
        let spawn = [
            manifest.spawn.x as f32 + 0.5,
            manifest.spawn.y as f32 + 0.1,
            manifest.spawn.z as f32 + 0.5,
        ];
        let mut beacons = Vec::new();
        for reg in &manifest.regions {
            beacons.push([
                reg.beacon_plaza[0] as f32 + 0.5,
                manifest.spawn.y as f32 + 1.0,
                reg.beacon_plaza[1] as f32 + 0.5,
            ]);
        }
        let player = PlayerCamera {
            position: Vec3::from_array(spawn),
            ..Default::default()
        };
        let seed_u32 = u32::from_str_radix(&manifest.seed, 16).unwrap_or(0x9F27_C0DE);
        Self {
            world,
            player,
            input: InputState::default(),
            paused: false,
            reduced_motion: false,
            tool_tier: ToolTier::Wooden,
            target: None,
            break_state: BreakProgressState::default(),
            waypoint: None,
            beacon_respawns: beacons,
            spawn_point: spawn,
            current_region_id: manifest
                .regions
                .first()
                .map(|r| r.id.clone())
                .unwrap_or_else(|| "r1".to_string()),
            particles: Vec::with_capacity(256),
            elapsed_secs: 0.0,
            budget: FrameBudgetMonitor::default(),
            rng: ChaCha20Rng::seed_from_u64(u64::from(seed_u32)),
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if paused {
            self.player.velocity = Vec3::ZERO;
            self.break_state.cancel();
            self.input.clear_all();
        }
    }

    /// Advances physics, damped look, raycast, hold-to-break, cozy fall respawn, and pooled particles.
    pub fn step(&mut self, dt_secs: f32) -> Vec<SimEvent> {
        let dt = dt_secs.clamp(0.001, 0.05);
        self.budget.record_frame(dt);
        self.elapsed_secs += dt;
        let mut events = Vec::new();

        if self.paused {
            return events;
        }

        // 1. Damped pointer-lock look + keyboard fallback arrow look
        if self.input.look_delta.length_squared() > 0.0 {
            self.player
                .apply_mouse_delta(self.input.look_delta.x, self.input.look_delta.y);
            self.input.look_delta = Vec2::ZERO;
        }
        if self.input.key_look_delta.length_squared() > 0.0 {
            self.player.target_yaw += self.input.key_look_delta.x * 1.9 * dt;
            self.player.target_pitch = (self.player.target_pitch
                + self.input.key_look_delta.y * 1.4 * dt)
                .clamp(-1.535, 1.535);
        }
        let damp = if self.reduced_motion {
            1.0
        } else {
            1.0 - (-24.0 * dt).exp()
        };
        self.player.yaw += (self.player.target_yaw - self.player.yaw) * damp;
        self.player.pitch += (self.player.target_pitch - self.player.pitch) * damp;

        // 2. Horizontal movement (WASD + Sprint + Sneak)
        let fwd = Vec3::new(self.player.yaw.sin(), 0.0, -self.player.yaw.cos()).normalize_or_zero();
        let right = self.player.right_dir();
        let mut wish = Vec3::ZERO;
        if self.input.forward {
            wish += fwd;
        }
        if self.input.backward {
            wish -= fwd;
        }
        if self.input.right {
            wish += right;
        }
        if self.input.left {
            wish -= right;
        }
        if wish.length_squared() > 0.0 {
            wish = wish.normalize();
        }
        let speed = if self.input.sneak {
            2.4
        } else if self.input.sprint {
            7.2
        } else {
            4.8
        };
        self.player.velocity.x = wish.x * speed;
        self.player.velocity.z = wish.z * speed;

        // 3. Gravity & Jump
        if self.input.jump && self.player.on_ground {
            self.player.velocity.y = 8.4;
            self.player.on_ground = false;
        }
        self.player.velocity.y = (self.player.velocity.y - 24.0 * dt).max(-36.0);

        // 4. Separate-axis AABB voxel collision
        self.move_with_collision(dt);

        // 5. Cozy Mode fall respawn at nearest Beacon (`FR-403`, also catches Floating Island falls!)
        if self.player.position.y < 1.5 {
            let safe = self.nearest_beacon_respawn();
            self.player.position = Vec3::from_array(safe);
            self.player.velocity = Vec3::ZERO;
            events.push(SimEvent::CozyRespawned { at: safe });
        }

        // 6. Track current region crossing
        let px = self.player.position.x.floor() as i32;
        let pz = self.player.position.z.floor() as i32;
        let reg_now = self.world.region_id_at(px, pz);
        if reg_now != self.current_region_id {
            self.current_region_id = reg_now.clone();
            events.push(SimEvent::RegionEntered(reg_now));
        }

        // 7. Raycast targeted voxel (3D view ray)
        self.target = raycast_voxel(
            &self.world,
            self.player.eye_pos(),
            self.player.forward_dir(),
            MAX_INTERACT_REACH,
        );

        // 8. Hold-to-break state machine (`FR-405`)
        if self.input.attack_held {
            if let Some(tgt) = self.target.clone() {
                if tgt.voxel.is_unbreakable()
                    || tgt.voxel == VoxelId::QuizChest
                    || (tgt.voxel == VoxelId::InsightCrystal
                        && !emc_core::tiers::can_break_insight_crystal(self.tool_tier))
                {
                    self.break_state.cancel();
                } else {
                    let dur = break_duration_ms(tgt.voxel, self.tool_tier);
                    if self.break_state.target != Some(tgt.pos) {
                        self.break_state.target = Some(tgt.pos);
                        self.break_state.elapsed_ms = 0.0;
                        self.break_state.duration_ms = dur;
                        self.break_state.stage = 1;
                    } else {
                        self.break_state.duration_ms = dur;
                        self.break_state.elapsed_ms += dt * 1000.0;
                        let frac = (self.break_state.elapsed_ms / dur).clamp(0.0, 1.0);
                        let new_stage = ((frac * 10.0).ceil() as u8).clamp(1, 10);
                        if new_stage > self.break_state.stage {
                            self.break_state.stage = new_stage;
                            events.push(SimEvent::CrackStageAdvanced {
                                pos: tgt.pos,
                                stage: new_stage,
                            });
                            if !self.reduced_motion {
                                self.spawn_break_particles(tgt.pos, tgt.voxel, 3);
                            }
                        }
                        if self.break_state.elapsed_ms >= dur {
                            self.break_state.cancel();
                            self.world
                                .set_voxel(tgt.pos[0], tgt.pos[1], tgt.pos[2], VoxelId::Air);
                            if !self.reduced_motion {
                                self.spawn_break_particles(tgt.pos, tgt.voxel, 14);
                                self.spawn_item_pickup(tgt.pos, tgt.voxel);
                            }
                            events.push(SimEvent::BlockBroken(tgt));
                        }
                    }
                }
            } else {
                self.break_state.cancel();
            }
        } else {
            self.break_state.cancel();
        }

        // 9. Step pooled particles & pickups
        self.step_particles(dt);

        events
    }

    /// Completes a 2D Expedition Map break interaction on an explicitly targeted voxel (`ADR-F04`),
    /// sharing the exact same `BreakProgressState`, tier-scaled duration, and particle pool.
    pub fn step_2d_break(
        &mut self,
        target: Option<TargetBlock>,
        held: bool,
        dt_secs: f32,
    ) -> Vec<SimEvent> {
        self.target = target;
        self.input.attack_held = held;
        let mut events = Vec::new();
        if self.paused {
            return events;
        }
        let dt = dt_secs.clamp(0.001, 0.05);
        if held {
            if let Some(tgt) = self.target.clone() {
                if tgt.voxel.is_unbreakable()
                    || tgt.voxel == VoxelId::QuizChest
                    || (tgt.voxel == VoxelId::InsightCrystal
                        && !emc_core::tiers::can_break_insight_crystal(self.tool_tier))
                {
                    self.break_state.cancel();
                } else {
                    let dur = break_duration_ms(tgt.voxel, self.tool_tier);
                    if self.break_state.target != Some(tgt.pos) {
                        self.break_state.target = Some(tgt.pos);
                        self.break_state.elapsed_ms = 0.0;
                        self.break_state.duration_ms = dur;
                        self.break_state.stage = 1;
                    } else {
                        self.break_state.elapsed_ms += dt * 1000.0;
                        let frac = (self.break_state.elapsed_ms / dur).clamp(0.0, 1.0);
                        let new_stage = ((frac * 10.0).ceil() as u8).clamp(1, 10);
                        if new_stage > self.break_state.stage {
                            self.break_state.stage = new_stage;
                            events.push(SimEvent::CrackStageAdvanced {
                                pos: tgt.pos,
                                stage: new_stage,
                            });
                        }
                        if self.break_state.elapsed_ms >= dur {
                            self.break_state.cancel();
                            self.world
                                .set_voxel(tgt.pos[0], tgt.pos[1], tgt.pos[2], VoxelId::Air);
                            if !self.reduced_motion {
                                self.spawn_break_particles(tgt.pos, tgt.voxel, 12);
                            }
                            events.push(SimEvent::BlockBroken(tgt));
                        }
                    }
                }
            } else {
                self.break_state.cancel();
            }
        } else {
            self.break_state.cancel();
        }
        self.step_particles(dt);
        events
    }

    /// Returns true if the unit voxel cube `[pos, pos + 1]` intersects the player's body AABB.
    /// Prevents placing a solid block inside/between the player (classic Minecraft rule).
    pub fn voxel_overlaps_player(&self, pos: [i32; 3]) -> bool {
        let p = self.player.position;
        let eps = 0.02f32;
        let p_min_x = p.x - PLAYER_HALF_WIDTH - eps;
        let p_max_x = p.x + PLAYER_HALF_WIDTH + eps;
        let p_min_y = p.y;
        let p_max_y = p.y + PLAYER_HEIGHT;
        let p_min_z = p.z - PLAYER_HALF_WIDTH - eps;
        let p_max_z = p.z + PLAYER_HALF_WIDTH + eps;

        let b_min_x = pos[0] as f32;
        let b_max_x = b_min_x + 1.0;
        let b_min_y = pos[1] as f32;
        let b_max_y = b_min_y + 1.0;
        let b_min_z = pos[2] as f32;
        let b_max_z = b_min_z + 1.0;

        p_min_x < b_max_x
            && p_max_x > b_min_x
            && p_min_y < b_max_y
            && p_max_y > b_min_y
            && p_min_z < b_max_z
            && p_max_z > b_min_z
    }

    /// Validates and places a block at `pos` per `FR-406` (`emc_core::theme::is_block_placeable`).
    pub fn try_place_block(
        &mut self,
        pos: [i32; 3],
        wire_name: &str,
    ) -> Result<VoxelId, emc_core::ErrorCode> {
        if !emc_core::theme::is_block_placeable(wire_name) {
            return Err(emc_core::ErrorCode::Forbidden);
        }
        if pos[0] <= 0
            || pos[0] >= self.world.size_x - 1
            || pos[2] <= 0
            || pos[2] >= self.world.size_z - 1
            || pos[1] <= 0
            || pos[1] >= self.world.size_y - 1
        {
            return Err(emc_core::ErrorCode::Forbidden);
        }
        if self.world.get_voxel(pos[0], pos[1], pos[2]) != VoxelId::Air {
            return Err(emc_core::ErrorCode::ValidationFailed);
        }
        let vox = VoxelId::from_wire_name(wire_name);
        if vox.is_solid() && self.voxel_overlaps_player(pos) {
            return Err(emc_core::ErrorCode::ValidationFailed);
        }
        if self.world.set_voxel(pos[0], pos[1], pos[2], vox) {
            Ok(vox)
        } else {
            Err(emc_core::ErrorCode::NotFound)
        }
    }

    pub fn nearest_beacon_respawn(&self) -> [f32; 3] {
        let cur = self.player.position;
        self.beacon_respawns
            .iter()
            .copied()
            .min_by(|a, b| {
                let da = (a[0] - cur.x).powi(2) + (a[2] - cur.z).powi(2);
                let db = (b[0] - cur.x).powi(2) + (b[2] - cur.z).powi(2);
                da.total_cmp(&db)
            })
            .unwrap_or(self.spawn_point)
    }

    pub fn spawn_break_particles(&mut self, pos: [i32; 3], voxel: VoxelId, count: usize) {
        let hex = match voxel {
            VoxelId::KnowledgeOre => "#6FCF4A",
            VoxelId::InsightCrystal => "#4AEDD9",
            VoxelId::GrassBlock => "#6FCF4A",
            VoxelId::DirtBlock | VoxelId::OakPlanks | VoxelId::QuizChest => "#9B6A3C",
            VoxelId::RuneDoor => "#9B6BFF",
            VoxelId::StoryCampfire => "#E07A3C",
            _ => "#8A8A8A",
        };
        let rgba = parse_hex_rgba(hex);
        let color = [
            f32::from(rgba[0]) / 255.0,
            f32::from(rgba[1]) / 255.0,
            f32::from(rgba[2]) / 255.0,
            1.0,
        ];
        for _ in 0..count {
            if self.particles.len() >= 320 {
                break;
            }
            let rx = ((self.rng.next_u32() as f32) / (u32::MAX as f32)) - 0.5;
            let ry = (self.rng.next_u32() as f32) / (u32::MAX as f32);
            let rz = ((self.rng.next_u32() as f32) / (u32::MAX as f32)) - 0.5;
            self.particles.push(Particle {
                pos: Vec3::new(
                    pos[0] as f32 + 0.5,
                    pos[1] as f32 + 0.5,
                    pos[2] as f32 + 0.5,
                ),
                vel: Vec3::new(rx * 4.5, 2.2 + ry * 3.0, rz * 4.5),
                color,
                size: 0.14,
                life: 0.55,
                max_life: 0.55,
                is_xp_orb: false,
                is_pickup: false,
            });
        }
    }

    pub fn spawn_item_pickup(&mut self, pos: [i32; 3], voxel: VoxelId) {
        if self.particles.len() >= 320 {
            return;
        }
        let col = if voxel == VoxelId::InsightCrystal {
            [0.29, 0.93, 0.85, 1.0]
        } else {
            [0.50, 0.94, 0.25, 1.0]
        };
        self.particles.push(Particle {
            pos: Vec3::new(
                pos[0] as f32 + 0.5,
                pos[1] as f32 + 0.6,
                pos[2] as f32 + 0.5,
            ),
            vel: Vec3::new(0.0, 2.5, 0.0),
            color: col,
            size: 0.28,
            life: 0.30, // 300 ms parabolic arc to hotbar (`FRONTEND-PLAN §6.2`)
            max_life: 0.30,
            is_xp_orb: false,
            is_pickup: true,
        });
    }

    pub fn spawn_fireworks(&mut self, center: Vec3) {
        let cols = [
            [0.99, 0.86, 0.37, 1.0],
            [0.44, 0.81, 0.29, 1.0],
            [0.29, 0.93, 0.85, 1.0],
            [0.61, 0.42, 1.0, 1.0],
        ];
        for i in 0..48 {
            if self.particles.len() >= 320 {
                break;
            }
            let angle = (i as f32) * std::f32::consts::TAU / 48.0;
            let elev = ((self.rng.next_u32() as f32) / (u32::MAX as f32) - 0.2) * 5.0;
            let sp = 3.0 + ((self.rng.next_u32() as f32) / (u32::MAX as f32)) * 4.5;
            self.particles.push(Particle {
                pos: center + Vec3::new(0.0, 3.0, 0.0),
                vel: Vec3::new(angle.cos() * sp, elev + 3.0, angle.sin() * sp),
                color: cols[i % cols.len()],
                size: 0.22,
                life: 1.4,
                max_life: 1.4,
                is_xp_orb: true,
                is_pickup: false,
            });
        }
    }

    fn step_particles(&mut self, dt: f32) {
        let player_hand = self.player.position + Vec3::new(0.0, 1.0, 0.0);
        self.particles.retain_mut(|p| {
            p.life -= dt;
            if p.life <= 0.0 {
                return false;
            }
            if p.is_pickup {
                // Arc smoothly into the player's hotbar
                let to_player = player_hand - p.pos;
                p.pos += to_player * (dt * 10.0).min(1.0);
            } else {
                p.vel.y -= 14.0 * dt;
                p.pos += p.vel * dt;
            }
            true
        });
    }

    fn move_with_collision(&mut self, dt: f32) {
        let mut pos = self.player.position;
        let vel = self.player.velocity;

        // X axis
        let next_x = (pos.x + vel.x * dt).clamp(1.5, (self.world.size_x as f32) - 1.5);
        if !self.aabb_collides(Vec3::new(next_x, pos.y, pos.z))
            && (!self.input.sneak
                || !self.player.on_ground
                || self.has_support_below(next_x, pos.y, pos.z))
        {
            pos.x = next_x;
        }

        // Z axis
        let next_z = (pos.z + vel.z * dt).clamp(1.5, (self.world.size_z as f32) - 1.5);
        if !self.aabb_collides(Vec3::new(pos.x, pos.y, next_z))
            && (!self.input.sneak
                || !self.player.on_ground
                || self.has_support_below(pos.x, pos.y, next_z))
        {
            pos.z = next_z;
        }

        // Y axis
        let next_y = pos.y + vel.y * dt;
        if !self.aabb_collides(Vec3::new(pos.x, next_y, pos.z)) {
            pos.y = next_y;
            self.player.on_ground = false;
        } else {
            if vel.y < 0.0 {
                pos.y = pos.y.floor();
                self.player.on_ground = true;
            }
            self.player.velocity.y = 0.0;
        }

        self.player.position = pos;
    }

    fn has_support_below(&self, x: f32, y: f32, z: f32) -> bool {
        let bx = x.floor() as i32;
        let by = (y - 0.1).floor() as i32;
        let bz = z.floor() as i32;
        self.world.get_voxel(bx, by, bz).is_solid()
    }

    fn aabb_collides(&self, pos: Vec3) -> bool {
        let min_x = (pos.x - PLAYER_HALF_WIDTH).floor() as i32;
        let max_x = (pos.x + PLAYER_HALF_WIDTH).floor() as i32;
        let min_y = pos.y.floor() as i32;
        let max_y = (pos.y + PLAYER_HEIGHT - 0.05).floor() as i32;
        let min_z = (pos.z - PLAYER_HALF_WIDTH).floor() as i32;
        let max_z = (pos.z + PLAYER_HALF_WIDTH).floor() as i32;

        for bx in min_x..=max_x {
            for by in min_y..=max_y {
                for bz in min_z..=max_z {
                    if self.world.get_voxel(bx, by, bz).is_solid() {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// 3D DDA voxel raycast returning the first non-air block hit within `max_dist`.
pub fn raycast_voxel(
    world: &WorldState,
    origin: Vec3,
    dir: Vec3,
    max_dist: f32,
) -> Option<TargetBlock> {
    if dir.length_squared() < 1e-6 {
        return None;
    }
    let dir = dir.normalize();
    let mut x = origin.x.floor() as i32;
    let mut y = origin.y.floor() as i32;
    let mut z = origin.z.floor() as i32;

    let step_x = if dir.x > 0.0 { 1 } else { -1 };
    let step_y = if dir.y > 0.0 { 1 } else { -1 };
    let step_z = if dir.z > 0.0 { 1 } else { -1 };

    let delta_x = if dir.x.abs() > 1e-6 {
        (1.0 / dir.x).abs()
    } else {
        f32::INFINITY
    };
    let delta_y = if dir.y.abs() > 1e-6 {
        (1.0 / dir.y).abs()
    } else {
        f32::INFINITY
    };
    let delta_z = if dir.z.abs() > 1e-6 {
        (1.0 / dir.z).abs()
    } else {
        f32::INFINITY
    };

    let mut t_max_x = if dir.x > 0.0 {
        ((x as f32 + 1.0) - origin.x) * delta_x
    } else {
        (origin.x - x as f32) * delta_x
    };
    let mut t_max_y = if dir.y > 0.0 {
        ((y as f32 + 1.0) - origin.y) * delta_y
    } else {
        (origin.y - y as f32) * delta_y
    };
    let mut t_max_z = if dir.z > 0.0 {
        ((z as f32 + 1.0) - origin.z) * delta_z
    } else {
        (origin.z - z as f32) * delta_z
    };

    let mut last_pos = [x, y, z];
    let mut dist = 0.0f32;

    while dist <= max_dist {
        let vox = world.get_voxel(x, y, z);
        if vox != VoxelId::Air && [x, y, z] != last_pos {
            let pos = [x, y, z];
            return Some(TargetBlock {
                pos,
                adjacent_place_pos: last_pos,
                voxel: vox,
                region_id: world.region_id_at(x, z),
                binding: world.bindings.get(&pos).cloned(),
            });
        }
        last_pos = [x, y, z];
        if t_max_x < t_max_y {
            if t_max_x < t_max_z {
                dist = t_max_x;
                t_max_x += delta_x;
                x += step_x;
            } else {
                dist = t_max_z;
                t_max_z += delta_z;
                z += step_z;
            }
        } else if t_max_y < t_max_z {
            dist = t_max_y;
            t_max_y += delta_y;
            y += step_y;
        } else {
            dist = t_max_z;
            t_max_z += delta_z;
            z += step_z;
        }
    }

    None
}
