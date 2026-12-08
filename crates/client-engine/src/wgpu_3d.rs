//! 3D `wgpu` voxel renderer with WebGPU → WebGL2 automatic fallback (`ADR-F01`, `ADR-F04`).
//! Uses `texture_2d_array` (albedo, emissive, CB patterns, 10-stage cracks), greedy-meshed
//! 8-byte packed vertices, Gribb-Hartmann frustum culling, and pooled GPU chunk buffers.

use crate::atlas::{ProceduralAtlas, ATLAS_LAYERS, CB_PATTERN_LAYERS, CRACK_LAYERS, TEX_SIZE};
#[cfg(target_arch = "wasm32")]
use crate::mesher::VoxelVertex;
use crate::mesher::{greedy_mesh_halo_slab, ChunkMeshData};
use crate::renderer::{GraphicsPreset, RenderBackendKind, WorldRenderer};
use crate::sim::{Frustum, TargetBlock, WorldSimulation};
use crate::tokens::ThemePalette;
use crate::world::{DecodedChunk, VoxelId, CHUNK_W};
use bytemuck::{Pod, Zeroable};
use emc_core::WorldTheme;
use std::collections::HashMap;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;

pub const VOXEL_WGSL: &str = include_str!("voxel.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct FrameUniforms {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    fog_color: [f32; 4],
    sun_color: [f32; 4],
    ambient_color: [f32; 4],
    crack_info: [f32; 4],
    crack_pos: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ChunkOriginUniform {
    origin: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct DropVertex {
    pos: [f32; 3],
    uv: [f32; 2],
    shade: f32,
    tex_layer: u32,
}

#[cfg(target_arch = "wasm32")]
const INITIAL_DROP_VERT_CAP: usize = 24 * 32;
#[cfg(target_arch = "wasm32")]
const INITIAL_DROP_IDX_CAP: usize = 36 * 32;

struct GpuChunkSlot {
    opaque_vb: Option<wgpu::Buffer>,
    opaque_ib: Option<wgpu::Buffer>,
    opaque_index_count: u32,
    cutout_vb: Option<wgpu::Buffer>,
    cutout_ib: Option<wgpu::Buffer>,
    cutout_index_count: u32,
    origin_bg: wgpu::BindGroup,
    aabb_min: [f32; 3],
    aabb_max: [f32; 3],
    generation: u32,
}

pub struct Wgpu3dRenderer {
    backend_kind: RenderBackendKind,
    #[cfg(target_arch = "wasm32")]
    canvas: web_sys::HtmlCanvasElement,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    depth_view: wgpu::TextureView,
    pipeline_opaque: wgpu::RenderPipeline,
    pipeline_cutout: wgpu::RenderPipeline,
    pipeline_drop: wgpu::RenderPipeline,
    drop_vb: wgpu::Buffer,
    drop_ib: wgpu::Buffer,
    drop_vert_cap: usize,
    drop_idx_cap: usize,
    uniform_buffer: wgpu::Buffer,
    uniform_bind_group: wgpu::BindGroup,
    atlas_bind_group: wgpu::BindGroup,
    atlas_bgl: wgpu::BindGroupLayout,
    chunk_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    chunks: HashMap<(i32, i32), GpuChunkSlot>,
    theme: WorldTheme,
    seed: u32,
    cb_patterns: bool,
    reduced_motion: bool,
    glow: f32,
    preset: GraphicsPreset,
    waypoint: Option<[f32; 3]>,
}

impl Wgpu3dRenderer {
    /// Initializes `wgpu` on the provided HTML canvas, preferring WebGPU and falling back to WebGL2.
    /// Returns `Err` if neither WebGPU nor WebGL2 is available so caller seamlessly falls back to 2D Expedition Map.
    #[cfg(target_arch = "wasm32")]
    pub async fn try_new(
        canvas: web_sys::HtmlCanvasElement,
        theme: WorldTheme,
        seed: u32,
        preset: GraphicsPreset,
    ) -> Result<Self, String> {
        // Mobile browsers (Android Chrome / iOS Safari) often advertise experimental WebGPU
        // adapters that fail sRGB/surface presentation with a black screen; prefer battle-tested
        // WebGL2 on mobile devices!
        let prefer_webgl2_first = is_mobile_browser();

        // 1. Try WebGPU FIRST on desktop without touching the DOM <canvas> until an adapter & device succeed.
        if !prefer_webgl2_first {
            let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
                backends: wgpu::Backends::BROWSER_WEBGPU,
                ..Default::default()
            });
            if let Some(adapter) = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    compatible_surface: None,
                    force_fallback_adapter: false,
                })
                .await
            {
                let limits =
                    wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
                if let Ok((device, queue)) = adapter
                    .request_device(
                        &wgpu::DeviceDescriptor {
                            label: Some("emc-wgpu-device"),
                            required_features: wgpu::Features::empty(),
                            required_limits: limits,
                            memory_hints: wgpu::MemoryHints::Performance,
                        },
                        None,
                    )
                    .await
                {
                    if let Ok(surface) =
                        instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
                    {
                        let caps = surface.get_capabilities(&adapter);
                        // Use the browser's preferred surface format (`caps.formats[0]`) rather than
                        // forcing sRGB, which fails validation on mobile/certain WebGPU drivers.
                        if let Some(format) = caps.formats.first().copied() {
                            let max_dim = device.limits().max_texture_dimension_2d.max(1);
                            let init_w = canvas.width().clamp(1, max_dim);
                            let init_h = canvas.height().clamp(1, max_dim);
                            canvas.set_width(init_w);
                            canvas.set_height(init_h);
                            let alpha_mode = caps
                                .alpha_modes
                                .iter()
                                .copied()
                                .find(|&m| m == wgpu::CompositeAlphaMode::Opaque)
                                .or_else(|| caps.alpha_modes.first().copied())
                                .unwrap_or(wgpu::CompositeAlphaMode::Auto);
                            let surface_config = wgpu::SurfaceConfiguration {
                                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                                format,
                                width: init_w,
                                height: init_h,
                                present_mode: wgpu::PresentMode::Fifo,
                                alpha_mode,
                                view_formats: vec![],
                                desired_maximum_frame_latency: 2,
                            };
                            device.push_error_scope(wgpu::ErrorFilter::Validation);
                            surface.configure(&device, &surface_config);
                            let renderer = Self::build_pipelines(
                                RenderBackendKind::WgpuWebGpu,
                                canvas.clone(),
                                device,
                                queue,
                                surface,
                                surface_config,
                                theme,
                                seed,
                                preset,
                            );
                            if renderer.device.pop_error_scope().await.is_none() {
                                return Ok(renderer);
                            }
                        }
                    }
                }
            }
        }

        // 2. Probe WebGL2 on a detached temporary <canvas> so we never poison the live DOM
        // <canvas> if WebGL2 is disabled (preserving a clean canvas for the 2D Expedition Map).
        let webgl2_supported = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.create_element("canvas").ok())
            .and_then(|el| el.dyn_into::<web_sys::HtmlCanvasElement>().ok())
            .and_then(|probe| probe.get_context("webgl2").ok().flatten())
            .is_some();

        if webgl2_supported {
            let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
                backends: wgpu::Backends::GL,
                ..Default::default()
            });
            if let Ok(surface) =
                instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
            {
                if let Some(adapter) = instance
                    .request_adapter(&wgpu::RequestAdapterOptions {
                        power_preference: wgpu::PowerPreference::HighPerformance,
                        compatible_surface: Some(&surface),
                        force_fallback_adapter: false,
                    })
                    .await
                {
                    let limits = wgpu::Limits::downlevel_webgl2_defaults()
                        .using_resolution(adapter.limits());
                    if let Ok((device, queue)) = adapter
                        .request_device(
                            &wgpu::DeviceDescriptor {
                                label: Some("emc-wgpu-device"),
                                required_features: wgpu::Features::empty(),
                                required_limits: limits,
                                memory_hints: wgpu::MemoryHints::Performance,
                            },
                            None,
                        )
                        .await
                    {
                        let caps = surface.get_capabilities(&adapter);
                        // Prefer non-sRGB Rgba8Unorm on mobile WebGL2 for maximum Adreno/Mali/Safari compatibility
                        let chosen_format = if prefer_webgl2_first {
                            caps.formats
                                .iter()
                                .copied()
                                .find(|&f| f == wgpu::TextureFormat::Rgba8Unorm)
                                .or_else(|| caps.formats.first().copied())
                        } else {
                            caps.formats
                                .iter()
                                .copied()
                                .find(|f| f.is_srgb())
                                .or_else(|| caps.formats.first().copied())
                        };
                        if let Some(format) = chosen_format {
                            let max_dim = device.limits().max_texture_dimension_2d.max(1);
                            let init_w = canvas.width().clamp(1, max_dim);
                            let init_h = canvas.height().clamp(1, max_dim);
                            canvas.set_width(init_w);
                            canvas.set_height(init_h);
                            let alpha_mode = caps
                                .alpha_modes
                                .iter()
                                .copied()
                                .find(|&m| m == wgpu::CompositeAlphaMode::Opaque)
                                .or_else(|| caps.alpha_modes.first().copied())
                                .unwrap_or(wgpu::CompositeAlphaMode::Auto);
                            let surface_config = wgpu::SurfaceConfiguration {
                                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                                format,
                                width: init_w,
                                height: init_h,
                                present_mode: wgpu::PresentMode::Fifo,
                                alpha_mode,
                                view_formats: vec![],
                                desired_maximum_frame_latency: 2,
                            };
                            device.push_error_scope(wgpu::ErrorFilter::Validation);
                            surface.configure(&device, &surface_config);
                            let renderer = Self::build_pipelines(
                                RenderBackendKind::WgpuWebGl2,
                                canvas.clone(),
                                device,
                                queue,
                                surface,
                                surface_config,
                                theme,
                                seed,
                                preset,
                            );
                            if renderer.device.pop_error_scope().await.is_none() {
                                return Ok(renderer);
                            }
                        }
                    }
                }
            }
        }

        Err("Neither WebGPU nor WebGL2 is available on this device".to_string())
    }

    #[allow(clippy::too_many_arguments)]
    #[cfg(target_arch = "wasm32")]
    fn build_pipelines(
        backend_kind: RenderBackendKind,
        canvas: web_sys::HtmlCanvasElement,
        device: wgpu::Device,
        queue: wgpu::Queue,
        surface: wgpu::Surface<'static>,
        surface_config: wgpu::SurfaceConfiguration,
        theme: WorldTheme,
        seed: u32,
        preset: GraphicsPreset,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("emc-voxel-wgsl"),
            source: wgpu::ShaderSource::Wgsl(VOXEL_WGSL.into()),
        });

        let uniform_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("emc-uniform-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let atlas_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("emc-atlas-bgl"),
            entries: &[
                tex_2d_entry(0),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let chunk_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("emc-chunk-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("emc-voxel-pl"),
            bind_group_layouts: &[&uniform_bgl, &atlas_bgl, &chunk_bgl],
            push_constant_ranges: &[],
        });

        let vbuf_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<VoxelVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Uint32,
                },
                wgpu::VertexAttribute {
                    offset: 4,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Uint32,
                },
            ],
        };

        let make_pipeline = |blend: Option<wgpu::BlendState>, cull: Option<wgpu::Face>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("emc-voxel-pipe"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: std::slice::from_ref(&vbuf_layout),
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: surface_config.format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: cull,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth24Plus,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::Less,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let pipeline_opaque = make_pipeline(None, Some(wgpu::Face::Back));
        let pipeline_cutout = make_pipeline(Some(wgpu::BlendState::ALPHA_BLENDING), None);

        let drop_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("emc-drop-pl"),
            bind_group_layouts: &[&uniform_bgl, &atlas_bgl],
            push_constant_ranges: &[],
        });
        let drop_vbuf_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<DropVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 12,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 20,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32,
                },
                wgpu::VertexAttribute {
                    offset: 24,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Uint32,
                },
            ],
        };
        let pipeline_drop = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("emc-drop-pipe"),
            layout: Some(&drop_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_drop"),
                buffers: std::slice::from_ref(&drop_vbuf_layout),
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_drop"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth24Plus,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let drop_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("emc-drop-vb"),
            size: (INITIAL_DROP_VERT_CAP * std::mem::size_of::<DropVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let drop_ib = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("emc-drop-ib"),
            size: (INITIAL_DROP_IDX_CAP * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("emc-frame-ub"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("emc-uniform-bg"),
            layout: &uniform_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("emc-nearest-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let atlas = ProceduralAtlas::build(theme, seed);
        let atlas_bind_group =
            upload_atlas_bind_group(&device, &queue, &atlas_bgl, &sampler, &atlas);
        let depth_view = create_depth_view(&device, surface_config.width, surface_config.height);

        Self {
            backend_kind,
            canvas,
            device,
            queue,
            surface,
            surface_config,
            depth_view,
            pipeline_opaque,
            pipeline_cutout,
            pipeline_drop,
            drop_vb,
            drop_ib,
            drop_vert_cap: INITIAL_DROP_VERT_CAP,
            drop_idx_cap: INITIAL_DROP_IDX_CAP,
            uniform_buffer,
            uniform_bind_group,
            atlas_bind_group,
            atlas_bgl,
            chunk_bgl,
            sampler,
            chunks: HashMap::new(),
            theme,
            seed,
            cb_patterns: false,
            reduced_motion: false,
            glow: preset.default_glow(),
            preset,
            waypoint: None,
        }
    }

    pub fn set_preset(&mut self, preset: GraphicsPreset) {
        self.preset = preset;
        if !self.reduced_motion {
            self.glow = preset.default_glow();
        }
    }

    pub fn upload_chunk_mesh(&mut self, mesh: &ChunkMeshData) {
        let make_buf =
            |label: &str, data: &[u8], usage: wgpu::BufferUsages| -> Option<wgpu::Buffer> {
                if data.is_empty() {
                    return None;
                }
                let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size: data.len() as u64,
                    usage: usage | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.queue.write_buffer(&buf, 0, data);
                Some(buf)
            };

        let origin_u = ChunkOriginUniform {
            origin: [
                (mesh.cx * CHUNK_W as i32) as f32,
                0.0,
                (mesh.cz * CHUNK_W as i32) as f32,
                0.0,
            ],
        };
        let origin_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("emc-chunk-origin-ub"),
            size: std::mem::size_of::<ChunkOriginUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&origin_buf, 0, bytemuck::bytes_of(&origin_u));
        let origin_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("emc-chunk-origin-bg"),
            layout: &self.chunk_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: origin_buf.as_entire_binding(),
            }],
        });

        let slot = GpuChunkSlot {
            opaque_vb: make_buf(
                "emc-chunk-ovb",
                bytemuck::cast_slice(&mesh.opaque_vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            opaque_ib: make_buf(
                "emc-chunk-oib",
                bytemuck::cast_slice(&mesh.opaque_indices),
                wgpu::BufferUsages::INDEX,
            ),
            opaque_index_count: mesh.opaque_indices.len() as u32,
            cutout_vb: make_buf(
                "emc-chunk-cvb",
                bytemuck::cast_slice(&mesh.cutout_vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            cutout_ib: make_buf(
                "emc-chunk-cib",
                bytemuck::cast_slice(&mesh.cutout_indices),
                wgpu::BufferUsages::INDEX,
            ),
            cutout_index_count: mesh.cutout_indices.len() as u32,
            origin_bg,
            aabb_min: mesh.aabb_min,
            aabb_max: mesh.aabb_max,
            generation: mesh.generation,
        };
        self.chunks.insert((mesh.cx, mesh.cz), slot);
    }
}

impl WorldRenderer for Wgpu3dRenderer {
    fn backend_kind(&self) -> RenderBackendKind {
        self.backend_kind
    }

    fn resize(&mut self, logical_w: u32, logical_h: u32, dpr: f32) {
        let max_dim = self.device.limits().max_texture_dimension_2d.max(1);
        let capped_dpr = dpr.clamp(1.0, self.preset.dpr_cap());
        let w = (((logical_w as f32) * capped_dpr).round().max(1.0) as u32).min(max_dim);
        let h = (((logical_h as f32) * capped_dpr).round().max(1.0) as u32).min(max_dim);
        if w == self.surface_config.width && h == self.surface_config.height {
            return;
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.canvas.set_width(w);
            self.canvas.set_height(h);
        }
        self.surface_config.width = w;
        self.surface_config.height = h;
        self.surface.configure(&self.device, &self.surface_config);
        self.depth_view = create_depth_view(&self.device, w, h);
    }

    fn sync_chunk(&mut self, sim: &WorldSimulation, chunk: &DecodedChunk) {
        if let Some(existing) = self.chunks.get(&(chunk.cx, chunk.cz)) {
            if existing.generation == chunk.generation && !chunk.dirty {
                return;
            }
        }
        let slab = sim.world.extract_halo_slab(chunk.cx, chunk.cz);
        let mesh = greedy_mesh_halo_slab(
            chunk.cx,
            chunk.cz,
            chunk.generation,
            &slab,
            sim.world.guardian_gold_border,
        );
        self.upload_chunk_mesh(&mesh);
    }

    fn apply_block_delta(&mut self, sim: &WorldSimulation, pos: [i32; 3], _new_block: VoxelId) {
        let cx = pos[0].div_euclid(CHUNK_W as i32);
        let cz = pos[2].div_euclid(CHUNK_W as i32);
        for (dx, dz) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)] {
            if let Some(ch) = sim.world.chunks.get(&(cx + dx, cz + dz)) {
                let slab = sim.world.extract_halo_slab(ch.cx, ch.cz);
                let mesh = greedy_mesh_halo_slab(
                    ch.cx,
                    ch.cz,
                    ch.generation,
                    &slab,
                    sim.world.guardian_gold_border,
                );
                self.upload_chunk_mesh(&mesh);
            }
        }
    }

    fn apply_theme_and_a11y(
        &mut self,
        theme: WorldTheme,
        cb_patterns: bool,
        reduced_motion: bool,
        glow: f32,
        _texture_scale: u32,
    ) {
        self.cb_patterns = cb_patterns;
        self.reduced_motion = reduced_motion;
        self.glow = if reduced_motion {
            0.0
        } else {
            glow.clamp(0.0, 6.0)
        };
        if theme != self.theme {
            self.theme = theme;
            let atlas = ProceduralAtlas::build(theme, self.seed);
            self.atlas_bind_group = upload_atlas_bind_group(
                &self.device,
                &self.queue,
                &self.atlas_bgl,
                &self.sampler,
                &atlas,
            );
        }
    }

    fn set_waypoint(&mut self, target: Option<[f32; 3]>) {
        self.waypoint = target;
    }

    fn pick_target(
        &self,
        sim: &WorldSimulation,
        _pointer_ndc: Option<[f32; 2]>,
    ) -> Option<TargetBlock> {
        sim.target.clone()
    }

    fn render_frame(&mut self, sim: &WorldSimulation, _dt_secs: f32) {
        // Sync any newly loaded/dirty chunks within view distance
        let p_cx = (sim.player.position.x.floor() as i32).div_euclid(CHUNK_W as i32);
        let p_cz = (sim.player.position.z.floor() as i32).div_euclid(CHUNK_W as i32);
        let view_dist = self.preset.view_distance_chunks();

        let mut to_sync = Vec::new();
        for (&(cx, cz), ch) in &sim.world.chunks {
            if (cx - p_cx).abs() <= view_dist && (cz - p_cz).abs() <= view_dist {
                let needs_upload = self
                    .chunks
                    .get(&(cx, cz))
                    .map(|s| s.generation != ch.generation)
                    .unwrap_or(true);
                if needs_upload {
                    to_sync.push((cx, cz));
                }
            }
        }
        // Sync any newly loaded/dirty chunks within view distance (up to 16/frame for instant world pop-in)
        for (cx, cz) in to_sync.into_iter().take(16) {
            if let Some(ch) = sim.world.chunks.get(&(cx, cz)) {
                let slab = sim.world.extract_halo_slab(cx, cz);
                let mesh = greedy_mesh_halo_slab(
                    cx,
                    cz,
                    ch.generation,
                    &slab,
                    sim.world.guardian_gold_border,
                );
                self.upload_chunk_mesh(&mesh);
            }
        }
        // Recycle chunks beyond view_distance + 2 to keep VRAM flat in 30-min soak (`DoD-19`)
        let evict_dist = view_dist + 2;
        self.chunks.retain(|&(cx, cz), _| {
            (cx - p_cx).abs() <= evict_dist && (cz - p_cz).abs() <= evict_dist
        });

        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.surface_config);
                return;
            }
            Err(_) => return,
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let aspect =
            (self.surface_config.width as f32) / (self.surface_config.height.max(1) as f32);
        let fog_end = ((view_dist as f32) * (CHUNK_W as f32)).max(48.0);
        let vp = sim.player.proj_matrix(aspect, fog_end + 32.0) * sim.player.view_matrix();
        let frustum = Frustum::from_view_proj(vp);
        let palette = ThemePalette::for_theme(self.theme);
        let fog = if sim.world.guardian_gold_border {
            [0.78, 0.68, 0.34]
        } else {
            palette.fog_color
        };

        let crack_pos = sim
            .break_state
            .target
            .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32, 1.0])
            .unwrap_or([0.0, 0.0, 0.0, 0.0]);

        let mut visible_keys: Vec<(i32, i32)> = self
            .chunks
            .iter()
            .filter(|(_, slot)| frustum.intersects_aabb(slot.aabb_min, slot.aabb_max))
            .map(|(&k, _)| k)
            .collect();
        // Front-to-back sort maximizes early-Z rejection
        visible_keys.sort_by_key(|&(cx, cz)| (cx - p_cx).pow(2) + (cz - p_cz).pow(2));

        // Write FrameUniforms ONCE per frame and draw ALL visible chunks in ONE single render pass!
        let uniforms = FrameUniforms {
            view_proj: vp.to_cols_array_2d(),
            camera_pos: [
                sim.player.eye_pos().x,
                sim.player.eye_pos().y,
                sim.player.eye_pos().z,
                if self.reduced_motion {
                    0.0
                } else {
                    sim.elapsed_secs
                },
            ],
            fog_color: [fog[0], fog[1], fog[2], fog_end],
            sun_color: [
                palette.sun_color[0],
                palette.sun_color[1],
                palette.sun_color[2],
                self.glow,
            ],
            ambient_color: [
                palette.ambient_color[0],
                palette.ambient_color[1],
                palette.ambient_color[2],
                if self.cb_patterns { 1.0 } else { 0.0 },
            ],
            crack_info: [f32::from(sim.break_state.stage), 0.0, 0.0, 0.0],
            crack_pos,
        };
        self.queue
            .write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));

        // Build dynamic mini-cube geometry for all physical dropped items in the world
        let (drop_verts, drop_indices) = build_dropped_item_mesh(sim, self.reduced_motion);
        let drop_index_count = drop_indices.len() as u32;
        if !drop_verts.is_empty() && !drop_indices.is_empty() {
            if drop_verts.len() > self.drop_vert_cap {
                let new_cap = drop_verts.len().next_power_of_two();
                self.drop_vb = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("emc-drop-vb"),
                    size: (new_cap * std::mem::size_of::<DropVertex>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.drop_vert_cap = new_cap;
            }
            if drop_indices.len() > self.drop_idx_cap {
                let new_cap = drop_indices.len().next_power_of_two();
                self.drop_ib = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("emc-drop-ib"),
                    size: (new_cap * std::mem::size_of::<u32>()) as u64,
                    usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.drop_idx_cap = new_cap;
            }
            self.queue
                .write_buffer(&self.drop_vb, 0, bytemuck::cast_slice(&drop_verts));
            self.queue
                .write_buffer(&self.drop_ib, 0, bytemuck::cast_slice(&drop_indices));
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("emc-frame-enc"),
            });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("emc-world-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(fog[0]),
                            g: f64::from(fog[1]),
                            b: f64::from(fog[2]),
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });

            // Pass 1: Opaque geometry (front-to-back)
            pass.set_pipeline(&self.pipeline_opaque);
            pass.set_bind_group(0, &self.uniform_bind_group, &[]);
            pass.set_bind_group(1, &self.atlas_bind_group, &[]);
            for &(cx, cz) in &visible_keys {
                if let Some(slot) = self.chunks.get(&(cx, cz)) {
                    if let (Some(vb), Some(ib)) = (&slot.opaque_vb, &slot.opaque_ib) {
                        pass.set_bind_group(2, &slot.origin_bg, &[]);
                        pass.set_vertex_buffer(0, vb.slice(..));
                        pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..slot.opaque_index_count, 0, 0..1);
                    }
                }
            }

            // Pass 2: Cutout / translucent blocks (leaves, glass, flowers, torches)
            pass.set_pipeline(&self.pipeline_cutout);
            pass.set_bind_group(0, &self.uniform_bind_group, &[]);
            pass.set_bind_group(1, &self.atlas_bind_group, &[]);
            for &(cx, cz) in &visible_keys {
                if let Some(slot) = self.chunks.get(&(cx, cz)) {
                    if let (Some(vb), Some(ib)) = (&slot.cutout_vb, &slot.cutout_ib) {
                        pass.set_bind_group(2, &slot.origin_bg, &[]);
                        pass.set_vertex_buffer(0, vb.slice(..));
                        pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..slot.cutout_index_count, 0, 0..1);
                    }
                }
            }

            // Pass 3: Spinning, bobbing dropped-item mini-blocks
            if drop_index_count > 0 {
                pass.set_pipeline(&self.pipeline_drop);
                pass.set_bind_group(0, &self.uniform_bind_group, &[]);
                pass.set_bind_group(1, &self.atlas_bind_group, &[]);
                pass.set_vertex_buffer(0, self.drop_vb.slice(..));
                pass.set_index_buffer(self.drop_ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..drop_index_count, 0, 0..1);
            }
        }

        self.queue.submit(Some(encoder.finish()));
        frame.present();
    }

    fn dispose(&mut self) {
        self.chunks.clear();
    }
}

