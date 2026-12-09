//! First-class P0 2D "Expedition Map" Canvas2D fallback renderer + HUD Minimap (`ADR-F04`, `DoD-18`).
//! Shares the exact `ProceduralAtlas`, `WorldState`, and `WorldSimulation` with the 3D engine so
//! breaking ores, opening popups, quizzes, Rune Doors, and the Guardian work identically without WebGL2!

use crate::atlas::ProceduralAtlas;
use crate::renderer::{FallbackReason, RenderBackendKind, WorldRenderer};
use crate::sim::{TargetBlock, WorldSimulation, MAX_INTERACT_REACH};
#[cfg(target_arch = "wasm32")]
use crate::tokens::{ThemePalette, CORE_COLORS};
use crate::world::{DecodedChunk, VoxelId};
use emc_core::WorldTheme;

pub struct ExpeditionMap2dRenderer {
    reason: FallbackReason,
    #[cfg(target_arch = "wasm32")]
    canvas: web_sys::HtmlCanvasElement,
    #[cfg(target_arch = "wasm32")]
    ctx: web_sys::CanvasRenderingContext2d,
    logical_w: u32,
    logical_h: u32,
    dpr: f32,
    zoom: f32,
    texture_scale: u32,
    theme: WorldTheme,
    seed: u32,
    cb_patterns: bool,
    reduced_motion: bool,
    glow: f32,
    atlas: ProceduralAtlas,
    waypoint: Option<[f32; 3]>,
}

impl ExpeditionMap2dRenderer {
    #[cfg(target_arch = "wasm32")]
    pub fn new(
        canvas: web_sys::HtmlCanvasElement,
        theme: WorldTheme,
        seed: u32,
        reason: FallbackReason,
    ) -> Result<Self, String> {
        use wasm_bindgen::JsCast;
        let ctx = canvas
            .get_context("2d")
            .map_err(|e| format!("2D context error: {e:?}"))?
            .ok_or_else(|| "2D context unavailable".to_string())?
            .dyn_into::<web_sys::CanvasRenderingContext2d>()
            .map_err(|_| "failed to cast CanvasRenderingContext2d".to_string())?;
        ctx.set_image_smoothing_enabled(false);
        let w = canvas.width().max(320);
        let h = canvas.height().max(240);
        Ok(Self {
            reason,
            canvas,
            ctx,
            logical_w: w,
            logical_h: h,
            dpr: 1.0,
            zoom: 1.0,
            texture_scale: 4,
            theme,
            seed,
            cb_patterns: false,
            reduced_motion: false,
            glow: 2.4,
            atlas: ProceduralAtlas::build(theme, seed),
            waypoint: None,
        })
    }

    pub fn set_zoom(&mut self, zoom: f32) {
        self.zoom = zoom.clamp(0.5, 2.0);
    }

    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    pub fn tile_px(&self) -> f32 {
        (16.0 * (self.texture_scale.clamp(2, 6) as f32) * 0.55 * self.zoom).clamp(16.0, 72.0)
    }

    /// Maps normalized canvas coordinates (`0..=1`, `0..=1`) to a world column `(wx, wz)` and picks
    /// the surface interactive block within reach (`MAX_INTERACT_REACH` blocks of player).
    pub fn pick_at_uv(&self, sim: &WorldSimulation, u: f32, v: f32) -> Option<TargetBlock> {
        let tile = self.tile_px();
        let px = u * (self.logical_w as f32);
        let py = v * (self.logical_h as f32);
        let cx = (self.logical_w as f32) * 0.5;
        let cy = (self.logical_h as f32) * 0.5;
        let wx = (sim.player.position.x + (px - cx) / tile).floor() as i32;
        let wz = (sim.player.position.z + (py - cy) / tile).floor() as i32;
        pick_column_block(sim, wx, wz)
    }
}

