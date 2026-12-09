//! Procedural 16x16 texture atlas, 10-stage break cracks, 8 colorblind pattern masks,
//! and 4 pickaxe tier sprites (`ADR-F03`, `docs/ASSET-MANIFEST.md`).
//! Zero external PNGs — every pixel is generated deterministically from `ChaCha20Rng` + tokens.

use crate::tokens::{parse_hex_rgba, ThemePalette, CORE_COLORS};
use emc_core::blocks::BlockKind;
use emc_core::{ToolTier, WorldTheme};
use rand_chacha::ChaCha20Rng;
use rand_core::{RngCore, SeedableRng};

pub const TEX_SIZE: usize = 16;
pub const TEX_PIXELS: usize = TEX_SIZE * TEX_SIZE;
pub const ATLAS_LAYERS: usize = 38;
pub const CB_PATTERN_LAYERS: usize = 8;
pub const CRACK_LAYERS: usize = 10;

/// Texture layer index inside the 2D Texture Array (`docs/ASSET-MANIFEST.md` §1.1–1.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TextureLayer {
    KnowledgeOre = 0,
    InsightCrystal = 1,
    ChapterStone = 2,
    QuizChest = 3,
    BeaconOfRecall = 4,
    RuneDoor = 5,
    LoreBookshelf = 6,
    StoryCampfire = 7,
    BorderBedrock = 8,
    FormulaPlinth = 9,
    DiagramPainting = 10,
    GuardianShrine = 11,
    GrassSide = 12,
    GrassTop = 13,
    Dirt = 14,
    Stone = 15,
    Deepslate = 16,
    OakPlanks = 17,
    Cobblestone = 18,
    Sandstone = 19,
    CrystalGlass = 20,
    MossyStone = 21,
    Cloud = 22,
    OakLog = 23,
    OakLeaves = 24,
    Lantern = 25,
    GlowFlower = 26,
    Torch = 27,
    Silver = 28,
    Gold = 29,
    Diamond = 30,
    Iron = 31,
    Amethyst = 32,
    Sign = 33,
    OakLogTop = 34,
    GoldBedrock = 35,
    CraftingTableTop = 36,
    CraftingTableSide = 37,
}

impl TextureLayer {
    pub const ALL: [Self; ATLAS_LAYERS] = [
        Self::KnowledgeOre,
        Self::InsightCrystal,
        Self::ChapterStone,
        Self::QuizChest,
        Self::BeaconOfRecall,
        Self::RuneDoor,
        Self::LoreBookshelf,
        Self::StoryCampfire,
        Self::BorderBedrock,
        Self::FormulaPlinth,
        Self::DiagramPainting,
        Self::GuardianShrine,
        Self::GrassSide,
        Self::GrassTop,
        Self::Dirt,
        Self::Stone,
        Self::Deepslate,
        Self::OakPlanks,
        Self::Cobblestone,
        Self::Sandstone,
        Self::CrystalGlass,
        Self::MossyStone,
        Self::Cloud,
        Self::OakLog,
        Self::OakLeaves,
        Self::Lantern,
        Self::GlowFlower,
        Self::Torch,
        Self::Silver,
        Self::Gold,
        Self::Diamond,
        Self::Iron,
        Self::Amethyst,
        Self::Sign,
        Self::OakLogTop,
        Self::GoldBedrock,
        Self::CraftingTableTop,
        Self::CraftingTableSide,
    ];

    pub const fn as_index(self) -> u8 {
        self as u8
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::KnowledgeOre => "ore",
            Self::InsightCrystal => "crystal",
            Self::ChapterStone => "chapter",
            Self::QuizChest => "chest",
            Self::BeaconOfRecall => "beacon",
            Self::RuneDoor => "rune",
            Self::LoreBookshelf => "shelf",
            Self::StoryCampfire => "campfire",
            Self::BorderBedrock => "bedrock",
            Self::FormulaPlinth => "plinth",
            Self::DiagramPainting => "painting",
            Self::GuardianShrine => "guardian",
            Self::GrassSide => "grass_side",
            Self::GrassTop => "grass_top",
            Self::Dirt => "dirt",
            Self::Stone => "stone",
            Self::Deepslate => "deepslate",
            Self::OakPlanks => "planks",
            Self::Cobblestone => "cobble",
            Self::Sandstone => "sandstone",
            Self::CrystalGlass => "crystal_glass",
            Self::MossyStone => "mossy_stone",
            Self::Cloud => "cloud",
            Self::OakLog => "oak_log",
            Self::OakLeaves => "oak_leaves",
            Self::Lantern => "lantern",
            Self::GlowFlower => "glow_flower",
            Self::Torch => "torch",
            Self::Silver => "silver",
            Self::Gold => "gold",
            Self::Diamond => "diamond",
            Self::Iron => "iron",
            Self::Amethyst => "amethyst",
            Self::Sign => "sign",
            Self::OakLogTop => "oak_log_top",
            Self::GoldBedrock => "gold_bedrock",
            Self::CraftingTableTop => "crafting_table_top",
            Self::CraftingTableSide => "crafting_table_side",
        }
    }

    pub fn from_block_kind(kind: BlockKind, face_dir: u8, guardian_gold_border: bool) -> Self {
        match kind {
            BlockKind::KnowledgeOre => Self::KnowledgeOre,
            BlockKind::InsightCrystal => Self::InsightCrystal,
            BlockKind::RuneDoor => Self::RuneDoor,
            BlockKind::QuizChest => Self::QuizChest,
            BlockKind::GlossaryPlinth => Self::FormulaPlinth,
            BlockKind::DiagramPainting => Self::DiagramPainting,
            BlockKind::CampfireSign => Self::StoryCampfire,
            BlockKind::BookshelfBlock => Self::LoreBookshelf,
            BlockKind::BeaconOfRecall => Self::BeaconOfRecall,
            BlockKind::GuardianShrine => Self::GuardianShrine,
            BlockKind::BedrockBorder => {
                if guardian_gold_border {
                    Self::GoldBedrock
                } else {
                    Self::BorderBedrock
                }
            }
            BlockKind::GrassBlock => match face_dir {
                2 => Self::GrassTop, // +Y
                3 => Self::Dirt,     // -Y
                _ => Self::GrassSide,
            },
            BlockKind::DirtBlock => Self::Dirt,
            BlockKind::StoneBlock => Self::Stone,
            BlockKind::DeepslateBlock => Self::Deepslate,
            BlockKind::OakPlanks => Self::OakPlanks,
            BlockKind::CraftingTable => match face_dir {
                2 => Self::CraftingTableTop,
                3 => Self::OakPlanks,
                _ => Self::CraftingTableSide,
            },
            BlockKind::Cobblestone => Self::Cobblestone,
            BlockKind::SandstoneBlock => Self::Sandstone,
            BlockKind::CrystalGlass => Self::CrystalGlass,
            BlockKind::MossyStone => Self::MossyStone,
            BlockKind::CloudBlock => Self::Cloud,
            BlockKind::OakLog => match face_dir {
                2 | 3 => Self::OakLogTop,
                _ => Self::OakLog,
            },
            BlockKind::OakLeaves => Self::OakLeaves,
            BlockKind::LanternBlock => Self::Lantern,
            BlockKind::GlowFlower => Self::GlowFlower,
            BlockKind::TorchBlock => Self::Torch,
        }
    }

    pub const fn cb_pattern_id(self) -> u8 {
        match self {
            Self::KnowledgeOre | Self::ChapterStone => 1,
            Self::InsightCrystal => 2,
            Self::RuneDoor => 3,
            Self::QuizChest => 4,
            Self::FormulaPlinth => 5,
            Self::DiagramPainting => 6,
            Self::BeaconOfRecall => 7,
            Self::GuardianShrine => 8,
            _ => 0,
        }
    }
}

