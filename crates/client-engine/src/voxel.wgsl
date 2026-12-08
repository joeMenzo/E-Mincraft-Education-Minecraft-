// E-Minecraft Unified Voxel Uber-Shader (WebGPU + WebGL2 via Naga)
// Uses a single 256x256 2D texture atlas (16x16 grid of 16x16 pixel tiles = 256 slots):
//   0..36  : Albedo RGBA tiles
//   36..72 : Emissive mask tiles
//   72..80 : Colorblind high-contrast pattern tiles
//   80..90 : 10-stage break crack tiles
// 100% WebGPU + WebGL2 + software GL reliable with Nearest filtering and zero bleeding!

struct FrameUniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,      // xyz = eye, w = time_secs
    fog_color: vec4<f32>,       // rgb = theme fog, w = fog_end_dist
    sun_color: vec4<f32>,       // rgb = theme sun, w = emissive_glow (0 in reduced-motion/Lite)
    ambient_color: vec4<f32>,   // rgb = theme ambient, w = cb_enabled (0.0 or 1.0)
    crack_info: vec4<f32>,      // x = crack_stage (0..10), yzw = reserved
    crack_pos: vec4<f32>,       // xyz = targeted block pos, w = 1 if active
};

struct ChunkOrigin {
    origin: vec4<f32>,          // x = cx*16, y = 0, z = cz*16, w = 0
};

@group(0) @binding(0) var<uniform> u: FrameUniforms;
@group(1) @binding(0) var atlas_tex: texture_2d<f32>;
@group(1) @binding(1) var block_sampler: sampler;
@group(2) @binding(0) var<uniform> chunk_u: ChunkOrigin;

const EMIS_BASE: u32 = 36u;
const CB_BASE: u32 = 72u;
const CRACK_BASE: u32 = 80u;

struct VsIn {
    @location(0) packed_pos_norm_ao: u32,
    @location(1) packed_mat_uv: u32,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) shade: f32,
    @location(3) @interpolate(flat) tex_layer: u32,
    @location(4) @interpolate(flat) cb_layer: u32,
    @location(5) emissive: f32,
};

fn face_sun_shade(normal_idx: u32) -> f32 {
    if (normal_idx == 2u) { return 1.00; } // +Y
    if (normal_idx == 3u) { return 0.58; } // -Y
    if (normal_idx == 0u || normal_idx == 1u) { return 0.86; } // +-X
    return 0.78; // +-Z
}

fn sample_tile(tile_idx: u32, tiled_uv: vec2<f32>) -> vec4<f32> {
    let col = f32(tile_idx & 15u);
    let row = f32(tile_idx >> 4u);
    let local_uv = clamp(tiled_uv, vec2<f32>(0.002), vec2<f32>(0.998));
    let atlas_uv = (vec2<f32>(col, row) + local_uv) / 16.0;
    return textureSampleLevel(atlas_tex, block_sampler, atlas_uv, 0.0);
}

@vertex
fn vs_main(inp: VsIn) -> VsOut {
    let p0 = inp.packed_pos_norm_ao;
    let p1 = inp.packed_mat_uv;

    let lx = f32(p0 & 0x1Fu);
    let lz = f32((p0 >> 5u) & 0x1Fu);
    let ly = f32((p0 >> 10u) & 0x7Fu);
    let norm_idx = (p0 >> 17u) & 0x7u;
    let ao_bits = (p0 >> 20u) & 0x3u;
    let tile_u = f32((p0 >> 22u) & 0x3Fu);
    let emissive = select(0.0, 1.0, ((p0 >> 28u) & 1u) == 1u);

    let tex_layer = p1 & 0xFFu;
    let cb_layer = (p1 >> 8u) & 0xFu;
    let tile_v = f32((p1 >> 12u) & 0x3Fu);

    let world = vec3<f32>(chunk_u.origin.x + lx, ly, chunk_u.origin.z + lz);
    let ao_factor = 0.58 + 0.14 * f32(ao_bits); // 0->0.58, 1->0.72, 2->0.86, 3->1.00
    let shade = face_sun_shade(norm_idx) * ao_factor;

    var out: VsOut;
    out.clip_pos = u.view_proj * vec4<f32>(world, 1.0);
    out.world_pos = world;
    out.uv = vec2<f32>(tile_u, tile_v);
    out.shade = shade;
    out.tex_layer = tex_layer;
    out.cb_layer = cb_layer;
    out.emissive = emissive;
    return out;
}