/// Picks the surface block at `(wx, wz)` if within reach of the player.
pub fn pick_column_block(sim: &WorldSimulation, wx: i32, wz: i32) -> Option<TargetBlock> {
    if wx < 0 || wz < 0 || wx >= sim.world.size_x || wz >= sim.world.size_z {
        return None;
    }
    let dx = (wx as f32 + 0.5) - sim.player.position.x;
    let dz = (wz as f32 + 0.5) - sim.player.position.z;
    if (dx * dx + dz * dz).sqrt() > MAX_INTERACT_REACH + 2.0 {
        return None;
    }
    let sy = sim.world.surface_y_at(wx, wz);
    let vox = sim.world.get_voxel(wx, sy, wz);
    if vox == VoxelId::Air {
        return None;
    }
    let pos = [wx, sy, wz];
    Some(TargetBlock {
        pos,
        adjacent_place_pos: [wx, (sy + 1).min(sim.world.size_y - 1), wz],
        voxel: vox,
        region_id: sim.world.region_id_at(wx, wz),
        binding: sim.world.bindings.get(&pos).cloned(),
    })
}

impl WorldRenderer for ExpeditionMap2dRenderer {
    fn backend_kind(&self) -> RenderBackendKind {
        RenderBackendKind::ExpeditionMap2d {
            reason: self.reason,
        }
    }

    fn resize(&mut self, logical_w: u32, logical_h: u32, dpr: f32) {
        self.logical_w = logical_w.max(1);
        self.logical_h = logical_h.max(1);
        self.dpr = dpr.clamp(1.0, 2.0);
        #[cfg(target_arch = "wasm32")]
        {
            self.canvas
                .set_width(((self.logical_w as f32) * self.dpr).round() as u32);
            self.canvas
                .set_height(((self.logical_h as f32) * self.dpr).round() as u32);
            let _ = self.ctx.set_transform(
                f64::from(self.dpr),
                0.0,
                0.0,
                f64::from(self.dpr),
                0.0,
                0.0,
            );
            self.ctx.set_image_smoothing_enabled(false);
        }
    }

    fn sync_chunk(&mut self, _sim: &WorldSimulation, _chunk: &DecodedChunk) {}

    fn apply_block_delta(&mut self, _sim: &WorldSimulation, _pos: [i32; 3], _new_block: VoxelId) {}

    fn apply_theme_and_a11y(
        &mut self,
        theme: WorldTheme,
        cb_patterns: bool,
        reduced_motion: bool,
        glow: f32,
        texture_scale: u32,
    ) {
        self.cb_patterns = cb_patterns;
        self.reduced_motion = reduced_motion;
        self.glow = if reduced_motion { 0.0 } else { glow };
        self.texture_scale = texture_scale.clamp(2, 8);
        if theme != self.theme {
            self.theme = theme;
            self.atlas = ProceduralAtlas::build(theme, self.seed);
        }
    }

    fn set_waypoint(&mut self, target: Option<[f32; 3]>) {
        self.waypoint = target;
    }

    fn pick_target(
        &self,
        sim: &WorldSimulation,
        pointer_ndc: Option<[f32; 2]>,
    ) -> Option<TargetBlock> {
        if let Some([u, v]) = pointer_ndc {
            return self.pick_at_uv(sim, u, v);
        }
        // Keyboard fallback: target block directly in front of player avatar
        let fwd = sim.player.forward_dir();
        let tx = (sim.player.position.x + fwd.x * 1.4).floor() as i32;
        let tz = (sim.player.position.z + fwd.z * 1.4).floor() as i32;
        pick_column_block(sim, tx, tz)
    }

