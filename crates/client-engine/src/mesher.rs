//! Pure-Rust greedy voxel mesher with face culling, 2-bit baked vertex AO,
//! diagonal AO quad flip, and compact 8-byte packed `VoxelVertex` (`FRONTEND-PLAN.md` §2.2).
//! Runs both synchronously in tests/fallback and off-thread inside `emc-mesher-worker` (`ADR-F02`).

use crate::world::{VoxelId, CHUNK_H, CHUNK_W, HALO_VOLUME, HALO_W};
use bytemuck::{Pod, Zeroable};

/// Compact 8-byte GPU vertex (`#[repr(C)]`, `Pod`).
/// At 8 bytes/vertex, ~113 chunks fit in <10 MB VRAM.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct VoxelVertex {
    /// bits 0..5: x (0..=16), 5..10: z (0..=16), 10..17: y (0..=64),
    /// 17..20: normal_idx (0..5), 20..22: ao (0..3), 22..28: tile_u (0..=16), 28..32: flags (bit 28: emissive)
    pub packed_pos_norm_ao: u32,
    /// bits 0..8: tex_layer (0..63), 8..12: cb_pattern_layer (0..8), 12..18: tile_v (0..=64),
    /// 18..26: reserved, 26..32: reserved
    pub packed_mat_uv: u32,
}

