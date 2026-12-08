//! E-Minecraft voxel engine, greedy mesher, unified 3D (`wgpu`) & 2D Expedition Map renderers,
//! procedural 16x16 texture atlas, pure-geometry pixel font, and pure-Rust WebAudio synthesis
//! (`ADR-F01..F04`).

pub mod atlas;
pub mod audio;
pub mod expedition_2d;
pub mod mesher;
pub mod pixel_font;
pub mod renderer;
pub mod sim;
pub mod tokens;
pub mod wgpu_3d;
pub mod world;

pub use atlas::{pickaxe_svg_markup, ProceduralAtlas, TextureLayer};
pub use audio::{
    global_audio_settings, play_global_sound, set_global_biome_ambience, set_global_muted,
    set_global_popup_ducked, set_global_volumes, AudioEngine, AudioSettings, BlockMaterial,
    SoundCue,
};
#[cfg(target_arch = "wasm32")]
pub use expedition_2d::render_hud_minimap;
pub use expedition_2d::{pick_column_block, ExpeditionMap2dRenderer};
pub use mesher::{greedy_mesh_halo_slab, ChunkMeshData, VoxelVertex};
pub use pixel_font::{measure_pixel_text_width, render_pixel_text_svg, TextAnchor};
pub use renderer::{FallbackReason, GraphicsPreset, RenderBackendKind, WorldRenderer};
pub use sim::{
    break_duration_ms, pickaxe_speed_multiplier, raycast_voxel, BreakProgressState, DroppedItem,
    FrameBudgetMonitor, Frustum, InputState, Particle, PlayerCamera, SimEvent, TargetBlock,
    WorldSimulation, PLAYER_CROUCH_EYE_HEIGHT, PLAYER_CROUCH_HEIGHT, PLAYER_EYE_HEIGHT,
    PLAYER_HEIGHT,
};
pub use tokens::{CoreColors, ThemePalette, CORE_COLORS};
pub use wgpu_3d::Wgpu3dRenderer;
pub use world::{decode_chunk_payload, BlockBinding, DecodedChunk, VoxelId, WorldState};