/// Complete synthesized GPU-ready & 2D-ready procedural texture atlas.
#[derive(Clone, Debug)]
pub struct ProceduralAtlas {
    pub theme: WorldTheme,
    pub seed: u32,
    /// `ATLAS_LAYERS * 16 * 16 * 4` RGBA8 bytes.
    pub albedo_layers: Vec<u8>,
    /// `ATLAS_LAYERS * 16 * 16` R8 emissive intensity bytes (`0..=255`).
    pub emissive_layers: Vec<u8>,
    /// `CB_PATTERN_LAYERS * 16 * 16` R8 colorblind mask bytes.
    pub cb_pattern_layers: Vec<u8>,
    /// `CRACK_LAYERS * 16 * 16 * 4` RGBA8 crack overlay bytes (stages 1..=10).
    pub crack_layers: Vec<u8>,
}

impl ProceduralAtlas {
    pub fn build(theme: WorldTheme, seed: u32) -> Self {
        let palette = ThemePalette::for_theme(theme);
        let mut albedo_layers = Vec::with_capacity(ATLAS_LAYERS * TEX_PIXELS * 4);
        let mut emissive_layers = Vec::with_capacity(ATLAS_LAYERS * TEX_PIXELS);

        for layer in TextureLayer::ALL {
            let (rgba, emis) = synthesize_layer(layer, &palette, seed);
            for px in rgba {
                albedo_layers.extend_from_slice(&px);
            }
            emissive_layers.extend_from_slice(&emis);
        }

        let mut cb_pattern_layers = Vec::with_capacity(CB_PATTERN_LAYERS * TEX_PIXELS);
        for id in 1..=CB_PATTERN_LAYERS {
            cb_pattern_layers.extend_from_slice(&synthesize_cb_pattern(id as u8));
        }

        let mut crack_layers = Vec::with_capacity(CRACK_LAYERS * TEX_PIXELS * 4);
        for stage in 1..=CRACK_LAYERS {
            let rgba = synthesize_crack_stage(stage as u8, seed);
            for px in rgba {
                crack_layers.extend_from_slice(&px);
            }
        }

        Self {
            theme,
            seed,
            albedo_layers,
            emissive_layers,
            cb_pattern_layers,
            crack_layers,
        }
    }

    pub fn layer_rgba(&self, layer: TextureLayer) -> &[u8] {
        let idx = layer.as_index() as usize;
        let start = idx * TEX_PIXELS * 4;
        &self.albedo_layers[start..start + TEX_PIXELS * 4]
    }

    pub fn layer_emissive(&self, layer: TextureLayer) -> &[u8] {
        let idx = layer.as_index() as usize;
        let start = idx * TEX_PIXELS;
        &self.emissive_layers[start..start + TEX_PIXELS]
    }

    pub fn cb_pattern(&self, pattern_id: u8) -> Option<&[u8]> {
        if !(1..=8).contains(&pattern_id) {
            return None;
        }
        let idx = (pattern_id - 1) as usize;
        let start = idx * TEX_PIXELS;
        Some(&self.cb_pattern_layers[start..start + TEX_PIXELS])
    }

    pub fn crack_rgba(&self, stage: u8) -> Option<&[u8]> {
        if !(1..=10).contains(&stage) {
            return None;
        }
        let idx = (stage - 1) as usize;
        let start = idx * TEX_PIXELS * 4;
        Some(&self.crack_layers[start..start + TEX_PIXELS * 4])
    }

    /// Nearest-neighbor scaled RGBA buffer for crisp 2D Expedition Map tiles (`texture_scale` in `2..=8`).
    pub fn scaled_tile_rgba(&self, layer: TextureLayer, scale: u32, cb_enabled: bool) -> Vec<u8> {
        let s = scale.clamp(1, 8) as usize;
        let src = self.layer_rgba(layer);
        let cb_mask = if cb_enabled {
            self.cb_pattern(layer.cb_pattern_id())
        } else {
            None
        };
        let out_side = TEX_SIZE * s;
        let mut out = vec![0u8; out_side * out_side * 4];
        for y in 0..TEX_SIZE {
            for x in 0..TEX_SIZE {
                let mut px = [
                    src[(y * TEX_SIZE + x) * 4],
                    src[(y * TEX_SIZE + x) * 4 + 1],
                    src[(y * TEX_SIZE + x) * 4 + 2],
                    src[(y * TEX_SIZE + x) * 4 + 3],
                ];
                if let Some(mask) = cb_mask {
                    if mask[y * TEX_SIZE + x] > 128 {
                        // High-contrast accessible pattern overlay (FR-1102/1103)
                        let lum =
                            (u16::from(px[0]) * 3 + u16::from(px[1]) * 6 + u16::from(px[2])) / 10;
                        if lum > 120 {
                            px = [20, 20, 28, px[3]];
                        } else {
                            px = [245, 245, 252, px[3]];
                        }
                    }
                }
                for dy in 0..s {
                    for dx in 0..s {
                        let dst = ((y * s + dy) * out_side + (x * s + dx)) * 4;
                        out[dst..dst + 4].copy_from_slice(&px);
                    }
                }
            }
        }
        out
    }

