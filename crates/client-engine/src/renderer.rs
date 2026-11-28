//! Unified `WorldRenderer` trait and quality/backend definitions (`ADR-F04`).

use crate::sim::{TargetBlock, WorldSimulation};
use crate::world::{DecodedChunk, VoxelId};
use emc_core::WorldTheme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallbackReason {
    NoWebGpuOrWebGl2,
    ContextLostUnrecoverable,
    UserSelected2dMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderBackendKind {
    WgpuWebGpu,
    WgpuWebGl2,
    ExpeditionMap2d { reason: FallbackReason },
}

impl RenderBackendKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::WgpuWebGpu => "WebGPU 3D",
            Self::WgpuWebGl2 => "WebGL2 3D",
            Self::ExpeditionMap2d { .. } => "2D Expedition Map",
        }
    }

    pub const fn is_2d(self) -> bool {
        matches!(self, Self::ExpeditionMap2d { .. })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GraphicsPreset {
    Fast,
    #[default]
    Fancy,
    Fabulous,
    Lite,
}

impl GraphicsPreset {
    pub const fn dpr_cap(self) -> f32 {
        match self {
            Self::Lite => 1.25,
            Self::Fast => 1.5,
            Self::Fancy | Self::Fabulous => 2.0,
        }
    }

    pub const fn view_distance_chunks(self) -> i32 {
        match self {
            Self::Lite => 3,
            Self::Fast => 4,
            Self::Fancy | Self::Fabulous => 6,
        }
    }

    pub const fn default_glow(self) -> f32 {
        match self {
            Self::Fabulous => 2.4,
            Self::Fancy => 1.6,
            Self::Fast | Self::Lite => 0.0,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Fancy => "fancy",
            Self::Fabulous => "fabulous",
            Self::Lite => "lite",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "fast" => Self::Fast,
            "fabulous" => Self::Fabulous,
            "lite" => Self::Lite,
            _ => Self::Fancy,
        }
    }
}

/// First-class renderer interface shared by `Wgpu3dRenderer` and `ExpeditionMap2dRenderer` (`ADR-F04`).
pub trait WorldRenderer {
    fn backend_kind(&self) -> RenderBackendKind;
    fn resize(&mut self, logical_w: u32, logical_h: u32, dpr: f32);
    fn sync_chunk(&mut self, sim: &WorldSimulation, chunk: &DecodedChunk);
    fn apply_block_delta(&mut self, sim: &WorldSimulation, pos: [i32; 3], new_block: VoxelId);
    fn apply_theme_and_a11y(
        &mut self,
        theme: WorldTheme,
        cb_patterns: bool,
        reduced_motion: bool,
        glow: f32,
        texture_scale: u32,
    );
    fn set_waypoint(&mut self, target: Option<[f32; 3]>);
    fn pick_target(
        &self,
        sim: &WorldSimulation,
        pointer_ndc: Option<[f32; 2]>,
    ) -> Option<TargetBlock>;
    fn render_frame(&mut self, sim: &WorldSimulation, dt_secs: f32);
    fn dispose(&mut self);
}