/// Builds 6-face textured mini-cubes (side ~0.34 blocks) for all dropped items currently in the world.
fn build_dropped_item_mesh(
    sim: &WorldSimulation,
    reduced_motion: bool,
) -> (Vec<DropVertex>, Vec<u32>) {
    if sim.dropped_items.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let mut verts = Vec::with_capacity(sim.dropped_items.len() * 24);
    let mut indices = Vec::with_capacity(sim.dropped_items.len() * 36);
    let h = 0.17f32; // half-size -> 0.34 block cube

    // 6 faces: (face_dir, shade, 4 local corners in CCW order)
    let faces: [(u8, f32, [[f32; 3]; 4]); 6] = [
        (0, 0.86, [[h, -h, h], [h, -h, -h], [h, h, -h], [h, h, h]]), // +X
        (
            1,
            0.86,
            [[-h, -h, -h], [-h, -h, h], [-h, h, h], [-h, h, -h]],
        ), // -X
        (2, 1.00, [[-h, h, h], [h, h, h], [h, h, -h], [-h, h, -h]]), // +Y
        (
            3,
            0.62,
            [[-h, -h, -h], [h, -h, -h], [h, -h, h], [-h, -h, h]],
        ), // -Y
        (4, 0.78, [[-h, -h, h], [h, -h, h], [h, h, h], [-h, h, h]]), // +Z
        (
            5,
            0.78,
            [[h, -h, -h], [-h, -h, -h], [-h, h, -h], [h, h, -h]],
        ), // -Z
    ];
    let uvs: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];

    for item in &sim.dropped_items {
        let angle = if reduced_motion {
            0.35
        } else {
            item.age_secs * 2.1 + (item.id as f32) * 0.7
        };
        let bob = if reduced_motion {
            0.0
        } else {
            (item.age_secs * 3.4 + (item.id as f32) * 0.5).sin() * 0.08
        };
        let (sa, ca) = angle.sin_cos();
        let center_x = item.pos.x;
        let center_y = item.pos.y + 0.24 + bob;
        let center_z = item.pos.z;

        for &(face_dir, shade, corners) in &faces {
            let tex_layer = u32::from(
                item.voxel
                    .texture_layer(face_dir, sim.world.guardian_gold_border)
                    .as_index(),
            );
            let base = verts.len() as u32;
            for (ci, c) in corners.iter().enumerate() {
                let rx = c[0] * ca - c[2] * sa;
                let rz = c[0] * sa + c[2] * ca;
                verts.push(DropVertex {
                    pos: [center_x + rx, center_y + c[1], center_z + rz],
                    uv: uvs[ci],
                    shade,
                    tex_layer,
                });
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    (verts, indices)
}

#[cfg(target_arch = "wasm32")]
fn is_mobile_browser() -> bool {
    let Some(win) = web_sys::window() else {
        return false;
    };
    let narrow = win
        .inner_width()
        .ok()
        .and_then(|v| v.as_f64())
        .map(|w| w <= 900.0)
        .unwrap_or(false);
    let coarse = win
        .match_media("(pointer: coarse)")
        .ok()
        .flatten()
        .map(|mql| mql.matches())
        .unwrap_or(false);
    narrow || coarse
}

#[cfg(target_arch = "wasm32")]
fn tex_2d_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn create_depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("emc-depth"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth24Plus,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

fn upload_atlas_bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    atlas: &ProceduralAtlas,
) -> wgpu::BindGroup {
    // Pack all 90 16x16 RGBA tiles into ONE 256x256 (16x16 grid) 2D texture atlas:
    //   0..36  : Albedo RGBA
    //   36..72 : Emissive mask (expanded to RGBA)
    //   72..80 : Colorblind pattern mask (expanded to RGBA)
    //   80..90 : 10-stage break cracks RGBA
    const GRID: usize = 16;
    const ATLAS_PX: usize = GRID * TEX_SIZE; // 256
    let mut img = vec![0u8; ATLAS_PX * ATLAS_PX * 4];

    let blit_rgba = |dst: &mut [u8], tile_idx: usize, src: &[u8]| {
        let col = tile_idx % GRID;
        let row = tile_idx / GRID;
        for y in 0..TEX_SIZE {
            let src_off = y * TEX_SIZE * 4;
            let dst_off = ((row * TEX_SIZE + y) * ATLAS_PX + col * TEX_SIZE) * 4;
            dst[dst_off..dst_off + TEX_SIZE * 4]
                .copy_from_slice(&src[src_off..src_off + TEX_SIZE * 4]);
        }
    };

    let blit_r8 = |dst: &mut [u8], tile_idx: usize, src: &[u8]| {
        let col = tile_idx % GRID;
        let row = tile_idx / GRID;
        for y in 0..TEX_SIZE {
            for x in 0..TEX_SIZE {
                let v = src[y * TEX_SIZE + x];
                let dst_off = ((row * TEX_SIZE + y) * ATLAS_PX + col * TEX_SIZE + x) * 4;
                dst[dst_off] = v;
                dst[dst_off + 1] = v;
                dst[dst_off + 2] = v;
                dst[dst_off + 3] = 255;
            }
        }
    };

    let rgba_stride = TEX_SIZE * TEX_SIZE * 4;
    let r8_stride = TEX_SIZE * TEX_SIZE;
    for i in 0..ATLAS_LAYERS {
        blit_rgba(
            &mut img,
            i,
            &atlas.albedo_layers[i * rgba_stride..(i + 1) * rgba_stride],
        );
        blit_r8(
            &mut img,
            ATLAS_LAYERS + i,
            &atlas.emissive_layers[i * r8_stride..(i + 1) * r8_stride],
        );
    }
    for i in 0..CB_PATTERN_LAYERS {
        blit_r8(
            &mut img,
            ATLAS_LAYERS * 2 + i,
            &atlas.cb_pattern_layers[i * r8_stride..(i + 1) * r8_stride],
        );
    }
    for i in 0..CRACK_LAYERS {
        blit_rgba(
            &mut img,
            ATLAS_LAYERS * 2 + CB_PATTERN_LAYERS + i,
            &atlas.crack_layers[i * rgba_stride..(i + 1) * rgba_stride],
        );
    }

    let size = wgpu::Extent3d {
        width: ATLAS_PX as u32,
        height: ATLAS_PX as u32,
        depth_or_array_layers: 1,
    };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("emc-2d-atlas"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &img,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some((ATLAS_PX * 4) as u32),
            rows_per_image: Some(ATLAS_PX as u32),
        },
        size,
    );
    let atlas_view = tex.create_view(&wgpu::TextureViewDescriptor::default());

    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("emc-atlas-bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&atlas_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}