@fragment
fn fs_main(inp: VsOut) -> @location(0) vec4<f32> {
    let tiled_uv = fract(inp.uv);
    let albedo = sample_tile(inp.tex_layer, tiled_uv);
    if (albedo.a < 0.25) {
        discard;
    }

    var rgb = albedo.rgb * (u.ambient_color.rgb * 0.42 + u.sun_color.rgb * inp.shade * 0.78);

    // Emissive rune veins, crystals, beacons, campfires (pulse=0 when glow==0 / reduced-motion)
    let emis_mask = sample_tile(EMIS_BASE + inp.tex_layer, tiled_uv).r;
    if (inp.emissive > 0.5 && emis_mask > 0.1) {
        let pulse = 0.85 + 0.15 * sin(u.camera_pos.w * 2.2);
        let glow_boost = 1.0 + u.sun_color.w * 0.28 * pulse;
        rgb = mix(rgb, albedo.rgb * glow_boost, emis_mask);
    }

    // Colorblind high-contrast pattern overlay (FR-1102/1103) toggled via uniform (0 remesh!)
    if (u.ambient_color.w > 0.5 && inp.cb_layer > 0u) {
        let cb_val = sample_tile(CB_BASE + (inp.cb_layer - 1u), tiled_uv).r;
        if (cb_val > 0.5) {
            let lum = dot(rgb, vec3<f32>(0.299, 0.587, 0.114));
            rgb = select(vec3<f32>(0.96, 0.96, 0.98), vec3<f32>(0.08, 0.08, 0.11), lum > 0.45);
        }
    }

    // 10-stage break crack overlay on targeted block (FR-405)
    if (u.crack_pos.w > 0.5 && u.crack_info.x >= 1.0) {
        let bmin = u.crack_pos.xyz - vec3<f32>(0.02);
        let bmax = u.crack_pos.xyz + vec3<f32>(1.02);
        if (all(inp.world_pos >= bmin) && all(inp.world_pos <= bmax)) {
            let stage_idx = u32(clamp(u.crack_info.x - 1.0, 0.0, 9.0));
            let crack = sample_tile(CRACK_BASE + stage_idx, tiled_uv);
            rgb = mix(rgb, vec3<f32>(0.02, 0.02, 0.04), crack.a * 0.9);
        }
    }

    // Distance fog matching theme sky/fog color (blends cleanly into Bedrock Border wall)
    let dist = distance(inp.world_pos, u.camera_pos.xyz);
    let fog_start = u.fog_color.w * 0.52;
    let fog_t = clamp((dist - fog_start) / max(1.0, u.fog_color.w - fog_start), 0.0, 1.0);
    let final_rgb = mix(rgb, u.fog_color.rgb, fog_t * fog_t);

    return vec4<f32>(final_rgb, albedo.a);
}

// Physical dropped-item mini-block pipeline (reuses @group(0) FrameUniforms + @group(1) atlas)
struct DropVsIn {
    @location(0) world_pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) shade: f32,
    @location(3) tex_layer: u32,
};

struct DropVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) shade: f32,
    @location(3) @interpolate(flat) tex_layer: u32,
};

@vertex
fn vs_drop(inp: DropVsIn) -> DropVsOut {
    var out: DropVsOut;
    out.clip_pos = u.view_proj * vec4<f32>(inp.world_pos, 1.0);
    out.world_pos = inp.world_pos;
    out.uv = inp.uv;
    out.shade = inp.shade;
    out.tex_layer = inp.tex_layer;
    return out;
}

@fragment
fn fs_drop(inp: DropVsOut) -> @location(0) vec4<f32> {
    let albedo = sample_tile(inp.tex_layer, inp.uv);
    if (albedo.a < 0.25) {
        discard;
    }

    var rgb = albedo.rgb * (u.ambient_color.rgb * 0.48 + u.sun_color.rgb * inp.shade * 0.84);

    let emis_mask = sample_tile(EMIS_BASE + inp.tex_layer, inp.uv).r;
    if (emis_mask > 0.1) {
        let pulse = 0.85 + 0.15 * sin(u.camera_pos.w * 2.2);
        let glow_boost = 1.0 + u.sun_color.w * 0.28 * pulse;
        rgb = mix(rgb, albedo.rgb * glow_boost, emis_mask);
    }

    let dist = distance(inp.world_pos, u.camera_pos.xyz);
    let fog_start = u.fog_color.w * 0.52;
    let fog_t = clamp((dist - fog_start) / max(1.0, u.fog_color.w - fog_start), 0.0, 1.0);
    let final_rgb = mix(rgb, u.fog_color.rgb, fog_t * fog_t);

    return vec4<f32>(final_rgb, albedo.a);
}