impl VoxelVertex {
    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub const fn pack(
        x: u32,
        y: u32,
        z: u32,
        normal_idx: u32,
        ao: u32,
        tile_u: u32,
        tile_v: u32,
        tex_layer: u32,
        cb_pattern: u32,
        emissive: bool,
    ) -> Self {
        let p0 = (x & 0x1F)
            | ((z & 0x1F) << 5)
            | ((y & 0x7F) << 10)
            | ((normal_idx & 0x7) << 17)
            | ((ao & 0x3) << 20)
            | ((tile_u & 0x3F) << 22)
            | (if emissive { 1 << 28 } else { 0 });
        let p1 = (tex_layer & 0xFF) | ((cb_pattern & 0xF) << 8) | ((tile_v & 0x3F) << 12);
        Self {
            packed_pos_norm_ao: p0,
            packed_mat_uv: p1,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ChunkMeshData {
    pub cx: i32,
    pub cz: i32,
    pub generation: u32,
    pub opaque_vertices: Vec<VoxelVertex>,
    pub opaque_indices: Vec<u32>,
    pub cutout_vertices: Vec<VoxelVertex>,
    pub cutout_indices: Vec<u32>,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
    pub quad_count: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FaceKey {
    tex_layer: u8,
    cb_pattern: u8,
    ao: [u8; 4],
    emissive: bool,
    is_cutout: bool,
}

#[inline]
fn slab_get(slab: &[u8], hx: i32, y: i32, hz: i32) -> VoxelId {
    if hx < 0
        || hx >= HALO_W as i32
        || hz < 0
        || hz >= HALO_W as i32
        || y < 0
        || y >= CHUNK_H as i32
    {
        return VoxelId::Air;
    }
    let idx = ((hx as usize) * HALO_W + (hz as usize)) * CHUNK_H + (y as usize);
    VoxelId::from_u8(slab[idx])
}

#[inline]
fn occludes_ao(slab: &[u8], hx: i32, y: i32, hz: i32) -> u8 {
    u8::from(slab_get(slab, hx, y, hz).is_opaque())
}

#[inline]
fn vertex_ao(side1: u8, side2: u8, corner: u8) -> u8 {
    if side1 == 1 && side2 == 1 {
        0
    } else {
        3 - (side1 + side2 + corner)
    }
}

/// Greedy-meshes an `18x18x64` padded halo slab for chunk `(cx, cz)`.
/// Face direction indices: `0:+X, 1:-X, 2:+Y, 3:-Y, 4:+Z, 5:-Z`.
pub fn greedy_mesh_halo_slab(
    cx: i32,
    cz: i32,
    generation: u32,
    slab: &[u8],
    gold_border: bool,
) -> ChunkMeshData {
    let mut mesh = ChunkMeshData {
        cx,
        cz,
        generation,
        aabb_min: [
            (cx * CHUNK_W as i32) as f32,
            64.0,
            (cz * CHUNK_W as i32) as f32,
        ],
        aabb_max: [
            ((cx + 1) * CHUNK_W as i32) as f32,
            0.0,
            ((cz + 1) * CHUNK_W as i32) as f32,
        ],
        ..Default::default()
    };
    if slab.len() < HALO_VOLUME {
        return mesh;
    }

    let mut min_y = CHUNK_H as u32;
    let mut max_y = 0u32;

    // 6 cardinal sweeps:
    // Each face sweeps slices along axis `d`, building a 2D mask over `(u_axis, v_axis)`.
    // For +Y/-Y (dirs 2,3): slice = y (0..64), u = x (0..16), v = z (0..16)
    // For +X/-X (dirs 0,1): slice = x (0..16), u = z (0..16), v = y (0..64)
    // For +Z/-Z (dirs 4,5): slice = z (0..16), u = x (0..16), v = y (0..64)
    let mut mask: Vec<Option<FaceKey>> = vec![None; CHUNK_H * CHUNK_W];

    for dir in 0u8..6 {
        let (slice_len, u_len, v_len) = match dir {
            2 | 3 => (CHUNK_H, CHUNK_W, CHUNK_W),
            _ => (CHUNK_W, CHUNK_W, CHUNK_H),
        };
        let (nx, ny, nz): (i32, i32, i32) = match dir {
            0 => (1, 0, 0),
            1 => (-1, 0, 0),
            2 => (0, 1, 0),
            3 => (0, -1, 0),
            4 => (0, 0, 1),
            _ => (0, 0, -1),
        };

        for s in 0..slice_len {
            let mask_size = u_len * v_len;
            mask[..mask_size].fill(None);

            for v in 0..v_len {
                for u in 0..u_len {
                    let (lx, ly, lz) = match dir {
                        2 | 3 => (u, s, v),
                        0 | 1 => (s, v, u),
                        _ => (u, v, s),
                    };
                    let hx = (lx as i32) + 1;
                    let hz = (lz as i32) + 1;
                    let y = ly as i32;
                    let vox = slab_get(slab, hx, y, hz);
                    if vox == VoxelId::Air {
                        continue;
                    }
                    let neighbor = slab_get(slab, hx + nx, y + ny, hz + nz);
                    let visible = if vox.is_opaque() {
                        !neighbor.is_opaque()
                    } else {
                        neighbor != vox && !neighbor.is_opaque()
                    };
                    if !visible {
                        continue;
                    }

                    min_y = min_y.min(ly as u32);
                    max_y = max_y.max((ly + 1) as u32);

                    let ao = compute_face_ao(slab, hx, y, hz, dir);
                    let layer = vox.texture_layer(dir, gold_border);
                    mask[v * u_len + u] = Some(FaceKey {
                        tex_layer: layer.as_index(),
                        cb_pattern: layer.cb_pattern_id(),
                        ao,
                        emissive: vox.is_emissive(),
                        is_cutout: !vox.is_opaque(),
                    });
                }
            }

            // Greedy merge rectangles in the 2D mask
            for v in 0..v_len {
                let mut u = 0;
                while u < u_len {
                    let Some(key) = mask[v * u_len + u] else {
                        u += 1;
                        continue;
                    };
                    // Expand width along u
                    let mut w = 1usize;
                    while u + w < u_len && mask[v * u_len + (u + w)] == Some(key) {
                        w += 1;
                    }
                    // Expand height along v (capped at 16 so packed 6-bit tile_v never wraps on 64-high walls)
                    let mut h = 1usize;
                    'grow_h: while v + h < v_len && h < 16 {
                        for du in 0..w {
                            if mask[(v + h) * u_len + (u + du)] != Some(key) {
                                break 'grow_h;
                            }
                        }
                        h += 1;
                    }
                    // Clear merged cells
                    for dv in 0..h {
                        for du in 0..w {
                            mask[(v + dv) * u_len + (u + du)] = None;
                        }
                    }

                    emit_quad(
                        &mut mesh, dir, s as u32, u as u32, v as u32, w as u32, h as u32, key,
                    );
                    u += w;
                }
            }
        }
    }

    if min_y <= max_y {
        mesh.aabb_min[1] = min_y as f32;
        mesh.aabb_max[1] = max_y as f32;
    } else {
        mesh.aabb_min[1] = 0.0;
        mesh.aabb_max[1] = 0.0;
    }

    mesh
}

fn compute_face_ao(slab: &[u8], hx: i32, y: i32, hz: i32, dir: u8) -> [u8; 4] {
    // 4 corners in quad (u, v) order: (0,0), (1,0), (1,1), (0,1)
    let (nx, ny, nz, ux, uy, uz, vx, vy, vz): (i32, i32, i32, i32, i32, i32, i32, i32, i32) =
        match dir {
            0 => (1, 0, 0, 0, 0, 1, 0, 1, 0),
            1 => (-1, 0, 0, 0, 0, 1, 0, 1, 0),
            2 => (0, 1, 0, 1, 0, 0, 0, 0, 1),
            3 => (0, -1, 0, 1, 0, 0, 0, 0, 1),
            4 => (0, 0, 1, 1, 0, 0, 0, 1, 0),
            _ => (0, 0, -1, 1, 0, 0, 0, 1, 0),
        };

    let bx = hx + nx;
    let by = y + ny;
    let bz = hz + nz;

    let signs: [(i32, i32); 4] = [(-1, -1), (1, -1), (1, 1), (-1, 1)];
    let mut out = [3u8; 4];
    for (idx, (su, sv)) in signs.into_iter().enumerate() {
        let s1 = occludes_ao(slab, bx + ux * su, by + uy * su, bz + uz * su);
        let s2 = occludes_ao(slab, bx + vx * sv, by + vy * sv, bz + vz * sv);
        let c = occludes_ao(
            slab,
            bx + ux * su + vx * sv,
            by + uy * su + vy * sv,
            bz + uz * su + vz * sv,
        );
        out[idx] = vertex_ao(s1, s2, c);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn emit_quad(
    mesh: &mut ChunkMeshData,
    dir: u8,
    s: u32,
    u: u32,
    v: u32,
    w: u32,
    h: u32,
    key: FaceKey,
) {
    type QuadCorner = (u32, u32, u32, u32, u32);
    // 4 corner positions (x, y, z) and local tiling UVs (tu, tv) in CCW outward-facing winding order
    // (Right-handed coords: (p1 - p0) x (p2 - p0) points along the outward face normal).
    let (corners, ao_order): ([QuadCorner; 4], [usize; 4]) = match dir {
        0 => {
            // +X: s=x, u=z, v=y  -> outward normal (+1, 0, 0)
            let x = s + 1;
            (
                [
                    (x, v, u + w, 0, h),
                    (x, v, u, w, h),
                    (x, v + h, u, w, 0),
                    (x, v + h, u + w, 0, 0),
                ],
                [1, 0, 3, 2],
            )
        }
        1 => {
            // -X: s=x, u=z, v=y  -> outward normal (-1, 0, 0)
            let x = s;
            (
                [
                    (x, v, u, 0, h),
                    (x, v, u + w, w, h),
                    (x, v + h, u + w, w, 0),
                    (x, v + h, u, 0, 0),
                ],
                [0, 1, 2, 3],
            )
        }
        2 => {
            // +Y: s=y, u=x, v=z  -> outward normal (0, +1, 0)
            let y = s + 1;
            (
                [
                    (u, y, v, 0, 0),
                    (u, y, v + h, 0, h),
                    (u + w, y, v + h, w, h),
                    (u + w, y, v, w, 0),
                ],
                [0, 3, 2, 1],
            )
        }
        3 => {
            // -Y: s=y, u=x, v=z  -> outward normal (0, -1, 0)
            let y = s;
            (
                [
                    (u, y, v + h, 0, h),
                    (u, y, v, 0, 0),
                    (u + w, y, v, w, 0),
                    (u + w, y, v + h, w, h),
                ],
                [3, 0, 1, 2],
            )
        }
        4 => {
            // +Z: s=z, u=x, v=y  -> outward normal (0, 0, +1)
            let z = s + 1;
            (
                [
                    (u, v, z, 0, h),
                    (u + w, v, z, w, h),
                    (u + w, v + h, z, w, 0),
                    (u, v + h, z, 0, 0),
                ],
                [0, 1, 2, 3],
            )
        }
        _ => {
            // -Z: s=z, u=x, v=y  -> outward normal (0, 0, -1)
            let z = s;
            (
                [
                    (u + w, v, z, 0, h),
                    (u, v, z, w, h),
                    (u, v + h, z, w, 0),
                    (u + w, v + h, z, 0, 0),
                ],
                [1, 0, 3, 2],
            )
        }
    };

    let (verts, indices) = if key.is_cutout {
        (&mut mesh.cutout_vertices, &mut mesh.cutout_indices)
    } else {
        (&mut mesh.opaque_vertices, &mut mesh.opaque_indices)
    };

    let quad_ao = [
        key.ao[ao_order[0]],
        key.ao[ao_order[1]],
        key.ao[ao_order[2]],
        key.ao[ao_order[3]],
    ];
    let base_idx = verts.len() as u32;
    for (i, (x, y, z, tu, tv)) in corners.into_iter().enumerate() {
        verts.push(VoxelVertex::pack(
            x,
            y,
            z,
            u32::from(dir),
            u32::from(quad_ao[i]),
            tu,
            tv,
            u32::from(key.tex_layer),
            u32::from(key.cb_pattern),
            key.emissive,
        ));
    }

    // Flip quad diagonal along the brighter AO pair to prevent anisotropic AO interpolation artifacts
    if quad_ao[0] + quad_ao[2] > quad_ao[1] + quad_ao[3] {
        indices.extend_from_slice(&[
            base_idx,
            base_idx + 1,
            base_idx + 2,
            base_idx,
            base_idx + 2,
            base_idx + 3,
        ]);
    } else {
        indices.extend_from_slice(&[
            base_idx + 1,
            base_idx + 2,
            base_idx + 3,
            base_idx + 1,
            base_idx + 3,
            base_idx,
        ]);
    }

    mesh.quad_count += 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{DecodedChunk, WorldState};

    #[test]
    fn test_greedy_mesher_reduces_flat_chunk_to_minimal_quads() {
        let mut ws = WorldState {
            size_x: 16,
            size_z: 16,
            size_y: 64,
            chunks: Default::default(),
            bindings: Default::default(),
            region_bounds: Default::default(),
            unlocked_regions: Default::default(),
            free_roam: false,
            guardian_gold_border: false,
        };
        let mut chunk = DecodedChunk::new_empty(0, 0);
        for lx in 0..CHUNK_W {
            for lz in 0..CHUNK_W {
                chunk.set(lx, 10, lz, VoxelId::GrassBlock);
            }
        }
        ws.chunks.insert((0, 0), chunk);
        let slab = ws.extract_halo_slab(0, 0);
        let mesh = greedy_mesh_halo_slab(0, 0, 1, &slab, false);
        // Naive meshing of 16x16 flat grass slab emits 256 top + 256 bottom + 64 side = 576 quads.
        // Greedy meshing merges the entire 16x16 top, 16x16 bottom, and 4 side strips into 6 quads!
        assert_eq!(mesh.quad_count, 6);
        assert_eq!(mesh.opaque_vertices.len(), 24);
        assert_eq!(mesh.opaque_indices.len(), 36);
    }

    #[test]
    fn test_all_six_face_directions_have_outward_ccw_winding() {
        let mut ws = WorldState {
            size_x: 16,
            size_z: 16,
            size_y: 64,
            chunks: Default::default(),
            bindings: Default::default(),
            region_bounds: Default::default(),
            unlocked_regions: Default::default(),
            free_roam: false,
            guardian_gold_border: false,
        };
        let mut chunk = DecodedChunk::new_empty(0, 0);
        chunk.set(5, 10, 5, VoxelId::StoneBlock);
        ws.chunks.insert((0, 0), chunk);
        let slab = ws.extract_halo_slab(0, 0);
        let mesh = greedy_mesh_halo_slab(0, 0, 1, &slab, false);
        assert_eq!(mesh.quad_count, 6);

        let unpack_pos = |v: VoxelVertex| -> glam::Vec3 {
            let x = (v.packed_pos_norm_ao & 0x1F) as f32;
            let z = ((v.packed_pos_norm_ao >> 5) & 0x1F) as f32;
            let y = ((v.packed_pos_norm_ao >> 10) & 0x7F) as f32;
            glam::Vec3::new(x, y, z)
        };
        let expected_normals = [
            glam::Vec3::X,
            -glam::Vec3::X,
            glam::Vec3::Y,
            -glam::Vec3::Y,
            glam::Vec3::Z,
            -glam::Vec3::Z,
        ];
        for tri in mesh.opaque_indices.as_chunks::<3>().0 {
            let v0 = mesh.opaque_vertices[tri[0] as usize];
            let v1 = mesh.opaque_vertices[tri[1] as usize];
            let v2 = mesh.opaque_vertices[tri[2] as usize];
            let dir = ((v0.packed_pos_norm_ao >> 17) & 0x7) as usize;
            let p0 = unpack_pos(v0);
            let p1 = unpack_pos(v1);
            let p2 = unpack_pos(v2);
            let n = (p1 - p0).cross(p2 - p0).normalize();
            assert!(
                n.dot(expected_normals[dir]) > 0.99,
                "dir {dir} winding inverted! got normal {n:?}, expected {:?}",
                expected_normals[dir]
            );
        }
    }
}