    /// Emits a pure-geometry run-length-merged SVG for crisp DOM icons & `resvg` PNG exports.
    pub fn block_svg_markup(
        &self,
        layer: TextureLayer,
        cb_enabled: bool,
        crack_stage: u8,
        emissive_pulse: bool,
    ) -> String {
        let src = self.layer_rgba(layer);
        let emis = self.layer_emissive(layer);
        let cb_mask = if cb_enabled {
            self.cb_pattern(layer.cb_pattern_id())
        } else {
            None
        };

        let mut base_rects = String::new();
        let mut emis_rects = String::new();

        for y in 0..TEX_SIZE {
            let mut x = 0;
            while x < TEX_SIZE {
                let off = (y * TEX_SIZE + x) * 4;
                let px = [src[off], src[off + 1], src[off + 2], src[off + 3]];
                let em = emis[y * TEX_SIZE + x] > 0;
                if px[3] == 0 {
                    x += 1;
                    continue;
                }
                let mut end = x + 1;
                while end < TEX_SIZE {
                    let o2 = (y * TEX_SIZE + end) * 4;
                    let px2 = [src[o2], src[o2 + 1], src[o2 + 2], src[o2 + 3]];
                    let em2 = emis[y * TEX_SIZE + end] > 0;
                    if px2 == px && em2 == em {
                        end += 1;
                    } else {
                        break;
                    }
                }
                let w = end - x;
                let fill = if px[3] < 255 {
                    format!(
                        "rgba({},{},{},{:.2})",
                        px[0],
                        px[1],
                        px[2],
                        f32::from(px[3]) / 255.0
                    )
                } else {
                    format!("#{:02X}{:02X}{:02X}", px[0], px[1], px[2])
                };
                let rect =
                    format!(r#"<rect x="{x}" y="{y}" width="{w}" height="1" fill="{fill}"/>"#);
                if em {
                    emis_rects.push_str(&rect);
                } else {
                    base_rects.push_str(&rect);
                }
                x = end;
            }
        }

        let mut cb_rects = String::new();
        if let Some(mask) = cb_mask {
            for y in 0..TEX_SIZE {
                for x in 0..TEX_SIZE {
                    if mask[y * TEX_SIZE + x] > 128 {
                        cb_rects.push_str(&format!(
                            r#"<rect x="{x}" y="{y}" width="1" height="1" fill="rgba(0,0,0,0.68)"/>"#
                        ));
                    }
                }
            }
        }

        let mut crack_rects = String::new();
        if let Some(crack) = self.crack_rgba(crack_stage) {
            for y in 0..TEX_SIZE {
                for x in 0..TEX_SIZE {
                    let off = (y * TEX_SIZE + x) * 4;
                    if crack[off + 3] > 0 {
                        let a = f32::from(crack[off + 3]) / 255.0;
                        crack_rects.push_str(&format!(
                            r#"<rect x="{x}" y="{y}" width="1" height="1" fill="rgba(0,0,0,{a:.2})"/>"#
                        ));
                    }
                }
            }
        }

        let emis_cls = if emissive_pulse {
            r#" class="mc-emis""#
        } else {
            ""
        };
        let emis_group = if emis_rects.is_empty() {
            String::new()
        } else {
            format!(r#"<g{emis_cls}>{emis_rects}</g>"#)
        };

        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" shape-rendering="crispEdges">{base_rects}{emis_group}{cb_rects}{crack_rects}</svg>"#
        )
    }
}

/// Pure-geometry 16x16 pickaxe sprite SVG matching `ERP.html` lines 596–603.
pub fn pickaxe_svg_markup(tier: ToolTier) -> String {
    let head_hex = match tier {
        ToolTier::Wooden => CORE_COLORS.dirt_brown,
        ToolTier::Stone => CORE_COLORS.stone_gray,
        ToolTier::Iron => "#D8D8D8",
        ToolTier::Diamond => CORE_COLORS.diamond_cyan,
    };
    let head_rgba = parse_hex_rgba(head_hex);
    let hi = shade_rgba(head_rgba, 0.18);
    let hi_hex = format!("#{:02X}{:02X}{:02X}", hi[0], hi[1], hi[2]);

    let mut rects = String::new();
    let handle = [(6, 10), (7, 9), (8, 8), (9, 7), (5, 11), (4, 12), (3, 13)];
    for (x, y) in handle {
        rects.push_str(&format!(
            r##"<rect x="{x}" y="{y}" width="1" height="1" fill="#8A5C33"/>"##
        ));
    }
    let head = [
        (6, 3),
        (7, 3),
        (8, 3),
        (9, 3),
        (10, 4),
        (11, 5),
        (5, 4),
        (4, 5),
        (7, 4),
        (8, 4),
        (9, 4),
        (10, 5),
        (6, 4),
        (5, 5),
    ];
    for (x, y) in head {
        rects.push_str(&format!(
            r#"<rect x="{x}" y="{y}" width="1" height="1" fill="{head_hex}"/>"#
        ));
    }
    rects.push_str(&format!(
        r#"<rect x="7" y="3" width="2" height="1" fill="{hi_hex}"/>"#
    ));
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" shape-rendering="crispEdges">{rects}</svg>"#
    )
}

/// Deterministic RNG float in `[0.0, 1.0)`.
fn rng_f32(rng: &mut ChaCha20Rng) -> f32 {
    (rng.next_u32() as f32) / (u32::MAX as f32)
}