    fn render_frame(&mut self, sim: &WorldSimulation, _dt_secs: f32) {
        #[cfg(target_arch = "wasm32")]
        {
            let ctx = &self.ctx;
            let w = f64::from(self.logical_w);
            let h = f64::from(self.logical_h);
            let palette = ThemePalette::for_theme(self.theme);

            ctx.set_fill_style_str(palette.bg);
            ctx.fill_rect(0.0, 0.0, w, h);

            let tile = f64::from(self.tile_px());
            let half_cols = ((w / tile) * 0.5).ceil() as i32 + 2;
            let half_rows = ((h / tile) * 0.5).ceil() as i32 + 2;
            let pcx = sim.player.position.x.floor() as i32;
            let pcz = sim.player.position.z.floor() as i32;
            let origin_x = w * 0.5 - f64::from(sim.player.position.x) * tile;
            let origin_y = h * 0.5 - f64::from(sim.player.position.z) * tile;
            let pulse = if self.reduced_motion {
                0.9
            } else {
                0.78 + 0.22 * (sim.elapsed_secs * 2.6).sin()
            };

            for wz in (pcz - half_rows).max(0)..=(pcz + half_rows).min(sim.world.size_z - 1) {
                for wx in (pcx - half_cols).max(0)..=(pcx + half_cols).min(sim.world.size_x - 1) {
                    let sy = sim.world.surface_y_at(wx, wz);
                    let vox = sim.world.get_voxel(wx, sy, wz);
                    let sx = (origin_x + f64::from(wx) * tile).floor();
                    let sy_px = (origin_y + f64::from(wz) * tile).floor();
                    let sz = tile.ceil();

                    let color = voxel_2d_color(vox, &palette, sim.world.guardian_gold_border);
                    ctx.set_fill_style_str(color);
                    ctx.fill_rect(sx, sy_px, sz, sz);

                    // Elevation cliff relief shadow along south/east edges (`FRONTEND-PLAN §3`)
                    let east_y = sim
                        .world
                        .surface_y_at((wx + 1).min(sim.world.size_x - 1), wz);
                    let south_y = sim
                        .world
                        .surface_y_at(wx, (wz + 1).min(sim.world.size_z - 1));
                    if sy > east_y || sy > south_y {
                        ctx.set_fill_style_str("rgba(0,0,0,0.28)");
                        ctx.fill_rect(sx, sy_px + sz - 3.0, sz, 3.0);
                        ctx.fill_rect(sx + sz - 3.0, sy_px, 3.0, sz);
                    }

                    // Highlight curriculum blocks with distinct silhouettes + optional CB pattern
                    if vox.is_emissive()
                        || matches!(vox, VoxelId::QuizChest | VoxelId::LoreBookshelf)
                    {
                        ctx.set_stroke_style_str("#000000");
                        ctx.set_line_width(2.0);
                        ctx.stroke_rect(sx + 1.0, sy_px + 1.0, sz - 2.0, sz - 2.0);

                        if vox == VoxelId::KnowledgeOre || vox == VoxelId::InsightCrystal {
                            ctx.set_global_alpha(f64::from(pulse));
                            ctx.set_fill_style_str(if vox == VoxelId::InsightCrystal {
                                palette.accent2
                            } else {
                                palette.accent
                            });
                            let inset = (sz * 0.22).max(4.0);
                            ctx.fill_rect(
                                sx + inset,
                                sy_px + inset,
                                sz - inset * 2.0,
                                sz - inset * 2.0,
                            );
                            ctx.set_global_alpha(1.0);
                        }

                        if self.cb_patterns {
                            ctx.set_fill_style_str("#FFFFFF");
                            let glyph = match vox {
                                VoxelId::KnowledgeOre => "◆",
                                VoxelId::InsightCrystal => "✦",
                                VoxelId::RuneDoor => "▲",
                                VoxelId::QuizChest => "?",
                                VoxelId::BeaconOfRecall => "◎",
                                VoxelId::GuardianShrine => "★",
                                VoxelId::CraftingTable => "⊞",
                                _ => "•",
                            };
                            ctx.set_font("bold 14px 'Atkinson Hyperlegible', sans-serif");
                            let _ = ctx.fill_text(glyph, sx + sz * 0.34, sy_px + sz * 0.66);
                        }
                    }

                    // 10-stage break crack overlay on targeted block (`FR-405`)
                    if sim.break_state.target == Some([wx, sy, wz]) && sim.break_state.stage > 0 {
                        let frac = f64::from(sim.break_state.stage) / 10.0;
                        ctx.set_fill_style_str(&format!("rgba(0,0,0,{:.2})", 0.25 + frac * 0.5));
                        ctx.fill_rect(sx + 2.0, sy_px + 2.0, sz - 4.0, sz - 4.0);
                        ctx.set_stroke_style_str(CORE_COLORS.gold);
                        ctx.set_line_width(2.0);
                        ctx.stroke_rect(sx + 1.0, sy_px + 1.0, sz - 2.0, sz - 2.0);
                    } else if sim.target.as_ref().map(|t| t.pos) == Some([wx, sy, wz]) {
                        ctx.set_stroke_style_str("#FFFFFF");
                        ctx.set_line_width(2.0);
                        ctx.stroke_rect(sx + 1.0, sy_px + 1.0, sz - 2.0, sz - 2.0);
                    }
                }
            }

            // Compass waypoint guide line (`FR-505`)
            if let Some(wp) = self.waypoint.or(sim.waypoint) {
                let wx = origin_x + f64::from(wp[0]) * tile + tile * 0.5;
                let wy = origin_y + f64::from(wp[2]) * tile + tile * 0.5;
                ctx.set_stroke_style_str(CORE_COLORS.diamond_cyan);
                ctx.set_line_width(2.0);
                ctx.begin_path();
                ctx.move_to(w * 0.5, h * 0.5);
                ctx.line_to(wx, wy);
                ctx.stroke();
                ctx.set_fill_style_str(CORE_COLORS.amethyst);
                ctx.fill_rect(wx - 7.0, wy - 7.0, 14.0, 14.0);
            }

            // Physical dropped block items resting in the world (with subtle bob + bright outline)
            for item in &sim.dropped_items {
                let ix = origin_x + f64::from(item.pos.x) * tile;
                let bob = if self.reduced_motion {
                    0.0
                } else {
                    f64::from((item.age_secs * 4.2).sin() * 2.5)
                };
                let iy = origin_y + f64::from(item.pos.z) * tile + bob;
                let drop_sz = (tile * 0.36).clamp(8.0, 18.0);
                let half = drop_sz * 0.5;
                ctx.set_fill_style_str("#000000");
                ctx.fill_rect(
                    ix - half - 1.5,
                    iy - half - 1.5,
                    drop_sz + 3.0,
                    drop_sz + 3.0,
                );
                let col = voxel_2d_color(item.voxel, &palette, sim.world.guardian_gold_border);
                ctx.set_fill_style_str(col);
                ctx.fill_rect(ix - half, iy - half, drop_sz, drop_sz);
                ctx.set_stroke_style_str(CORE_COLORS.gold);
                ctx.set_line_width(1.5);
                ctx.stroke_rect(
                    ix - half - 0.5,
                    iy - half - 0.5,
                    drop_sz + 1.0,
                    drop_sz + 1.0,
                );
            }

            // 2D pixel break particles
            for p in &sim.particles {
                let px = origin_x + f64::from(p.pos.x) * tile;
                let py = origin_y + f64::from(p.pos.z) * tile;
                let r = (p.color[0] * 255.0) as u8;
                let g = (p.color[1] * 255.0) as u8;
                let b = (p.color[2] * 255.0) as u8;
                ctx.set_fill_style_str(&format!("rgb({r},{g},{b})"));
                ctx.fill_rect(px - 3.0, py - 3.0, 6.0, 6.0);
            }

            // Player directional marker at center (compact tucked silhouette when crouching)
            let cx = w * 0.5;
            let cy = h * 0.5;
            let outer = if sim.player.crouching { 13.0 } else { 16.0 };
            let inner = if sim.player.crouching { 9.0 } else { 12.0 };
            ctx.set_fill_style_str("#000000");
            ctx.fill_rect(cx - outer * 0.5, cy - outer * 0.5, outer, outer);
            ctx.set_fill_style_str(if sim.player.crouching {
                CORE_COLORS.diamond_cyan
            } else {
                CORE_COLORS.gold
            });
            ctx.fill_rect(cx - inner * 0.5, cy - inner * 0.5, inner, inner);
            let fwd = sim.player.forward_dir();
            ctx.set_fill_style_str("#FFFFFF");
            ctx.fill_rect(
                cx + f64::from(fwd.x) * 9.0 - 3.0,
                cy + f64::from(fwd.z) * 9.0 - 3.0,
                6.0,
                6.0,
            );
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = sim;
        }
    }

