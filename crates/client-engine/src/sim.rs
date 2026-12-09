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
pub const PLAYER_CROUCH_EYE_HEIGHT: f32 = 1.27;
pub const PLAYER_HALF_WIDTH: f32 = 0.30;
pub const PLAYER_HEIGHT: f32 = 1.80;
pub const PLAYER_CROUCH_HEIGHT: f32 = 1.50;
pub const MAX_INTERACT_REACH: f32 = 5.0;
pub const MAX_DROPPED_ITEMS: usize = 128;
pub const DROP_PICKUP_DELAY_SECS: f32 = 0.40;
pub const DROP_MAGNET_RADIUS: f32 = 2.25;
pub const DROP_COLLECT_RADIUS: f32 = 0.90;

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
    pub crouching: bool,
    pub current_height: f32,
    pub current_eye_height: f32,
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
            crouching: false,
            current_height: PLAYER_HEIGHT,
            current_eye_height: PLAYER_EYE_HEIGHT,
            fov_deg: 72.0,
            sensitivity: 0.0022,
        }
    }
}

impl PlayerCamera {
    pub fn eye_pos(&self) -> Vec3 {
        self.position + Vec3::new(0.0, self.current_eye_height, 0.0)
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

pub const fn tool_tier_rank(tier: ToolTier) -> u8 {
    match tier {
        ToolTier::Wooden => 1,
        ToolTier::Stone => 2,
        ToolTier::Iron => 3,
        ToolTier::Diamond => 4,
    }
}

/// Returns `true` if the player's currently held pickaxe (or bare hand when `None`)
/// meets the minimum mining requirement for `voxel`.
pub const fn can_mine_with_held_pickaxe(voxel: VoxelId, held_pickaxe: Option<ToolTier>) -> bool {
    match voxel.required_pickaxe_tier() {
        None => true,
        Some(required) => match held_pickaxe {
            Some(held) => tool_tier_rank(held) >= tool_tier_rank(required),
            None => false,
        },
    }
}

pub fn break_duration_ms(voxel: VoxelId, tier: ToolTier) -> f32 {
    (voxel.base_break_ms() / pickaxe_speed_multiplier(tier)).max(120.0)
}

pub fn break_duration_ms_with_held(voxel: VoxelId, held_pickaxe: Option<ToolTier>) -> f32 {
    let mult = match held_pickaxe {
        Some(tier) => pickaxe_speed_multiplier(tier),
        None => 1.0,
    };
    (voxel.base_break_ms() / mult).max(120.0)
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

/// Physical dropped block/item resting in the world until the player walks near to pick it up.
#[derive(Clone, Debug, PartialEq)]
pub struct DroppedItem {
    pub id: u64,
    pub item_id: String,
    pub voxel: VoxelId,
    pub count: u32,
    pub pos: Vec3,
    pub vel: Vec3,
    pub age_secs: f32,
    pub pickup_delay_secs: f32,
}

/// Events produced by `WorldSimulation::step()` for the Leptos gameplay loop to act on.
#[derive(Clone, Debug)]
pub enum SimEvent {
    BlockBroken(TargetBlock),
    ItemPickedUp {
        item_id: String,
        voxel: VoxelId,
        count: u32,
    },
    CrackStageAdvanced {
        pos: [i32; 3],
        stage: u8,
    },
    CozyRespawned {
        at: [f32; 3],
    },
    RegionEntered(String),
    ToolRequired {
        voxel: VoxelId,
        required: ToolTier,
    },
}

/// Complete renderer-agnostic simulation state.
pub struct WorldSimulation {
    pub world: WorldState,
    pub player: PlayerCamera,
    pub input: InputState,
    pub paused: bool,
    pub reduced_motion: bool,
    pub tool_tier: ToolTier,
    /// Pickaxe currently held in the player's active hotbar slot (`None` = bare hands / holding a block).
    pub held_pickaxe: Option<ToolTier>,
    last_tool_warning_pos: Option<[i32; 3]>,
    pub target: Option<TargetBlock>,
    pub break_state: BreakProgressState,
    pub waypoint: Option<[f32; 3]>,
    pub beacon_respawns: Vec<[f32; 3]>,
    pub spawn_point: [f32; 3],
    pub current_region_id: String,
    pub particles: Vec<Particle>,
    pub dropped_items: Vec<DroppedItem>,
    next_drop_id: u64,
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
            held_pickaxe: Some(ToolTier::Wooden),
            last_tool_warning_pos: None,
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
            dropped_items: Vec::with_capacity(32),
            next_drop_id: 1,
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

        // 1b. Crouch height & camera eye-height transition (with ceiling headroom check)
        let wants_crouch = self.input.sneak;
        let can_stand = !self.aabb_collides_with_height(self.player.position, PLAYER_HEIGHT);
        self.player.crouching = wants_crouch || (self.player.crouching && !can_stand);
        self.player.current_height = if self.player.crouching {
            PLAYER_CROUCH_HEIGHT
        } else {
            PLAYER_HEIGHT
        };
        let target_eye_h = if self.player.crouching {
            PLAYER_CROUCH_EYE_HEIGHT
        } else {
            PLAYER_EYE_HEIGHT
        };
        let eye_damp = if self.reduced_motion {
            1.0
        } else {
            1.0 - (-18.0 * dt).exp()
        };
        self.player.current_eye_height +=
            (target_eye_h - self.player.current_eye_height) * eye_damp;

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
        let speed = if self.player.crouching {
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
            self.ensure_safe_player_position();
            events.push(SimEvent::CozyRespawned {
                at: self.player.position.to_array(),
            });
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
                if tgt.voxel.is_unbreakable() || tgt.voxel == VoxelId::QuizChest {
                    self.break_state.cancel();
                } else if !can_mine_with_held_pickaxe(tgt.voxel, self.held_pickaxe) {
                    self.break_state.cancel();
                    if self.last_tool_warning_pos != Some(tgt.pos) {
                        self.last_tool_warning_pos = Some(tgt.pos);
                        if let Some(required) = tgt.voxel.required_pickaxe_tier() {
                            events.push(SimEvent::ToolRequired {
                                voxel: tgt.voxel,
                                required,
                            });
                        }
                    }
                } else {
                    self.last_tool_warning_pos = None;
                    let dur = break_duration_ms_with_held(tgt.voxel, self.held_pickaxe);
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
                            }
                            self.spawn_dropped_item(tgt.pos, tgt.voxel);
                            events.push(SimEvent::BlockBroken(tgt));
                        }
                    }
                }
            } else {
                self.break_state.cancel();
            }
        } else {
            self.break_state.cancel();
            self.last_tool_warning_pos = None;
        }

        // 9. Step pooled particles & physical world item drops
        self.step_particles(dt);
        self.step_dropped_items(dt, &mut events);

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
                if tgt.voxel.is_unbreakable() || tgt.voxel == VoxelId::QuizChest {
                    self.break_state.cancel();
                } else if !can_mine_with_held_pickaxe(tgt.voxel, self.held_pickaxe) {
                    self.break_state.cancel();
                    if self.last_tool_warning_pos != Some(tgt.pos) {
                        self.last_tool_warning_pos = Some(tgt.pos);
                        if let Some(required) = tgt.voxel.required_pickaxe_tier() {
                            events.push(SimEvent::ToolRequired {
                                voxel: tgt.voxel,
                                required,
                            });
                        }
                    }
                } else {
                    self.last_tool_warning_pos = None;
                    let dur = break_duration_ms_with_held(tgt.voxel, self.held_pickaxe);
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
                            self.spawn_dropped_item(tgt.pos, tgt.voxel);
                            events.push(SimEvent::BlockBroken(tgt));
                        }
                    }
                }
            } else {
                self.break_state.cancel();
            }
        } else {
            self.break_state.cancel();
            self.last_tool_warning_pos = None;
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
        let p_max_y = p.y + self.player.current_height;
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
            VoxelId::DirtBlock
            | VoxelId::OakPlanks
            | VoxelId::CraftingTable
            | VoxelId::QuizChest => "#9B6A3C",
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

    /// Spawns a physical dropped block item in the world at the broken voxel coordinate.
    /// The item bounces onto the ground and waits briefly before it can be picked up by the player.
    pub fn spawn_dropped_item(&mut self, pos: [i32; 3], voxel: VoxelId) -> Option<u64> {
        let item_id = voxel.drop_item_id()?;
        let world_pos = Vec3::new(
            pos[0] as f32 + 0.5,
            pos[1] as f32 + 0.35,
            pos[2] as f32 + 0.5,
        );
        let rx = ((self.rng.next_u32() as f32) / (u32::MAX as f32)) - 0.5;
        let rz = ((self.rng.next_u32() as f32) / (u32::MAX as f32)) - 0.5;
        let vel = Vec3::new(rx * 2.2, 3.2, rz * 2.2);
        Some(self.spawn_dropped_item_at(
            item_id.to_string(),
            voxel,
            1,
            world_pos,
            vel,
            DROP_PICKUP_DELAY_SECS,
        ))
    }

    /// Spawns a physical dropped item at an explicit world position and velocity (used for mining drops,
    /// player-dropped items from the inventory, or overflow re-drops when inventory is full).
    pub fn spawn_dropped_item_at(
        &mut self,
        item_id: String,
        voxel: VoxelId,
        count: u32,
        pos: Vec3,
        vel: Vec3,
        pickup_delay_secs: f32,
    ) -> u64 {
        let count = count.max(1);
        if self.dropped_items.len() >= MAX_DROPPED_ITEMS {
            // Merge into oldest matching item or evict oldest so pool memory stays strictly bounded
            if let Some(existing) = self
                .dropped_items
                .iter_mut()
                .find(|d| d.item_id == item_id && d.count < 64)
            {
                existing.count = (existing.count + count).min(64);
                return existing.id;
            }
            self.dropped_items.remove(0);
        }
        let id = self.next_drop_id;
        self.next_drop_id = self.next_drop_id.wrapping_add(1).max(1);
        self.dropped_items.push(DroppedItem {
            id,
            item_id,
            voxel,
            count,
            pos,
            vel,
            age_secs: 0.0,
            pickup_delay_secs: pickup_delay_secs.max(0.0),
        });
        id
    }

    fn step_dropped_items(&mut self, dt: f32, events: &mut Vec<SimEvent>) {
        if self.dropped_items.is_empty() {
            return;
        }
        let player_center =
            self.player.position + Vec3::new(0.0, self.player.current_height * 0.5, 0.0);
        let max_x = (self.world.size_x as f32) - 1.2;
        let max_z = (self.world.size_z as f32) - 1.2;

        // 1. Physics, ground collision, magnetism & pickup check
        let mut remaining = Vec::with_capacity(self.dropped_items.len());
        let items = std::mem::take(&mut self.dropped_items);
        for mut item in items {
            item.age_secs += dt;

            // Gravity & horizontal drag
            item.vel.y = (item.vel.y - 18.0 * dt).max(-20.0);

            let next_x = (item.pos.x + item.vel.x * dt).clamp(1.2, max_x);
            let cur_by = item.pos.y.floor() as i32;
            let cur_bz = item.pos.z.floor() as i32;
            if !self
                .world
                .get_voxel(next_x.floor() as i32, cur_by, cur_bz)
                .is_solid()
            {
                item.pos.x = next_x;
            } else {
                item.vel.x *= -0.25;
            }

            let next_z = (item.pos.z + item.vel.z * dt).clamp(1.2, max_z);
            let cur_bx = item.pos.x.floor() as i32;
            if !self
                .world
                .get_voxel(cur_bx, cur_by, next_z.floor() as i32)
                .is_solid()
            {
                item.pos.z = next_z;
            } else {
                item.vel.z *= -0.25;
            }

            let next_y = item.pos.y + item.vel.y * dt;
            let foot_by = (next_y - 0.02).floor() as i32;
            let bx = item.pos.x.floor() as i32;
            let bz = item.pos.z.floor() as i32;
            if item.vel.y <= 0.0 && self.world.get_voxel(bx, foot_by, bz).is_solid() {
                item.pos.y = (foot_by + 1) as f32;
                item.vel.y = 0.0;
                // Ground friction slows horizontal slide quickly
                let drag = (-10.0 * dt).exp();
                item.vel.x *= drag;
                item.vel.z *= drag;
            } else {
                item.pos.y = next_y;
            }

            // Despawn if fallen into void below world
            if item.pos.y < 0.5 {
                continue;
            }

            // Magnetize & collect once pickup delay has elapsed
            if item.age_secs >= item.pickup_delay_secs {
                let to_player = player_center - item.pos;
                let dist = to_player.length();
                if dist <= DROP_COLLECT_RADIUS {
                    events.push(SimEvent::ItemPickedUp {
                        item_id: item.item_id,
                        voxel: item.voxel,
                        count: item.count,
                    });
                    continue;
                }
                if dist <= DROP_MAGNET_RADIUS && dist > 1e-4 {
                    let pull_dir = to_player / dist;
                    let pull_speed = 6.5 + (DROP_MAGNET_RADIUS - dist) * 3.0;
                    item.pos += pull_dir * (pull_speed * dt).min(dist);
                    item.vel = Vec3::ZERO;
                }
            }

            remaining.push(item);
        }

        // 2. Merge nearby resting drops of the same item type (up to stack size 64)
        let mut merged: Vec<DroppedItem> = Vec::with_capacity(remaining.len());
        for item in remaining {
            if let Some(target) = merged.iter_mut().find(|m| {
                m.item_id == item.item_id
                    && m.count + item.count <= 64
                    && m.pos.distance_squared(item.pos) <= 0.72
            }) {
                target.count += item.count;
            } else {
                merged.push(item);
            }
        }
        self.dropped_items = merged;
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

    /// Ensures the player is standing in open air (never embedded inside solid blocks or trapped
    /// below terrain). Scans upward from the player's current column first (preserving cave interiors
    /// below roofs), then searches nearby columns and the world spawn if needed.
    pub fn ensure_safe_player_position(&mut self) -> bool {
        if self.world.chunks.is_empty() {
            return false;
        }
        let cur = if self.player.position.is_finite() {
            self.player.position
        } else {
            Vec3::from_array(self.spawn_point)
        };
        if self.player.position.is_finite()
            && cur.y >= 1.5
            && !self.aabb_collides_with_height(cur, PLAYER_HEIGHT)
        {
            return false;
        }

        let max_y = (self.world.size_y - 3).max(2);
        let find_open_y = |x: f32, z: f32, start_y: i32| -> Option<f32> {
            // 1. Scan upward from `start_y` looking for solid floor at `y - 1` and clear standing AABB
            for y in start_y.clamp(2, max_y)..=max_y {
                let candidate = Vec3::new(x, y as f32, z);
                if self.has_support_below(x, y as f32, z)
                    && !self.aabb_collides_with_height(candidate, PLAYER_HEIGHT)
                {
                    return Some(y as f32);
                }
            }
            // 2. Fallback: scan from y = 2 upward in case start_y was above the only floor (e.g. cave roof)
            for y in 2..start_y.clamp(2, max_y) {
                let candidate = Vec3::new(x, y as f32, z);
                if self.has_support_below(x, y as f32, z)
                    && !self.aabb_collides_with_height(candidate, PLAYER_HEIGHT)
                {
                    return Some(y as f32);
                }
            }
            None
        };

        let clamped_x = cur.x.clamp(2.5, (self.world.size_x as f32) - 2.5);
        let clamped_z = cur.z.clamp(2.5, (self.world.size_z as f32) - 2.5);
        let start_y = (cur.y.floor() as i32).clamp(2, max_y);

        // Try current column first
        if let Some(safe_y) = find_open_y(clamped_x, clamped_z, start_y) {
            self.player.position = Vec3::new(clamped_x, safe_y, clamped_z);
            self.player.velocity = Vec3::ZERO;
            self.player.on_ground = true;
            self.player.crouching = false;
            self.player.current_height = PLAYER_HEIGHT;
            self.player.current_eye_height = PLAYER_EYE_HEIGHT;
            return true;
        }

        // Try expanding spiral around current position, then around world spawn
        let origins = [
            (clamped_x.floor() as i32, clamped_z.floor() as i32, start_y),
            (
                self.spawn_point[0].floor() as i32,
                self.spawn_point[2].floor() as i32,
                (self.spawn_point[1].floor() as i32).clamp(2, max_y),
            ),
        ];
        for (ox, oz, oy) in origins {
            for r in 0..=6i32 {
                for dx in -r..=r {
                    for dz in -r..=r {
                        if r > 0 && dx.abs() != r && dz.abs() != r {
                            continue;
                        }
                        let tx = (ox + dx).clamp(2, self.world.size_x - 3);
                        let tz = (oz + dz).clamp(2, self.world.size_z - 3);
                        let fx = tx as f32 + 0.5;
                        let fz = tz as f32 + 0.5;
                        if let Some(safe_y) = find_open_y(fx, fz, oy) {
                            self.player.position = Vec3::new(fx, safe_y, fz);
                            self.player.velocity = Vec3::ZERO;
                            self.player.on_ground = true;
                            self.player.crouching = false;
                            self.player.current_height = PLAYER_HEIGHT;
                            self.player.current_eye_height = PLAYER_EYE_HEIGHT;
                            return true;
                        }
                    }
                }
            }
        }

        false
    }

    fn move_with_collision(&mut self, dt: f32) {
        // Rescue immediately if player ever starts a frame overlapping solid terrain
        if self.aabb_collides(self.player.position) {
            self.ensure_safe_player_position();
        }

        let mut pos = self.player.position;
        let vel = self.player.velocity;

        // X axis
        let next_x = (pos.x + vel.x * dt).clamp(1.5, (self.world.size_x as f32) - 1.5);
        if !self.aabb_collides(Vec3::new(next_x, pos.y, pos.z))
            && (!self.player.crouching
                || !self.player.on_ground
                || self.has_support_below(next_x, pos.y, pos.z))
        {
            pos.x = next_x;
        }

        // Z axis
        let next_z = (pos.z + vel.z * dt).clamp(1.5, (self.world.size_z as f32) - 1.5);
        if !self.aabb_collides(Vec3::new(pos.x, pos.y, next_z))
            && (!self.player.crouching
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
                // Snap cleanly onto the top face of the highest colliding floor voxel (never downward into solid!)
                let min_x = (pos.x - PLAYER_HALF_WIDTH).floor() as i32;
                let max_x = (pos.x + PLAYER_HALF_WIDTH).floor() as i32;
                let min_z = (pos.z - PLAYER_HALF_WIDTH).floor() as i32;
                let max_z = (pos.z + PLAYER_HALF_WIDTH).floor() as i32;
                let foot_y = next_y.floor() as i32;
                let top_check_y = pos.y.floor() as i32;
                let mut snapped_y = pos.y.ceil();
                let mut found_floor = false;
                for bx in min_x..=max_x {
                    for bz in min_z..=max_z {
                        for by in foot_y..=top_check_y {
                            if self.world.get_voxel(bx, by, bz).is_solid() {
                                let top = (by + 1) as f32;
                                if !found_floor || top > snapped_y {
                                    snapped_y = top;
                                    found_floor = true;
                                }
                            }
                        }
                    }
                }
                if found_floor && !self.aabb_collides(Vec3::new(pos.x, snapped_y, pos.z)) {
                    pos.y = snapped_y;
                }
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
        self.aabb_collides_with_height(pos, self.player.current_height)
    }

    fn aabb_collides_with_height(&self, pos: Vec3, height: f32) -> bool {
        let min_x = (pos.x - PLAYER_HALF_WIDTH).floor() as i32;
        let max_x = (pos.x + PLAYER_HALF_WIDTH).floor() as i32;
        let min_y = pos.y.floor() as i32;
        let max_y = (pos.y + height - 0.05).floor() as i32;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::DecodedChunk;
    use emc_core::schemas::{
        CoverageReportDto, RegionManifest, RuneDoorGate, SpawnPoint, ValidationSummary,
        WorldManifest,
    };
    use emc_core::world_math::WorldDimensions;

    fn test_sim_with_flat_floor(floor_y: usize) -> WorldSimulation {
        let manifest = WorldManifest {
            world_id: "w_sim".to_string(),
            document_id: "d_sim".to_string(),
            seed: "9f27c0de".to_string(),
            seed_display: None,
            decoration_nonce: 0,
            pipeline_version: "1.0.0".to_string(),
            mini_world: false,
            mini_world_notice: None,
            size: WorldDimensions {
                x: 32,
                z: 32,
                y: 64,
            },
            theme: "classic_overworld".to_string(),
            spawn: SpawnPoint {
                x: 8,
                y: (floor_y + 1) as i32,
                z: 8,
                structure: "library_hub".to_string(),
                document_title: None,
            },
            coverage: CoverageReportDto {
                pages_total: Some(1),
                sections_total: 1,
                covered: 1,
                exclusions: vec![],
                banner_text: None,
            },
            regions: vec![RegionManifest {
                id: "r1".to_string(),
                name: "R1".to_string(),
                signpost_line: None,
                chapter_ref: "ch_1".to_string(),
                biome: "meadow_hills".to_string(),
                polygon: vec![[0, 0], [31, 0], [31, 31], [0, 31]],
                gate: RuneDoorGate {
                    gate_type: "rune_door".to_string(),
                    requires_learned_pct: 0,
                    at: [20, 20],
                },
                landmarks: vec![],
                beacon_plaza: [8, 8],
                streamed_ready: true,
            }],
            placements: vec![],
            validation: ValidationSummary {
                min_size_ok: true,
                all_kus_placed: true,
                all_reachable: true,
            },
        };
        let mut sim = WorldSimulation::from_manifest(&manifest);
        for cz in 0..2 {
            for cx in 0..2 {
                let mut ch = DecodedChunk::new_empty(cx, cz);
                for lx in 0..16 {
                    for lz in 0..16 {
                        for y in 0..=floor_y {
                            ch.set(lx, y, lz, VoxelId::StoneBlock);
                        }
                    }
                }
                sim.world.chunks.insert((cx, cz), ch);
            }
        }
        sim.player.position = Vec3::new(8.5, (floor_y + 1) as f32, 8.5);
        sim.player.on_ground = true;
        sim
    }

    #[test]
    fn test_crouching_lowers_height_camera_and_keeps_slower_movement() {
        let mut sim = test_sim_with_flat_floor(10);
        let standing_eye_y = sim.player.eye_pos().y;
        assert!((sim.player.current_height - PLAYER_HEIGHT).abs() < 1e-4);

        // Crouch and step several frames so camera lowers smoothly
        sim.input.sneak = true;
        sim.input.forward = true;
        for _ in 0..20 {
            sim.step(0.03);
        }
        assert!(sim.player.crouching);
        assert!((sim.player.current_height - PLAYER_CROUCH_HEIGHT).abs() < 1e-4);
        assert!(
            sim.player.eye_pos().y < standing_eye_y - 0.25,
            "Camera eye height should visibly lower while crouching"
        );
        assert!(
            (sim.player.velocity.length() - 2.4).abs() < 0.05,
            "Slower crouch movement speed (2.4) must be preserved"
        );

        // Standing back up in open air restores height & eye view
        sim.input.sneak = false;
        sim.input.forward = false;
        for _ in 0..25 {
            sim.step(0.03);
        }
        assert!(!sim.player.crouching);
        assert!((sim.player.current_height - PLAYER_HEIGHT).abs() < 1e-4);
        assert!((sim.player.current_eye_height - PLAYER_EYE_HEIGHT).abs() < 0.02);
    }

    #[test]
    fn test_mining_block_spawns_world_drop_and_pickup_collects_it() {
        let mut sim = test_sim_with_flat_floor(10);
        // Place an Oak Log 2 blocks in front of the player at eye level
        let block_pos = [8, 12, 6];
        sim.world
            .set_voxel(block_pos[0], block_pos[1], block_pos[2], VoxelId::OakLog);
        sim.player.set_yaw_pitch(0.0, 0.0); // looks along -Z toward (8, 12, 6)
        sim.input.attack_held = true;

        let mut broke = false;
        for _ in 0..60 {
            let evs = sim.step(0.03);
            if evs
                .iter()
                .any(|e| matches!(e, SimEvent::BlockBroken(t) if t.pos == block_pos))
            {
                broke = true;
                break;
            }
        }
        assert!(broke, "Holding attack must break the targeted Oak Log");
        assert_eq!(sim.world.get_voxel(8, 12, 6), VoxelId::Air);
        assert_eq!(
            sim.dropped_items.len(),
            1,
            "Breaking a block must spawn a physical drop into the world"
        );
        assert_eq!(sim.dropped_items[0].item_id, "oak_log");

        // Stop attacking and walk toward the dropped item to pick it up
        sim.input.attack_held = false;
        sim.input.forward = true;
        let mut picked_up = None;
        for _ in 0..80 {
            let evs = sim.step(0.03);
            for ev in evs {
                if let SimEvent::ItemPickedUp { item_id, count, .. } = ev {
                    picked_up = Some((item_id, count));
                }
            }
            if picked_up.is_some() {
                break;
            }
        }
        assert_eq!(picked_up, Some(("oak_log".to_string(), 1)));
        assert!(
            sim.dropped_items.is_empty(),
            "Picked-up item must be removed from the world"
        );
    }

    #[test]
    fn test_embedded_player_is_rescued_above_blocks_and_can_move_freely() {
        let mut sim = test_sim_with_flat_floor(10);
        // Simulate spawning / restoring deep inside solid terrain blocks
        sim.player.position = Vec3::new(8.5, 8.2, 8.5);
        sim.player.on_ground = false;

        let rescued = sim.ensure_safe_player_position();
        assert!(
            rescued,
            "Embedded player must be rescued out of solid blocks"
        );
        assert!(
            (sim.player.position.y - 11.0).abs() < 1e-3,
            "Player should stand cleanly on top of floor y=10 (pos.y=11.0), got {}",
            sim.player.position.y
        );

        // Verify WASD movement works freely after rescue
        let start_z = sim.player.position.z;
        sim.player.set_yaw_pitch(0.0, 0.0);
        sim.input.forward = true;
        for _ in 0..15 {
            sim.step(0.03);
        }
        assert!(
            sim.player.position.z < start_z - 1.0,
            "Player must move freely forward after safe-spawn rescue"
        );
    }

    #[test]
    fn test_rescue_under_cavern_ceiling_keeps_player_on_cavern_floor() {
        let mut sim = test_sim_with_flat_floor(10);
        // Add a solid cave ceiling from y=16..=20
        for x in 6..=10 {
            for z in 6..=10 {
                for y in 16..=20 {
                    sim.world.set_voxel(x, y, z, VoxelId::DeepslateBlock);
                }
            }
        }
        // Embed player inside the cavern floor at y=9
        sim.player.position = Vec3::new(8.5, 9.0, 8.5);
        assert!(sim.ensure_safe_player_position());
        assert!(
            (sim.player.position.y - 11.0).abs() < 1e-3,
            "Cavern rescue must place player on cave floor y=11, not on roof y=21; got {}",
            sim.player.position.y
        );
    }

    #[test]
    fn test_stone_cannot_be_broken_bare_handed_and_requires_wooden_pickaxe() {
        let mut sim = test_sim_with_flat_floor(10);
        let stone_pos = [8, 12, 6];
        sim.world.set_voxel(
            stone_pos[0],
            stone_pos[1],
            stone_pos[2],
            VoxelId::StoneBlock,
        );
        sim.player.position = Vec3::new(8.5, 11.0, 8.5);
        sim.player.set_yaw_pitch(0.0, 0.0);

        // 1. Bare hands (held_pickaxe = None) MUST NOT break Stone!
        sim.held_pickaxe = None;
        sim.input.attack_held = true;
        let mut saw_tool_required = false;
        for _ in 0..80 {
            for ev in sim.step(0.04) {
                if matches!(
                    ev,
                    SimEvent::ToolRequired {
                        voxel: VoxelId::StoneBlock,
                        required: ToolTier::Wooden
                    }
                ) {
                    saw_tool_required = true;
                }
            }
        }
        assert!(
            saw_tool_required,
            "Attempting to mine Stone bare-handed must emit ToolRequired(Wooden)"
        );
        assert_eq!(
            sim.world
                .get_voxel(stone_pos[0], stone_pos[1], stone_pos[2]),
            VoxelId::StoneBlock,
            "Stone block must remain intact when punched with bare hands"
        );
        assert_eq!(sim.break_state.stage, 0);

        // 2. Equipping a Wooden Pickaxe allows mining Stone and spawns a stone drop!
        sim.input.attack_held = false;
        sim.step(0.04);
        sim.held_pickaxe = Some(ToolTier::Wooden);
        sim.input.attack_held = true;
        let mut broke = false;
        for _ in 0..80 {
            for ev in sim.step(0.04) {
                if matches!(ev, SimEvent::BlockBroken(_)) {
                    broke = true;
                }
            }
            if broke {
                break;
            }
        }
        assert!(broke, "Stone must break when holding a Wooden Pickaxe");
        assert_eq!(
            sim.world
                .get_voxel(stone_pos[0], stone_pos[1], stone_pos[2]),
            VoxelId::Air
        );
        assert!(sim.dropped_items.iter().any(|d| d.item_id == "stone"));

        // 3. Soft blocks (Oak Log) CAN still be broken with bare hands!
        let log_pos = [8, 12, 6];
        sim.world
            .set_voxel(log_pos[0], log_pos[1], log_pos[2], VoxelId::OakLog);
        sim.held_pickaxe = None;
        sim.input.attack_held = true;
        let mut broke_log = false;
        for _ in 0..60 {
            for ev in sim.step(0.04) {
                if matches!(ev, SimEvent::BlockBroken(_)) {
                    broke_log = true;
                }
            }
            if broke_log {
                break;
            }
        }
        assert!(broke_log, "Oak Log must still be breakable with bare hands");
    }
}