fn shade_rgba(base: [u8; 4], delta: f32) -> [u8; 4] {
    let adj = |c: u8| -> u8 { ((f32::from(c)) + delta * 255.0).round().clamp(0.0, 255.0) as u8 };
    [adj(base[0]), adj(base[1]), adj(base[2]), base[3]]
}

fn noise_grid(rng: &mut ChaCha20Rng, hex: &str, vary: f32) -> [[u8; 4]; TEX_PIXELS] {
    let base = parse_hex_rgba(hex);
    let mut grid = [[0u8; 4]; TEX_PIXELS];
    for px in &mut grid {
        let d = (rng_f32(rng) - 0.5) * vary;
        *px = shade_rgba(base, d);
    }
    grid
}

fn set_px(grid: &mut [[u8; 4]; TEX_PIXELS], x: usize, y: usize, color: [u8; 4]) {
    if x < TEX_SIZE && y < TEX_SIZE {
        grid[y * TEX_SIZE + x] = color;
    }
}

fn set_em(emis: &mut [u8; TEX_PIXELS], x: usize, y: usize, val: u8) {
    if x < TEX_SIZE && y < TEX_SIZE {
        emis[y * TEX_SIZE + x] = val;
    }
}

fn synthesize_layer(
    layer: TextureLayer,
    palette: &ThemePalette,
    seed: u32,
) -> ([[u8; 4]; TEX_PIXELS], [u8; TEX_PIXELS]) {
    let salt = (layer.as_index() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ u64::from(seed);
    let mut rng = ChaCha20Rng::seed_from_u64(salt);
    let mut emis = [0u8; TEX_PIXELS];
    let acc = parse_hex_rgba(palette.accent);
    let acc2 = parse_hex_rgba(palette.accent2);

    let mut g = match layer {
        TextureLayer::KnowledgeOre => {
            let mut g = noise_grid(&mut rng, CORE_COLORS.stone_gray, 0.10);
            let pts = [
                (3, 4),
                (4, 4),
                (4, 5),
                (5, 5),
                (10, 3),
                (11, 3),
                (11, 4),
                (6, 10),
                (7, 10),
                (7, 11),
                (8, 11),
                (12, 11),
                (12, 12),
                (13, 12),
                (3, 12),
                (4, 13),
            ];
            for (x, y) in pts {
                set_px(&mut g, x, y, acc);
                set_em(&mut emis, x, y, 255);
                if rng_f32(&mut rng) > 0.5 && x + 1 < 16 {
                    set_px(&mut g, x + 1, y, shade_rgba(acc, 0.14));
                    set_em(&mut emis, x + 1, y, 255);
                }
            }
            g
        }
        TextureLayer::InsightCrystal => {
            let mut g = noise_grid(&mut rng, "#33333D", 0.08);
            let cl = [
                (4, 9),
                (5, 8),
                (5, 9),
                (5, 10),
                (6, 9),
                (10, 5),
                (11, 4),
                (11, 5),
                (11, 6),
                (12, 5),
                (9, 12),
                (10, 12),
                (10, 13),
            ];
            for (x, y) in cl {
                set_px(&mut g, x, y, acc2);
                set_em(&mut emis, x, y, 255);
            }
            set_px(&mut g, 5, 8, [255, 255, 255, 255]);
            set_em(&mut emis, 5, 8, 255);
            set_px(&mut g, 11, 4, [255, 255, 255, 255]);
            set_em(&mut emis, 11, 4, 255);
            g
        }
        TextureLayer::ChapterStone => {
            let b0 = palette.biomes[0];
            let base = parse_hex_rgba(b0);
            let mut g = noise_grid(&mut rng, b0, 0.07);
            let mortar = shade_rgba(base, -0.16);
            for y in (0..16).step_by(4) {
                for x in 0..16 {
                    set_px(&mut g, x, y, mortar);
                }
            }
            for y in 0..16 {
                let start = if y % 8 < 4 { 0 } else { 8 };
                for x in (start..16).step_by(8) {
                    set_px(&mut g, x, y, mortar);
                }
            }
            let sigil = shade_rgba(base, 0.20);
            for x in 5..11 {
                set_px(&mut g, x, 7, sigil);
            }
            g
        }
        TextureLayer::QuizChest => {
            let mut g = noise_grid(&mut rng, "#8A5C33", 0.06);
            let rim = parse_hex_rgba("#4A2E17");
            let seam = parse_hex_rgba("#5E3B1F");
            let gold = parse_hex_rgba(CORE_COLORS.gold);
            let keyhole = parse_hex_rgba("#3A2A00");
            for x in 0..16 {
                set_px(&mut g, x, 0, rim);
                set_px(&mut g, x, 15, rim);
                set_px(&mut g, x, 5, rim);
                set_px(&mut g, x, 6, seam);
            }
            for y in 0..16 {
                set_px(&mut g, 0, y, rim);
                set_px(&mut g, 15, y, rim);
            }
            for y in 5..9 {
                for x in 7..9 {
                    set_px(&mut g, x, y, gold);
                    set_em(&mut emis, x, y, 76);
                }
            }
            set_px(&mut g, 7, 7, keyhole);
            set_px(&mut g, 7, 10, gold);
            set_px(&mut g, 8, 10, gold);
            set_em(&mut emis, 7, 10, 76);
            set_em(&mut emis, 8, 10, 76);
            g
        }
        TextureLayer::BeaconOfRecall => {
            let mut g = noise_grid(&mut rng, "#2E2E38", 0.05);
            let gold = parse_hex_rgba(CORE_COLORS.gold);
            let gold_d = shade_rgba(gold, -0.15);
            let pillar = parse_hex_rgba("#4A4A56");
            for y in 1..13 {
                for x in 6..10 {
                    let c = if y < 7 { [255, 255, 255, 255] } else { acc2 };
                    set_px(&mut g, x, y, c);
                    set_em(&mut emis, x, y, 255);
                }
            }
            for x in 2..14 {
                set_px(&mut g, x, 13, gold);
                set_px(&mut g, x, 14, gold_d);
            }
            for y in 2..13 {
                set_px(&mut g, 2, y, pillar);
                set_px(&mut g, 13, y, pillar);
            }
            g
        }
        TextureLayer::RuneDoor => {
            let mut g = noise_grid(&mut rng, "#5A5A66", 0.07);
            let border = parse_hex_rgba("#2A2A33");
            let am = parse_hex_rgba(CORE_COLORS.amethyst);
            for i in 0..16 {
                set_px(&mut g, i, 0, border);
                set_px(&mut g, i, 15, border);
                set_px(&mut g, 0, i, border);
                set_px(&mut g, 15, i, border);
            }
            let glyphs = [
                (4, 4),
                (5, 4),
                (6, 4),
                (5, 5),
                (5, 6),
                (9, 8),
                (10, 8),
                (11, 8),
                (10, 9),
                (10, 10),
                (4, 10),
                (5, 11),
                (6, 10),
            ];
            for (x, y) in glyphs {
                set_px(&mut g, x, y, am);
                set_em(&mut emis, x, y, 255);
            }
            g
        }
        TextureLayer::LoreBookshelf => {
            let mut g = noise_grid(&mut rng, "#8A5C33", 0.05);
            let div = parse_hex_rgba("#5E3B1F");
            for y in [0, 7, 8, 15] {
                for x in 0..16 {
                    set_px(&mut g, x, y, div);
                }
            }
            let palette_books = [
                parse_hex_rgba(CORE_COLORS.redstone_red),
                parse_hex_rgba(CORE_COLORS.lapis),
                parse_hex_rgba(CORE_COLORS.grass_green),
                parse_hex_rgba(CORE_COLORS.gold),
                parse_hex_rgba(CORE_COLORS.amethyst),
                parse_hex_rgba(CORE_COLORS.copper),
            ];
            for shelf in 0..2 {
                let mut x = 1usize;
                while x < 15 {
                    let w = 1 + (rng.next_u32() % 2) as usize;
                    let col = palette_books[(rng.next_u32() as usize) % palette_books.len()];
                    for k in 0..w {
                        if x + k < 15 {
                            for y in (shelf * 8 + 1)..(shelf * 8 + 7) {
                                set_px(&mut g, x + k, y, col);
                            }
                        }
                    }
                    x += w + 1;
                }
            }
            g
        }
        TextureLayer::StoryCampfire => {
            let mut g = noise_grid(&mut rng, "#3A3A44", 0.05);
            let log1 = parse_hex_rgba("#6B4A2A");
            let log2 = parse_hex_rgba("#5A3D22");
            for x in 1..15 {
                set_px(&mut g, x, 12, log1);
                set_px(&mut g, x, 13, log2);
                set_px(&mut g, x, 14, log1);
            }
            let gold = parse_hex_rgba(CORE_COLORS.gold);
            let cop = parse_hex_rgba(CORE_COLORS.copper);
            let flame = [
                (7, 6),
                (8, 6),
                (6, 7),
                (7, 7),
                (8, 7),
                (9, 7),
                (6, 8),
                (7, 8),
                (8, 8),
                (9, 8),
                (7, 9),
                (8, 9),
                (6, 10),
                (9, 10),
                (7, 10),
                (8, 10),
                (8, 5),
            ];
            for (x, y) in flame {
                set_px(&mut g, x, y, if y < 7 { gold } else { cop });
                set_em(&mut emis, x, y, 255);
            }
            set_px(&mut g, 7, 8, parse_hex_rgba("#FFF3C4"));
            set_em(&mut emis, 7, 8, 255);
            g
        }
        TextureLayer::BorderBedrock => {
            let mut g = noise_grid(&mut rng, "#26262E", 0.22);
            let dark = parse_hex_rgba("#0E0E14");
            let mid = parse_hex_rgba("#4A4A56");
            for _ in 0..26 {
                let x = (rng.next_u32() % 16) as usize;
                let y = (rng.next_u32() % 16) as usize;
                set_px(
                    &mut g,
                    x,
                    y,
                    if rng_f32(&mut rng) > 0.5 { dark } else { mid },
                );
            }
            g
        }
        TextureLayer::GoldBedrock => {
            let mut g = noise_grid(&mut rng, "#4B3B14", 0.16);
            let gold = parse_hex_rgba(CORE_COLORS.gold);
            let hi = parse_hex_rgba("#FFF3C4");
            for _ in 0..34 {
                let x = (rng.next_u32() % 16) as usize;
                let y = (rng.next_u32() % 16) as usize;
                let c = if rng_f32(&mut rng) > 0.3 { gold } else { hi };
                set_px(&mut g, x, y, c);
                set_em(&mut emis, x, y, 180);
            }
            g
        }
        TextureLayer::FormulaPlinth => {
            let mut g = noise_grid(&mut rng, CORE_COLORS.quartz, 0.05);
            let cap = parse_hex_rgba(CORE_COLORS.deepslate);
            let sym = parse_hex_rgba(CORE_COLORS.diamond_cyan);
            for y in 0..3 {
                for x in 0..16 {
                    set_px(&mut g, x, y, cap);
                }
            }
            for x in 3..13 {
                if x % 2 == 1 {
                    set_px(&mut g, x, 6, sym);
                    set_px(&mut g, x, 8, sym);
                    set_em(&mut emis, x, 6, 215);
                    set_em(&mut emis, x, 8, 215);
                }
                set_px(&mut g, x, 7, sym);
                set_em(&mut emis, x, 7, 215);
            }
            g
        }
        TextureLayer::DiagramPainting => {
            let mut g = noise_grid(&mut rng, CORE_COLORS.deepslate, 0.04);
            let frame = parse_hex_rgba("#6B4A2A");
            let cyan = parse_hex_rgba(CORE_COLORS.diamond_cyan);
            let gold = parse_hex_rgba(CORE_COLORS.gold);
            for i in 0..16 {
                set_px(&mut g, i, 0, frame);
                set_px(&mut g, i, 15, frame);
                set_px(&mut g, 0, i, frame);
                set_px(&mut g, 15, i, frame);
            }
            for (x, y) in [
                (3, 4),
                (4, 4),
                (3, 5),
                (4, 5),
                (11, 10),
                (12, 10),
                (11, 11),
                (12, 11),
            ] {
                set_px(&mut g, x, y, gold);
            }
            for i in 5..11 {
                set_px(&mut g, i, i, cyan);
            }
            g
        }
        TextureLayer::GuardianShrine => {
            let mut g = noise_grid(&mut rng, CORE_COLORS.deepslate, 0.06);
            let gold = parse_hex_rgba(CORE_COLORS.gold);
            let cyan = parse_hex_rgba(CORE_COLORS.diamond_cyan);
            for i in 0..16 {
                set_px(&mut g, i, 0, gold);
                set_px(&mut g, i, 15, gold);
                set_px(&mut g, 0, i, gold);
                set_px(&mut g, 15, i, gold);
            }
            for (x, y) in [
                (4, 5),
                (5, 5),
                (4, 6),
                (5, 6),
                (10, 5),
                (11, 5),
                (10, 6),
                (11, 6),
            ] {
                set_px(&mut g, x, y, cyan);
                set_em(&mut emis, x, y, 255);
            }
            for x in 5..11 {
                set_px(&mut g, x, 11, gold);
            }
            g
        }
        TextureLayer::GrassSide => {
            let mut g = noise_grid(&mut rng, CORE_COLORS.dirt_brown, 0.10);
            let grass = parse_hex_rgba(palette.biomes[1]);
            for y in 0..4 {
                for x in 0..16 {
                    set_px(
                        &mut g,
                        x,
                        y,
                        shade_rgba(grass, (rng_f32(&mut rng) - 0.5) * 0.14),
                    );
                }
            }
            for x in 0..16 {
                if rng_f32(&mut rng) > 0.45 {
                    set_px(&mut g, x, 4, shade_rgba(grass, -0.08));
                }
                if rng_f32(&mut rng) > 0.75 {
                    set_px(&mut g, x, 5, shade_rgba(grass, -0.12));
                }
            }
            g
        }
        TextureLayer::GrassTop => {
            let mut g = noise_grid(&mut rng, palette.biomes[1], 0.12);
            let hi = shade_rgba(parse_hex_rgba(palette.biomes[1]), 0.14);
            for _ in 0..10 {
                let x = (rng.next_u32() % 15) as usize;
                let y = (rng.next_u32() % 15) as usize;
                set_px(&mut g, x, y, hi);
                set_px(&mut g, x + 1, y, hi);
            }
            g
        }
        TextureLayer::Dirt => noise_grid(&mut rng, CORE_COLORS.dirt_brown, 0.13),
        TextureLayer::Stone => noise_grid(&mut rng, CORE_COLORS.stone_gray, 0.10),
        TextureLayer::Deepslate => {
            let mut g = noise_grid(&mut rng, "#3A3A44", 0.09);
            for y in (0..16).step_by(3) {
                for x in 0..16 {
                    let cur = g[y * 16 + x];
                    set_px(&mut g, x, y, shade_rgba(cur, -0.05));
                }
            }
            g
        }
        TextureLayer::OakPlanks => {
            let mut g = noise_grid(&mut rng, "#9B6A3C", 0.05);
            let seam = parse_hex_rgba("#6B4A2A");
            for y in (0..16).step_by(4) {
                for x in 0..16 {
                    set_px(&mut g, x, y, seam);
                }
            }
            g
        }
        TextureLayer::Cobblestone => {
            let mut g = noise_grid(&mut rng, CORE_COLORS.stone_gray, 0.12);
            let seam = parse_hex_rgba("#5E5E5E");
            for y in (0..16).step_by(4) {
                for x in 0..16 {
                    set_px(&mut g, x, y, seam);
                }
            }
            for y in 0..16 {
                let off = if (y / 4) % 2 == 0 { 0 } else { 2 };
                for x in (off..16).step_by(4) {
                    set_px(&mut g, x, y, seam);
                }
            }
            g
        }
        TextureLayer::Sandstone => {
            let mut g = noise_grid(&mut rng, "#D8BC7A", 0.06);
            let band = parse_hex_rgba("#B08A46");
            for y in [3, 8, 13] {
                for x in 0..16 {
                    set_px(&mut g, x, y, band);
                }
            }
            g
        }
        TextureLayer::CrystalGlass => {
            let mut g = [[74, 237, 217, 115]; TEX_PIXELS];
            let rim = [190, 255, 248, 220];
            for i in 0..16 {
                set_px(&mut g, i, 0, rim);
                set_px(&mut g, i, 15, rim);
                set_px(&mut g, 0, i, rim);
                set_px(&mut g, 15, i, rim);
            }
            for i in 3..7 {
                set_px(&mut g, i, 9 - i, [255, 255, 255, 230]);
            }
            g
        }
        TextureLayer::MossyStone => {
            let mut g = noise_grid(&mut rng, CORE_COLORS.stone_gray, 0.12);
            let moss = parse_hex_rgba("#4E9A32");
            for y in 8..16 {
                for x in 0..16 {
                    if rng_f32(&mut rng) > 0.52 {
                        set_px(
                            &mut g,
                            x,
                            y,
                            shade_rgba(moss, (rng_f32(&mut rng) - 0.5) * 0.1),
                        );
                    }
                }
            }
            g
        }
        TextureLayer::Cloud => {
            let mut g = noise_grid(&mut rng, CORE_COLORS.quartz, 0.04);
            let shade_b = parse_hex_rgba("#C8C4B8");
            for y in 12..16 {
                for x in 0..16 {
                    set_px(&mut g, x, y, shade_b);
                }
            }
            g
        }
        TextureLayer::OakLog => {
            let mut g = noise_grid(&mut rng, "#6B4A2A", 0.08);
            let ridge = parse_hex_rgba("#4E341C");
            for x in [2, 6, 10, 14] {
                for y in 0..16 {
                    if rng_f32(&mut rng) > 0.25 {
                        set_px(&mut g, x, y, ridge);
                    }
                }
            }
            g
        }
        TextureLayer::OakLogTop => {
            let mut g = noise_grid(&mut rng, "#B98A4E", 0.06);
            let bark = parse_hex_rgba("#5B3D1F");
            for i in 0..16 {
                set_px(&mut g, i, 0, bark);
                set_px(&mut g, i, 15, bark);
                set_px(&mut g, 0, i, bark);
                set_px(&mut g, 15, i, bark);
            }
            for i in 4..12 {
                set_px(&mut g, i, 4, bark);
                set_px(&mut g, i, 11, bark);
                set_px(&mut g, 4, i, bark);
                set_px(&mut g, 11, i, bark);
            }
            g
        }
        TextureLayer::OakLeaves => {
            let mut g = noise_grid(&mut rng, palette.biomes[0], 0.14);
            let light = parse_hex_rgba(palette.biomes[1]);
            for y in 0..16 {
                for x in 0..16 {
                    let roll = rng_f32(&mut rng);
                    if roll < 0.22 {
                        set_px(&mut g, x, y, [0, 0, 0, 0]);
                    } else if roll > 0.65 {
                        set_px(&mut g, x, y, light);
                    }
                }
            }
            g
        }
        TextureLayer::Lantern => {
            let mut g = noise_grid(&mut rng, "#3A3A44", 0.05);
            let gold = parse_hex_rgba(CORE_COLORS.gold);
            let core = parse_hex_rgba("#FFF3C4");
            for y in 4..13 {
                for x in 4..12 {
                    let c = if (6..10).contains(&x) && (6..11).contains(&y) {
                        core
                    } else {
                        gold
                    };
                    set_px(&mut g, x, y, c);
                    set_em(&mut emis, x, y, 255);
                }
            }
            g
        }
        TextureLayer::GlowFlower => {
            let mut g = [[0, 0, 0, 0]; TEX_PIXELS];
            let stem = parse_hex_rgba(CORE_COLORS.grass_green);
            for y in 7..16 {
                set_px(&mut g, 7, y, stem);
                set_px(&mut g, 8, y, stem);
            }
            for (x, y) in [
                (6, 4),
                (7, 4),
                (8, 4),
                (9, 4),
                (5, 5),
                (6, 5),
                (9, 5),
                (10, 5),
                (6, 6),
                (7, 6),
                (8, 6),
                (9, 6),
            ] {
                set_px(&mut g, x, y, acc);
                set_em(&mut emis, x, y, 204);
            }
            set_px(&mut g, 7, 5, acc2);
            set_px(&mut g, 8, 5, acc2);
            set_em(&mut emis, 7, 5, 255);
            set_em(&mut emis, 8, 5, 255);
            g
        }
        TextureLayer::Torch => {
            let mut g = [[0, 0, 0, 0]; TEX_PIXELS];
            let stick = parse_hex_rgba("#8A5C33");
            let gold = parse_hex_rgba(CORE_COLORS.gold);
            let cop = parse_hex_rgba(CORE_COLORS.copper);
            for y in 7..16 {
                set_px(&mut g, 7, y, stick);
                set_px(&mut g, 8, y, stick);
            }
            for (x, y) in [(7, 5), (8, 5), (7, 6), (8, 6)] {
                set_px(&mut g, x, y, gold);
                set_em(&mut emis, x, y, 255);
            }
            set_px(&mut g, 7, 4, cop);
            set_px(&mut g, 8, 4, cop);
            set_em(&mut emis, 7, 4, 255);
            set_em(&mut emis, 8, 4, 255);
            g
        }
        TextureLayer::Silver => noise_grid(&mut rng, CORE_COLORS.ui_silver, 0.05),
        TextureLayer::Gold => noise_grid(&mut rng, CORE_COLORS.gold, 0.07),
        TextureLayer::Diamond => noise_grid(&mut rng, CORE_COLORS.diamond_cyan, 0.07),
        TextureLayer::Iron => noise_grid(&mut rng, "#D8D8D8", 0.06),
        TextureLayer::Amethyst => noise_grid(&mut rng, CORE_COLORS.amethyst, 0.08),
        TextureLayer::Sign => {
            let mut g = noise_grid(&mut rng, "#B08048", 0.04);
            let trim = parse_hex_rgba("#6B4A2A");
            for x in 0..16 {
                set_px(&mut g, x, 0, trim);
                set_px(&mut g, x, 15, trim);
            }
            g
        }
        TextureLayer::CraftingTableTop => {
            // Classic Minecraft Crafting Table top: dark oak border + warm tabletop + 3x3 dark grid lines
            let mut g = noise_grid(&mut rng, "#C8955A", 0.05);
            let border = parse_hex_rgba("#6E4422");
            let grid_line = parse_hex_rgba("#4A2C14");
            let corner_pin = parse_hex_rgba("#3B2210");
            for i in 0..16 {
                set_px(&mut g, i, 0, border);
                set_px(&mut g, i, 1, border);
                set_px(&mut g, i, 14, border);
                set_px(&mut g, i, 15, border);
                set_px(&mut g, 0, i, border);
                set_px(&mut g, 1, i, border);
                set_px(&mut g, 14, i, border);
                set_px(&mut g, 15, i, border);
            }
            // Inner 3x3 crafting grid divisions at coordinates 5 and 10
            for i in 2..14 {
                set_px(&mut g, i, 5, grid_line);
                set_px(&mut g, i, 10, grid_line);
                set_px(&mut g, 5, i, grid_line);
                set_px(&mut g, 10, i, grid_line);
            }
            // Corner pegs
            for (x, y) in [(1, 1), (14, 1), (1, 14), (14, 14)] {
                set_px(&mut g, x, y, corner_pin);
            }
            g
        }
        TextureLayer::CraftingTableSide => {
            // Oak workbench side with dark tabletop lip + pixel-art hanging saw and hammer
            let mut g = noise_grid(&mut rng, "#9B6A3C", 0.05);
            let seam = parse_hex_rgba("#6B4A2A");
            let rim = parse_hex_rgba("#5C371B");
            let metal = parse_hex_rgba("#C8CCD4");
            let metal_dark = parse_hex_rgba("#767A84");
            let handle = parse_hex_rgba("#4A2C14");
            for y in (0..16).step_by(4) {
                for x in 0..16 {
                    set_px(&mut g, x, y, seam);
                }
            }
            // Top dark bench overhang lip
            for y in 0..3 {
                for x in 0..16 {
                    set_px(&mut g, x, y, rim);
                }
            }
            // Hanging saw on left (x=3..6, y=5..13)
            for x in 3..6 {
                set_px(&mut g, x, 5, handle);
            }
            for y in 6..13 {
                set_px(&mut g, 4, y, metal);
                set_px(&mut g, 5, y, if y % 2 == 0 { metal_dark } else { metal });
            }
            // Hanging hammer on right (x=10..13, y=5..13)
            for x in 9..14 {
                set_px(&mut g, x, 6, metal_dark);
                set_px(&mut g, x, 7, metal);
            }
            for y in 8..13 {
                set_px(&mut g, 11, y, handle);
            }
            g
        }
    };

    // Subtle crispness pass: clamp opaque pixels alpha to 255 except glass/cutouts
    if !matches!(
        layer,
        TextureLayer::CrystalGlass
            | TextureLayer::OakLeaves
            | TextureLayer::GlowFlower
            | TextureLayer::Torch
    ) {
        for px in &mut g {
            px[3] = 255;
        }
    }

    (g, emis)
}

/// 8 high-contrast monochrome colorblind pattern families (`FR-1102/1103`).
pub fn synthesize_cb_pattern(pattern_id: u8) -> [u8; TEX_PIXELS] {
    let mut mask = [0u8; TEX_PIXELS];
    for y in 0..TEX_SIZE {
        for x in 0..TEX_SIZE {
            let on = match pattern_id {
                1 => (x + y).is_multiple_of(5),             // Diagonal stripes
                2 => x % 4 == 1 && y % 4 == 1,              // Dot grid
                3 => (x.abs_diff(8) + y).is_multiple_of(5), // Chevrons
                4 => {
                    let dx = x.abs_diff(7).max(y.abs_diff(7));
                    dx == 2 || dx == 5 || dx == 7
                } // Concentric squares
                5 => (x + y).is_multiple_of(6) || (x + 16 - y).is_multiple_of(6), // Crosshatch
                6 => (y % 5) >= (x % 5) && (x % 5) < 3,     // Pixel triangles
                7 => (y + ((x / 2) % 2)).is_multiple_of(4), // Stepped horizontal waves
                8 => {
                    (x % 6 == 2 && (y % 6 == 1 || y % 6 == 2 || y % 6 == 3))
                        || (y % 6 == 2 && (x % 6 == 1 || x % 6 == 2 || x % 6 == 3))
                } // Plus grid
                _ => false,
            };
            mask[y * TEX_SIZE + x] = if on { 255 } else { 0 };
        }
    }
    mask
}

/// 10 progressive break-crack stages (`FR-405`).
pub fn synthesize_crack_stage(stage: u8, seed: u32) -> [[u8; 4]; TEX_PIXELS] {
    let mut g = [[0u8; 4]; TEX_PIXELS];
    let clamped = stage.clamp(1, 10);
    let alpha = ((0.35 + f32::from(clamped) * 0.055) * 255.0).min(235.0) as u8;
    let mut rng = ChaCha20Rng::seed_from_u64(u64::from(seed) ^ 0xC4AC_0000);
    let rays = 4 + (clamped as usize / 2);
    let max_len = (clamped as usize + 1).min(8);

    for r_idx in 0..rays {
        let angle =
            (r_idx as f32) * std::f32::consts::TAU / (rays as f32) + rng_f32(&mut rng) * 0.4;
        let mut x = 7.5f32;
        let mut y = 7.5f32;
        for step in 0..max_len {
            let jitter = (rng_f32(&mut rng) - 0.5) * 0.6;
            x += (angle + jitter).cos();
            y += (angle + jitter).sin();
            let ix = x.round().clamp(0.0, 15.0) as usize;
            let iy = y.round().clamp(0.0, 15.0) as usize;
            g[iy * TEX_SIZE + ix] = [0, 0, 0, alpha];
            if clamped >= 6 && step > 1 && ix + 1 < 16 {
                g[iy * TEX_SIZE + ix + 1] = [0, 0, 0, alpha / 2];
            }
        }
    }
    g[7 * TEX_SIZE + 7] = [0, 0, 0, alpha];
    g[8 * TEX_SIZE + 8] = [0, 0, 0, alpha];
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_procedural_atlas_builds_all_layers_deterministically() {
        let a1 = ProceduralAtlas::build(WorldTheme::ClassicOverworld, 0x9F27_C0DE);
        let a2 = ProceduralAtlas::build(WorldTheme::ClassicOverworld, 0x9F27_C0DE);
        assert_eq!(a1.albedo_layers, a2.albedo_layers);
        assert_eq!(a1.emissive_layers, a2.emissive_layers);
        assert_eq!(a1.cb_pattern_layers.len(), CB_PATTERN_LAYERS * TEX_PIXELS);
        assert_eq!(a1.crack_layers.len(), CRACK_LAYERS * TEX_PIXELS * 4);
    }

    #[test]
    fn test_all_9_prd_blocks_have_distinct_textures_and_svg() {
        let atlas = ProceduralAtlas::build(WorldTheme::ClassicOverworld, 0x9F27_C0DE);
        let prd_layers = [
            TextureLayer::KnowledgeOre,
            TextureLayer::InsightCrystal,
            TextureLayer::ChapterStone,
            TextureLayer::QuizChest,
            TextureLayer::BeaconOfRecall,
            TextureLayer::RuneDoor,
            TextureLayer::LoreBookshelf,
            TextureLayer::StoryCampfire,
            TextureLayer::BorderBedrock,
        ];
        for i in 0..prd_layers.len() {
            let svg = atlas.block_svg_markup(prd_layers[i], true, 5, true);
            assert!(svg.starts_with("<svg "));
            assert!(svg.contains("<rect "));
            for j in (i + 1)..prd_layers.len() {
                assert_ne!(
                    atlas.layer_rgba(prd_layers[i]),
                    atlas.layer_rgba(prd_layers[j]),
                    "Layers {:?} and {:?} must have distinct textures",
                    prd_layers[i],
                    prd_layers[j]
                );
            }
        }
    }

    #[test]
    fn test_pickaxe_svg_tiers_differ() {
        let w = pickaxe_svg_markup(ToolTier::Wooden);
        let d = pickaxe_svg_markup(ToolTier::Diamond);
        assert!(w.contains("#9B6A3C"));
        assert!(d.contains("#4AEDD9"));
        assert_ne!(w, d);
    }
}