    fn dispose(&mut self) {}
}

/// Renders the `132x92` chapter-colored HUD Minimap (`PRD §10.3`).
#[cfg(target_arch = "wasm32")]
pub fn render_hud_minimap(
    canvas: &web_sys::HtmlCanvasElement,
    sim: &WorldSimulation,
    theme: WorldTheme,
) {
    use wasm_bindgen::JsCast;
    let Ok(Some(ctx_obj)) = canvas.get_context("2d") else {
        return;
    };
    let Ok(ctx) = ctx_obj.dyn_into::<web_sys::CanvasRenderingContext2d>() else {
        return;
    };
    ctx.set_image_smoothing_enabled(false);
    let w = f64::from(canvas.width().max(1));
    let h = f64::from(canvas.height().max(1));
    let palette = ThemePalette::for_theme(theme);

    ctx.set_fill_style_str(palette.bg2);
    ctx.fill_rect(0.0, 0.0, w, h);

    // Draw chapter-colored region blocks
    let sx = w / f64::from(sim.world.size_x.max(1));
    let sy = h / f64::from(sim.world.size_z.max(1));
    for (idx, (rid, (min_p, max_p))) in sim.world.region_bounds.iter().enumerate() {
        let unlocked = sim.world.free_roam || sim.world.unlocked_regions.contains(rid);
        ctx.set_fill_style_str(if unlocked {
            palette.biomes[idx % 4]
        } else {
            "#2B2B33"
        });
        ctx.fill_rect(
            f64::from(min_p[0]) * sx,
            f64::from(min_p[1]) * sy,
            f64::from((max_p[0] - min_p[0]).max(1)) * sx,
            f64::from((max_p[1] - min_p[1]).max(1)) * sy,
        );
    }

    // Draw ore / crystal / guardian pins
    for (&pos, binding) in &sim.world.bindings {
        if binding.ku_id.is_some() {
            ctx.set_fill_style_str(palette.accent);
            ctx.fill_rect(f64::from(pos[0]) * sx, f64::from(pos[2]) * sy, 2.5, 2.5);
        } else if binding.gate_for_region.is_some() {
            ctx.set_fill_style_str(CORE_COLORS.amethyst);
            ctx.fill_rect(
                f64::from(pos[0]) * sx - 1.0,
                f64::from(pos[2]) * sy - 1.0,
                4.0,
                4.0,
            );
        }
    }

    // Waypoint marker
    if let Some(wp) = sim.waypoint {
        ctx.set_fill_style_str(CORE_COLORS.diamond_cyan);
        ctx.fill_rect(
            f64::from(wp[0]) * sx - 2.0,
            f64::from(wp[2]) * sy - 2.0,
            5.0,
            5.0,
        );
    }

    // Player dot
    let px = f64::from(sim.player.position.x) * sx;
    let pz = f64::from(sim.player.position.z) * sy;
    ctx.set_fill_style_str("#000000");
    ctx.fill_rect(px - 3.5, pz - 3.5, 7.0, 7.0);
    ctx.set_fill_style_str(CORE_COLORS.gold);
    ctx.fill_rect(px - 2.5, pz - 2.5, 5.0, 5.0);
}

#[cfg(target_arch = "wasm32")]
fn voxel_2d_color(v: VoxelId, palette: &ThemePalette, gold_border: bool) -> &'static str {
    match v {
        VoxelId::Air => palette.bg,
        VoxelId::KnowledgeOre => "#7A7A84",
        VoxelId::InsightCrystal => "#2C303D",
        VoxelId::ChapterStone => palette.biomes[0],
        VoxelId::QuizChest => "#8A5C33",
        VoxelId::BeaconOfRecall => CORE_COLORS.diamond_cyan,
        VoxelId::RuneDoor => CORE_COLORS.amethyst,
        VoxelId::LoreBookshelf => "#7A4F2B",
        VoxelId::StoryCampfire => CORE_COLORS.copper,
        VoxelId::BorderBedrock => {
            if gold_border {
                CORE_COLORS.gold
            } else {
                "#181820"
            }
        }
        VoxelId::FormulaPlinth => CORE_COLORS.quartz,
        VoxelId::DiagramPainting => "#4E4E5E",
        VoxelId::GuardianShrine => CORE_COLORS.gold,
        VoxelId::GrassBlock => palette.biomes[1],
        VoxelId::DirtBlock => CORE_COLORS.dirt_brown,
        VoxelId::StoneBlock | VoxelId::Cobblestone => CORE_COLORS.stone_gray,
        VoxelId::DeepslateBlock => CORE_COLORS.deepslate,
        VoxelId::OakPlanks | VoxelId::OakLog => "#8A5C33",
        VoxelId::CraftingTable => "#A87442",
        VoxelId::SandstoneBlock => "#D8BC7A",
        VoxelId::CrystalGlass => CORE_COLORS.diamond_cyan,
        VoxelId::MossyStone => palette.biomes[0],
        VoxelId::CloudBlock => CORE_COLORS.quartz,
        VoxelId::OakLeaves => palette.biomes[0],
        VoxelId::LanternBlock | VoxelId::TorchBlock => CORE_COLORS.gold,
        VoxelId::GlowFlower => palette.accent,
    }
}
