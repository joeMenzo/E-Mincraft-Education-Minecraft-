//! Client chunk storage, RLE decoding (`lx -> lz -> y`), `WorldManifest` overlay pass,
//! and 18x18x64 halo slab extraction for off-thread greedy meshing (`ADR-F02`).

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use emc_core::blocks::BlockKind;
use emc_core::schemas::{
    ChunkPayload, CurriculumBlockType, Placement, PlayerProgressDto, RegionDetailDto,
    StructurePlacementType, WorldManifest,
};
use emc_core::world_math::{CHUNK_SIDE, WORLD_HEIGHT};
use std::collections::{HashMap, HashSet};

pub const CHUNK_W: usize = CHUNK_SIDE as usize; // 16
pub const CHUNK_H: usize = WORLD_HEIGHT as usize; // 64
pub const CHUNK_VOLUME: usize = CHUNK_W * CHUNK_W * CHUNK_H; // 16384
pub const HALO_W: usize = CHUNK_W + 2; // 18
pub const HALO_VOLUME: usize = HALO_W * HALO_W * CHUNK_H; // 20736

/// Compact 1-byte voxel ID stored inside chunks and transferred to mesher workers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum VoxelId {
    #[default]
    Air = 0,
    KnowledgeOre = 1,
    InsightCrystal = 2,
    ChapterStone = 3,
    QuizChest = 4,
    BeaconOfRecall = 5,
    RuneDoor = 6,
    LoreBookshelf = 7,
    StoryCampfire = 8,
    BorderBedrock = 9,
    FormulaPlinth = 10,
    DiagramPainting = 11,
    GuardianShrine = 12,
    GrassBlock = 13,
    DirtBlock = 14,
    StoneBlock = 15,
    DeepslateBlock = 16,
    OakPlanks = 17,
    Cobblestone = 18,
    SandstoneBlock = 19,
    CrystalGlass = 20,
    MossyStone = 21,
    CloudBlock = 22,
    OakLog = 23,
    OakLeaves = 24,
    LanternBlock = 25,
    GlowFlower = 26,
    TorchBlock = 27,
    CraftingTable = 28,
}

impl VoxelId {
    pub const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::KnowledgeOre,
            2 => Self::InsightCrystal,
            3 => Self::ChapterStone,
            4 => Self::QuizChest,
            5 => Self::BeaconOfRecall,
            6 => Self::RuneDoor,
            7 => Self::LoreBookshelf,
            8 => Self::StoryCampfire,
            9 => Self::BorderBedrock,
            10 => Self::FormulaPlinth,
            11 => Self::DiagramPainting,
            12 => Self::GuardianShrine,
            13 => Self::GrassBlock,
            14 => Self::DirtBlock,
            15 => Self::StoneBlock,
            16 => Self::DeepslateBlock,
            17 => Self::OakPlanks,
            18 => Self::Cobblestone,
            19 => Self::SandstoneBlock,
            20 => Self::CrystalGlass,
            21 => Self::MossyStone,
            22 => Self::CloudBlock,
            23 => Self::OakLog,
            24 => Self::OakLeaves,
            25 => Self::LanternBlock,
            26 => Self::GlowFlower,
            27 => Self::TorchBlock,
            28 => Self::CraftingTable,
            _ => Self::Air,
        }
    }

    pub fn from_wire_name(name: &str) -> Self {
        match name {
            "air" => Self::Air,
            "knowledge_ore" => Self::KnowledgeOre,
            "insight_crystal" => Self::InsightCrystal,
            "chapter_stone" => Self::ChapterStone,
            "quiz_chest" => Self::QuizChest,
            "beacon_of_recall" => Self::BeaconOfRecall,
            "rune_door" => Self::RuneDoor,
            "lore_bookshelf" | "bookshelf_block" => Self::LoreBookshelf,
            "story_campfire" | "campfire_sign" => Self::StoryCampfire,
            "border_bedrock" | "bedrock_border" => Self::BorderBedrock,
            "formula_plinth" | "glossary_plinth" => Self::FormulaPlinth,
            "diagram_painting" => Self::DiagramPainting,
            "guardian_shrine" => Self::GuardianShrine,
            "grass_block" => Self::GrassBlock,
            "dirt" | "dirt_block" => Self::DirtBlock,
            "stone" | "stone_block" => Self::StoneBlock,
            "deepslate" | "deepslate_block" => Self::DeepslateBlock,
            "oak_planks" => Self::OakPlanks,
            "cobblestone" => Self::Cobblestone,
            "sandstone" | "sandstone_block" => Self::SandstoneBlock,
            "crystal_glass" => Self::CrystalGlass,
            "mossy_stone" => Self::MossyStone,
            "cloud_block" => Self::CloudBlock,
            "oak_log" => Self::OakLog,
            "oak_leaves" => Self::OakLeaves,
            "lantern" | "lantern_block" => Self::LanternBlock,
            "glow_flower" | "oak_sapling" => Self::GlowFlower,
            "torch" | "torch_block" => Self::TorchBlock,
            "crafting_table" => Self::CraftingTable,
            _ => Self::StoneBlock,
        }
    }

    pub const fn wire_name(self) -> &'static str {
        match self {
            Self::Air => "air",
            Self::KnowledgeOre => "knowledge_ore",
            Self::InsightCrystal => "insight_crystal",
            Self::ChapterStone => "chapter_stone",
            Self::QuizChest => "quiz_chest",
            Self::BeaconOfRecall => "beacon_of_recall",
            Self::RuneDoor => "rune_door",
            Self::LoreBookshelf => "lore_bookshelf",
            Self::StoryCampfire => "story_campfire",
            Self::BorderBedrock => "border_bedrock",
            Self::FormulaPlinth => "formula_plinth",
            Self::DiagramPainting => "diagram_painting",
            Self::GuardianShrine => "guardian_shrine",
            Self::GrassBlock => "grass_block",
            Self::DirtBlock => "dirt",
            Self::StoneBlock => "stone",
            Self::DeepslateBlock => "deepslate",
            Self::OakPlanks => "oak_planks",
            Self::Cobblestone => "cobblestone",
            Self::SandstoneBlock => "sandstone_block",
            Self::CrystalGlass => "crystal_glass",
            Self::MossyStone => "mossy_stone",
            Self::CloudBlock => "cloud_block",
            Self::OakLog => "oak_log",
            Self::OakLeaves => "oak_leaves",
            Self::LanternBlock => "lantern",
            Self::GlowFlower => "oak_sapling",
            Self::TorchBlock => "torch_block",
            Self::CraftingTable => "crafting_table",
        }
    }

    /// Canonical item ID dropped into the world when this block is mined/broken.
    /// Returns `None` for air or unbreakable blocks.
    pub const fn drop_item_id(self) -> Option<&'static str> {
        match self {
            Self::Air | Self::BorderBedrock | Self::GuardianShrine | Self::RuneDoor => None,
            Self::ChapterStone => Some("cobblestone"),
            other => Some(other.wire_name()),
        }
    }

    pub const fn to_block_kind(self) -> Option<BlockKind> {
        Some(match self {
            Self::Air => return None,
            Self::KnowledgeOre => BlockKind::KnowledgeOre,
            Self::InsightCrystal => BlockKind::InsightCrystal,
            Self::ChapterStone => BlockKind::StoneBlock,
            Self::QuizChest => BlockKind::QuizChest,
            Self::BeaconOfRecall => BlockKind::BeaconOfRecall,
            Self::RuneDoor => BlockKind::RuneDoor,
            Self::LoreBookshelf => BlockKind::BookshelfBlock,
            Self::StoryCampfire => BlockKind::CampfireSign,
            Self::BorderBedrock => BlockKind::BedrockBorder,
            Self::FormulaPlinth => BlockKind::GlossaryPlinth,
            Self::DiagramPainting => BlockKind::DiagramPainting,
            Self::GuardianShrine => BlockKind::GuardianShrine,
            Self::GrassBlock => BlockKind::GrassBlock,
            Self::DirtBlock => BlockKind::DirtBlock,
            Self::StoneBlock => BlockKind::StoneBlock,
            Self::DeepslateBlock => BlockKind::DeepslateBlock,
            Self::OakPlanks => BlockKind::OakPlanks,
            Self::Cobblestone => BlockKind::Cobblestone,
            Self::SandstoneBlock => BlockKind::SandstoneBlock,
            Self::CrystalGlass => BlockKind::CrystalGlass,
            Self::MossyStone => BlockKind::MossyStone,
            Self::CloudBlock => BlockKind::CloudBlock,
            Self::OakLog => BlockKind::OakLog,
            Self::OakLeaves => BlockKind::OakLeaves,
            Self::LanternBlock => BlockKind::LanternBlock,
            Self::GlowFlower => BlockKind::GlowFlower,
            Self::TorchBlock => BlockKind::TorchBlock,
            Self::CraftingTable => BlockKind::CraftingTable,
        })
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Air => "Air",
            Self::KnowledgeOre => "Knowledge Ore",
            Self::InsightCrystal => "Insight Crystal",
            Self::ChapterStone => "Chapter Stone",
            Self::QuizChest => "Quiz Chest",
            Self::BeaconOfRecall => "Beacon of Recall",
            Self::RuneDoor => "Rune Door",
            Self::LoreBookshelf => "Lore Bookshelf",
            Self::StoryCampfire => "Story Campfire",
            Self::BorderBedrock => "Bedrock Border",
            Self::FormulaPlinth => "Formula Plinth",
            Self::DiagramPainting => "Diagram Painting",
            Self::GuardianShrine => "Guardian Shrine",
            Self::GrassBlock => "Grass Block",
            Self::DirtBlock => "Dirt",
            Self::StoneBlock => "Stone",
            Self::DeepslateBlock => "Deepslate",
            Self::OakPlanks => "Oak Planks",
            Self::Cobblestone => "Cobblestone",
            Self::SandstoneBlock => "Sandstone",
            Self::CrystalGlass => "Crystal Glass",
            Self::MossyStone => "Mossy Stone",
            Self::CloudBlock => "Cloud Block",
            Self::OakLog => "Oak Log",
            Self::OakLeaves => "Oak Leaves",
            Self::LanternBlock => "Lantern",
            Self::GlowFlower => "Glow Flower",
            Self::TorchBlock => "Torch",
            Self::CraftingTable => "Crafting Table",
        }
    }

    pub const fn is_solid(self) -> bool {
        !matches!(self, Self::Air | Self::GlowFlower | Self::TorchBlock)
    }

    pub const fn is_opaque(self) -> bool {
        !matches!(
            self,
            Self::Air | Self::OakLeaves | Self::CrystalGlass | Self::GlowFlower | Self::TorchBlock
        )
    }

    pub const fn is_unbreakable(self) -> bool {
        matches!(
            self,
            Self::BorderBedrock | Self::GuardianShrine | Self::RuneDoor
        )
    }

    /// Minimum pickaxe tier that must be held in the active hotbar slot to mine this block.
    /// Soft blocks (`OakLog`, `DirtBlock`, `GrassBlock`, `OakPlanks`, `CraftingTable`, `KnowledgeOre`, etc.)
    /// return `None` and can be broken with bare hands; stone-tier blocks require at least a Wooden Pickaxe.
    pub const fn required_pickaxe_tier(self) -> Option<emc_core::ToolTier> {
        use emc_core::ToolTier;
        match self {
            Self::StoneBlock
            | Self::Cobblestone
            | Self::DeepslateBlock
            | Self::SandstoneBlock
            | Self::MossyStone
            | Self::ChapterStone
            | Self::LanternBlock
            | Self::BeaconOfRecall
            | Self::FormulaPlinth => Some(ToolTier::Wooden),
            Self::InsightCrystal => Some(ToolTier::Iron),
            _ => None,
        }
    }

    pub const fn is_emissive(self) -> bool {
        matches!(
            self,
            Self::KnowledgeOre
                | Self::InsightCrystal
                | Self::RuneDoor
                | Self::BeaconOfRecall
                | Self::StoryCampfire
                | Self::FormulaPlinth
                | Self::GuardianShrine
                | Self::LanternBlock
                | Self::GlowFlower
                | Self::TorchBlock
        )
    }

    pub fn texture_layer(self, face_dir: u8, gold_border: bool) -> crate::atlas::TextureLayer {
        use crate::atlas::TextureLayer;
        match self {
            Self::ChapterStone => TextureLayer::ChapterStone,
            _ => self
                .to_block_kind()
                .map(|k| TextureLayer::from_block_kind(k, face_dir, gold_border))
                .unwrap_or(TextureLayer::Stone),
        }
    }

    pub fn material(self) -> crate::audio::BlockMaterial {
        use crate::audio::BlockMaterial;
        match self {
            Self::GrassBlock | Self::DirtBlock | Self::OakLeaves | Self::GlowFlower => {
                BlockMaterial::Dirt
            }
            Self::OakPlanks
            | Self::CraftingTable
            | Self::OakLog
            | Self::QuizChest
            | Self::LoreBookshelf
            | Self::StoryCampfire
            | Self::DiagramPainting
            | Self::TorchBlock => BlockMaterial::Wood,
            Self::InsightCrystal | Self::CrystalGlass | Self::BeaconOfRecall | Self::RuneDoor => {
                BlockMaterial::Crystal
            }
            _ => BlockMaterial::Stone,
        }
    }

    /// Base hold-to-break duration in milliseconds before `ToolTier` multiplier (`FR-405`).
    /// Distinct per-material hardness so flowers/leaves snap quickly, dirt/wood feel natural,
    /// and stone/ores/crystals feel solid and weighty.
    pub const fn base_break_ms(self) -> f32 {
        match self {
            Self::GlowFlower | Self::TorchBlock => 140.0,
            Self::OakLeaves | Self::CloudBlock => 260.0,
            Self::GrassBlock | Self::DirtBlock => 500.0,
            Self::OakPlanks
            | Self::CraftingTable
            | Self::OakLog
            | Self::LoreBookshelf
            | Self::DiagramPainting
            | Self::StoryCampfire
            | Self::QuizChest => 950.0,
            Self::SandstoneBlock | Self::CrystalGlass | Self::LanternBlock => 1150.0,
            Self::StoneBlock
            | Self::Cobblestone
            | Self::MossyStone
            | Self::ChapterStone
            | Self::FormulaPlinth => 1650.0,
            Self::KnowledgeOre => 2000.0,
            Self::DeepslateBlock | Self::BeaconOfRecall => 2600.0,
            Self::InsightCrystal => 3200.0,
            _ => 1200.0,
        }
    }
}

/// Curriculum / interactive metadata bound to a specific voxel coordinate `[x, y, z]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockBinding {
    pub region_id: String,
    pub ku_id: Option<String>,
    pub structure: Option<StructurePlacementType>,
    pub is_beacon_plaza: bool,
    pub gate_for_region: Option<String>,
}

#[derive(Clone, Debug)]
pub struct DecodedChunk {
    pub cx: i32,
    pub cz: i32,
    pub voxels: Box<[u8; CHUNK_VOLUME]>,
    pub generation: u32,
    pub dirty: bool,
}

impl DecodedChunk {
    pub fn new_empty(cx: i32, cz: i32) -> Self {
        Self {
            cx,
            cz,
            voxels: vec![0u8; CHUNK_VOLUME]
                .into_boxed_slice()
                .try_into()
                .unwrap_or_else(|_| Box::new([0u8; CHUNK_VOLUME])),
            generation: 1,
            dirty: true,
        }
    }

    #[inline]
    pub const fn flat_idx(lx: usize, lz: usize, y: usize) -> usize {
        (lx * CHUNK_W + lz) * CHUNK_H + y
    }

    #[inline]
    pub fn get(&self, lx: usize, y: usize, lz: usize) -> VoxelId {
        if lx < CHUNK_W && lz < CHUNK_W && y < CHUNK_H {
            VoxelId::from_u8(self.voxels[Self::flat_idx(lx, lz, y)])
        } else {
            VoxelId::Air
        }
    }

    #[inline]
    pub fn set(&mut self, lx: usize, y: usize, lz: usize, v: VoxelId) {
        if lx < CHUNK_W && lz < CHUNK_W && y < CHUNK_H {
            self.voxels[Self::flat_idx(lx, lz, y)] = v as u8;
            self.dirty = true;
            self.generation = self.generation.wrapping_add(1);
        }
    }

    /// Surface height `y` (highest non-air voxel) at local `(lx, lz)`.
    pub fn surface_y(&self, lx: usize, lz: usize) -> i32 {
        for y in (0..CHUNK_H).rev() {
            if self.get(lx, y, lz) != VoxelId::Air {
                return y as i32;
            }
        }
        0
    }
}

/// Decodes a `ChunkPayload` from `GET /api/worlds/{id}/regions/{rid}` (`[palette_idx: u8, run_len: u16 LE]`).
pub fn decode_chunk_payload(payload: &ChunkPayload) -> Result<DecodedChunk, String> {
    let rle_bytes = BASE64
        .decode(&payload.rle_base64)
        .map_err(|e| format!("Invalid base64 chunk ({},{}): {e}", payload.cx, payload.cz))?;
    let lut: Vec<u8> = payload
        .palette
        .iter()
        .map(|name| VoxelId::from_wire_name(name) as u8)
        .collect();

    let mut chunk = DecodedChunk::new_empty(payload.cx, payload.cz);
    let mut out_idx = 0usize;
    let mut i = 0usize;
    while i + 2 < rle_bytes.len() && out_idx < CHUNK_VOLUME {
        let pal_idx = rle_bytes[i] as usize;
        let run_len = u16::from_le_bytes([rle_bytes[i + 1], rle_bytes[i + 2]]) as usize;
        let voxel = lut.get(pal_idx).copied().unwrap_or(0);
        let end = (out_idx + run_len).min(CHUNK_VOLUME);
        chunk.voxels[out_idx..end].fill(voxel);
        out_idx = end;
        i += 3;
    }
    Ok(chunk)
}

/// Full client voxel world store built from `WorldManifest` + streamed `RegionDetailDto` chunks.
#[derive(Clone, Debug)]
pub struct WorldState {
    pub size_x: i32,
    pub size_z: i32,
    pub size_y: i32,
    pub chunks: HashMap<(i32, i32), DecodedChunk>,
    pub bindings: HashMap<[i32; 3], BlockBinding>,
    pub region_bounds: HashMap<String, ([i32; 2], [i32; 2])>,
    pub unlocked_regions: HashSet<String>,
    pub free_roam: bool,
    pub guardian_gold_border: bool,
}

impl WorldState {
    pub fn from_manifest(manifest: &WorldManifest) -> Self {
        let mut region_bounds = HashMap::new();
        for reg in &manifest.regions {
            let mut min_x = manifest.size.x as i32;
            let mut max_x = 0;
            let mut min_z = manifest.size.z as i32;
            let mut max_z = 0;
            for pt in &reg.polygon {
                min_x = min_x.min(pt[0]);
                max_x = max_x.max(pt[0]);
                min_z = min_z.min(pt[1]);
                max_z = max_z.max(pt[1]);
            }
            region_bounds.insert(reg.id.clone(), ([min_x, min_z], [max_x, max_z]));
        }
        let mut unlocked = HashSet::new();
        if let Some(first) = manifest.regions.first() {
            unlocked.insert(first.id.clone());
        }
        Self {
            size_x: manifest.size.x as i32,
            size_z: manifest.size.z as i32,
            size_y: manifest.size.y as i32,
            chunks: HashMap::new(),
            bindings: HashMap::new(),
            region_bounds,
            unlocked_regions: unlocked,
            free_roam: false,
            guardian_gold_border: false,
        }
    }

    pub fn load_region(
        &mut self,
        detail: &RegionDetailDto,
        manifest: &WorldManifest,
        progress: Option<&PlayerProgressDto>,
    ) -> usize {
        let mut loaded = 0usize;
        let mut newly_added = Vec::with_capacity(detail.chunks.len());
        for payload in &detail.chunks {
            if let Ok(decoded) = decode_chunk_payload(payload) {
                let key = (decoded.cx, decoded.cz);
                self.chunks.insert(key, decoded);
                newly_added.push(key);
                loaded += 1;
            }
        }
        // Mark adjacent chunks dirty + bump generation so cross-chunk faces/seams re-mesh cleanly
        for (cx, cz) in newly_added {
            for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                if let Some(n) = self.chunks.get_mut(&(cx + dx, cz + dz)) {
                    n.dirty = true;
                    n.generation = n.generation.wrapping_add(1);
                }
            }
        }
        self.apply_manifest_overlay(manifest, progress);
        loaded
    }

    /// Clears `RuneDoor` voxels for any newly unlocked regions (or when Free Roam is active),
    /// returning the modified block positions so the renderer can immediately remesh them.
    pub fn dissolve_unlocked_gates(&mut self, manifest: &WorldManifest) -> Vec<[i32; 3]> {
        let mut cleared = Vec::new();
        for reg in &manifest.regions {
            let gate_unlocked = self.free_roam
                || reg.gate.requires_learned_pct == 0
                || self.unlocked_regions.contains(&reg.id);
            if !gate_unlocked {
                continue;
            }
            let gx = reg.gate.at[0];
            let gz = reg.gate.at[1];
            if !self.has_chunk_for(gx, gz) {
                continue;
            }
            for y in 1..(self.size_y - 1) {
                if self.get_voxel(gx, y, gz) == VoxelId::RuneDoor {
                    self.set_voxel(gx, y, gz, VoxelId::Air);
                    self.bindings.remove(&[gx, y, gz]);
                    cleared.push([gx, y, gz]);
                }
            }
        }
        cleared
    }

    /// Populates seamless theme-aware baseline terrain for any chunk in `(0..size_x, 0..size_z)`
    /// not yet streamed from locked regions, eliminating empty void chasms across region borders.
    pub fn fill_unloaded_terrain_baseline(&mut self, manifest: &WorldManifest) {
        let ground_y = (manifest.spawn.y - 1).clamp(4, self.size_y - 4);
        let max_cx = (self.size_x - 1).div_euclid(CHUNK_W as i32);
        let max_cz = (self.size_z - 1).div_euclid(CHUNK_W as i32);
        let theme = manifest.theme.as_str();
        let is_floating = theme == "floating_islands";
        let is_desert = theme == "ruins_and_desert_temples" || theme == "ruins_desert_temples";
        let is_crystal = theme == "crystal_caves_labs";
        let mut added = Vec::new();
        for cz in 0..=max_cz {
            for cx in 0..=max_cx {
                if self.chunks.contains_key(&(cx, cz)) {
                    continue;
                }
                let mut ch = DecodedChunk::new_empty(cx, cz);
                for lx in 0..CHUNK_W {
                    let wx = cx * (CHUNK_W as i32) + (lx as i32);
                    for lz in 0..CHUNK_W {
                        let wz = cz * (CHUNK_W as i32) + (lz as i32);
                        if wx < 0 || wx >= self.size_x || wz < 0 || wz >= self.size_z {
                            continue;
                        }
                        if is_floating {
                            // Floating Islands: open sky between regions + drifting lower cloud banks!
                            let c_wave = ((wx as f32) * 0.11).sin() * ((wz as f32) * 0.11).cos();
                            if c_wave > 0.42 {
                                ch.voxels[DecodedChunk::flat_idx(lx, lz, 12)] =
                                    VoxelId::CloudBlock as u8;
                                if c_wave > 0.62 {
                                    ch.voxels[DecodedChunk::flat_idx(lx, lz, 13)] =
                                        VoxelId::CloudBlock as u8;
                                }
                            }
                            continue;
                        }
                        let is_edge =
                            wx == 0 || wz == 0 || wx == self.size_x - 1 || wz == self.size_z - 1;
                        for y in 0..CHUNK_H {
                            let yi = y as i32;
                            let v = if yi == 0 || is_edge {
                                VoxelId::BorderBedrock
                            } else if is_crystal && yi >= 57 {
                                VoxelId::DeepslateBlock
                            } else if is_desert {
                                if yi < ground_y - 4 {
                                    VoxelId::DeepslateBlock
                                } else if yi < ground_y - 2 {
                                    VoxelId::StoneBlock
                                } else if yi <= ground_y {
                                    VoxelId::SandstoneBlock
                                } else {
                                    VoxelId::Air
                                }
                            } else if is_crystal {
                                if yi < ground_y - 2 {
                                    VoxelId::DeepslateBlock
                                } else if yi < ground_y {
                                    VoxelId::StoneBlock
                                } else if yi == ground_y {
                                    VoxelId::DeepslateBlock
                                } else {
                                    VoxelId::Air
                                }
                            } else if yi < ground_y - 3 {
                                VoxelId::DeepslateBlock
                            } else if yi < ground_y - 1 {
                                VoxelId::StoneBlock
                            } else if yi == ground_y - 1 {
                                VoxelId::DirtBlock
                            } else if yi == ground_y {
                                VoxelId::GrassBlock
                            } else {
                                VoxelId::Air
                            };
                            if v != VoxelId::Air {
                                ch.voxels[DecodedChunk::flat_idx(lx, lz, y)] = v as u8;
                            }
                        }
                    }
                }
                ch.dirty = true;
                self.chunks.insert((cx, cz), ch);
                added.push((cx, cz));
            }
        }
        for (cx, cz) in added {
            for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                if let Some(n) = self.chunks.get_mut(&(cx + dx, cz + dz)) {
                    n.dirty = true;
                    n.generation = n.generation.wrapping_add(1);
                }
            }
        }
        self.apply_manifest_overlay(manifest, None);
    }

    /// Stamps exact §8.3 curriculum blocks, Rune Doors, Beacon Plazas, and player-placed blocks
    /// onto loaded chunks and refreshes the O(1) spatial `bindings` lookup (`FRONTEND-PLAN.md` §2.1).
    pub fn apply_manifest_overlay(
        &mut self,
        manifest: &WorldManifest,
        progress: Option<&PlayerProgressDto>,
    ) {
        if let Some(p) = progress {
            self.free_roam = p.free_roam;
            self.guardian_gold_border = p.guardian_passed;
            self.unlocked_regions = p.unlocked_regions.iter().cloned().collect();
        }
        self.bindings.clear();

        // 1. Stamp KU clusters & structures
        for placement in &manifest.placements {
            match placement {
                Placement::KuCluster {
                    ku_id,
                    block,
                    cluster,
                } => {
                    let voxel = match block {
                        CurriculumBlockType::KnowledgeOre => VoxelId::KnowledgeOre,
                        CurriculumBlockType::InsightCrystal => VoxelId::InsightCrystal,
                        CurriculumBlockType::StoryCampfire => VoxelId::StoryCampfire,
                        CurriculumBlockType::FormulaPlinth => VoxelId::FormulaPlinth,
                    };
                    for &pos in cluster {
                        let region_id = self.region_id_at(pos[0], pos[2]);
                        if self.has_chunk_for(pos[0], pos[2]) {
                            self.set_voxel(pos[0], pos[1], pos[2], voxel);
                        }
                        self.bindings.insert(
                            pos,
                            BlockBinding {
                                region_id,
                                ku_id: Some(ku_id.clone()),
                                structure: None,
                                is_beacon_plaza: false,
                                gate_for_region: None,
                            },
                        );
                    }
                }
                Placement::Structure {
                    structure_type,
                    region,
                    at,
                } => {
                    let voxel = match structure_type {
                        StructurePlacementType::QuizChest => VoxelId::QuizChest,
                        StructurePlacementType::GuardianShrine => VoxelId::GuardianShrine,
                        StructurePlacementType::ChapterStone => VoxelId::ChapterStone,
                        StructurePlacementType::LoreBookshelf => VoxelId::LoreBookshelf,
                    };
                    let region_id = region
                        .clone()
                        .unwrap_or_else(|| self.region_id_at(at[0], at[1]));
                    if self.has_chunk_for(at[0], at[1]) {
                        let sy = self.surface_y_at(at[0], at[1]).clamp(1, self.size_y - 2);
                        let pos = [at[0], sy, at[1]];
                        self.set_voxel(pos[0], pos[1], pos[2], voxel);
                        self.bindings.insert(
                            pos,
                            BlockBinding {
                                region_id,
                                ku_id: None,
                                structure: Some(*structure_type),
                                is_beacon_plaza: false,
                                gate_for_region: None,
                            },
                        );
                    }
                }
            }
        }

        // 2. Stamp Region Beacons & Rune Door gates
        for reg in &manifest.regions {
            let bp = reg.beacon_plaza;
            if self.has_chunk_for(bp[0], bp[1]) {
                let sy = self.surface_y_at(bp[0], bp[1]).clamp(1, self.size_y - 2);
                let pos = [bp[0], sy, bp[1]];
                self.set_voxel(pos[0], pos[1], pos[2], VoxelId::BeaconOfRecall);
                self.bindings.insert(
                    pos,
                    BlockBinding {
                        region_id: reg.id.clone(),
                        ku_id: None,
                        structure: None,
                        is_beacon_plaza: true,
                        gate_for_region: None,
                    },
                );
            }

            let gate_unlocked = self.free_roam
                || reg.gate.requires_learned_pct == 0
                || self.unlocked_regions.contains(&reg.id);
            let gx = reg.gate.at[0];
            let gz = reg.gate.at[1];
            if self.has_chunk_for(gx, gz) {
                let sy = self.surface_y_at(gx, gz).clamp(1, self.size_y - 4);
                for dy in 0..3 {
                    let pos = [gx, sy + dy, gz];
                    if gate_unlocked {
                        if self.get_voxel(pos[0], pos[1], pos[2]) == VoxelId::RuneDoor {
                            self.set_voxel(pos[0], pos[1], pos[2], VoxelId::Air);
                        }
                    } else {
                        self.set_voxel(pos[0], pos[1], pos[2], VoxelId::RuneDoor);
                        self.bindings.insert(
                            pos,
                            BlockBinding {
                                region_id: reg.id.clone(),
                                ku_id: None,
                                structure: None,
                                is_beacon_plaza: false,
                                gate_for_region: Some(reg.id.clone()),
                            },
                        );
                    }
                }
            }
        }

        // 3. Apply player-placed decorative blocks & Beacons of Recall
        if let Some(p) = progress {
            for pb in &p.placed_blocks {
                let v = VoxelId::from_wire_name(&pb.block);
                if self.has_chunk_for(pb.at[0], pb.at[2]) {
                    self.set_voxel(pb.at[0], pb.at[1], pb.at[2], v);
                }
            }
        }
    }

    pub fn has_chunk_for(&self, wx: i32, wz: i32) -> bool {
        let cx = wx.div_euclid(CHUNK_W as i32);
        let cz = wz.div_euclid(CHUNK_W as i32);
        self.chunks.contains_key(&(cx, cz))
    }

    pub fn get_voxel(&self, wx: i32, wy: i32, wz: i32) -> VoxelId {
        if wy < 0 || wy >= self.size_y {
            return VoxelId::Air;
        }
        let cx = wx.div_euclid(CHUNK_W as i32);
        let cz = wz.div_euclid(CHUNK_W as i32);
        let lx = wx.rem_euclid(CHUNK_W as i32) as usize;
        let lz = wz.rem_euclid(CHUNK_W as i32) as usize;
        self.chunks
            .get(&(cx, cz))
            .map(|c| c.get(lx, wy as usize, lz))
            .unwrap_or(VoxelId::Air)
    }

    pub fn set_voxel(&mut self, wx: i32, wy: i32, wz: i32, v: VoxelId) -> bool {
        if wy < 0 || wy >= self.size_y {
            return false;
        }
        let cx = wx.div_euclid(CHUNK_W as i32);
        let cz = wz.div_euclid(CHUNK_W as i32);
        let lx = wx.rem_euclid(CHUNK_W as i32) as usize;
        let lz = wz.rem_euclid(CHUNK_W as i32) as usize;
        if let Some(chunk) = self.chunks.get_mut(&(cx, cz)) {
            chunk.set(lx, wy as usize, lz, v);
            // Mark adjacent chunks dirty + bump generation if edit is on a chunk border (for cross-chunk AO/culling)
            if lx == 0 {
                if let Some(n) = self.chunks.get_mut(&(cx - 1, cz)) {
                    n.dirty = true;
                    n.generation = n.generation.wrapping_add(1);
                }
            } else if lx == CHUNK_W - 1 {
                if let Some(n) = self.chunks.get_mut(&(cx + 1, cz)) {
                    n.dirty = true;
                    n.generation = n.generation.wrapping_add(1);
                }
            }
            if lz == 0 {
                if let Some(n) = self.chunks.get_mut(&(cx, cz - 1)) {
                    n.dirty = true;
                    n.generation = n.generation.wrapping_add(1);
                }
            } else if lz == CHUNK_W - 1 {
                if let Some(n) = self.chunks.get_mut(&(cx, cz + 1)) {
                    n.dirty = true;
                    n.generation = n.generation.wrapping_add(1);
                }
            }
            true
        } else {
            false
        }
    }

    pub fn surface_y_at(&self, wx: i32, wz: i32) -> i32 {
        let cx = wx.div_euclid(CHUNK_W as i32);
        let cz = wz.div_euclid(CHUNK_W as i32);
        let lx = wx.rem_euclid(CHUNK_W as i32) as usize;
        let lz = wz.rem_euclid(CHUNK_W as i32) as usize;
        self.chunks
            .get(&(cx, cz))
            .map(|c| c.surface_y(lx, lz))
            .unwrap_or(32)
    }

    pub fn region_id_at(&self, wx: i32, wz: i32) -> String {
        for (rid, (min_pt, max_pt)) in &self.region_bounds {
            if wx >= min_pt[0] && wx <= max_pt[0] && wz >= min_pt[1] && wz <= max_pt[1] {
                return rid.clone();
            }
        }
        "r1".to_string()
    }

    /// Packs an `18x18x64` padded halo slab for chunk `(cx, cz)` so off-thread greedy meshing
    /// has exact 1-voxel neighbor visibility for face culling & baked vertex AO (`ADR-F02`).
    pub fn extract_halo_slab(&self, cx: i32, cz: i32) -> Vec<u8> {
        let mut slab = vec![0u8; HALO_VOLUME];
        let base_wx = cx * (CHUNK_W as i32) - 1;
        let base_wz = cz * (CHUNK_W as i32) - 1;
        for hx in 0..HALO_W {
            let wx = base_wx + hx as i32;
            for hz in 0..HALO_W {
                let wz = base_wz + hz as i32;
                let ncx = wx.div_euclid(CHUNK_W as i32);
                let ncz = wz.div_euclid(CHUNK_W as i32);
                if let Some(chunk) = self.chunks.get(&(ncx, ncz)) {
                    let lx = wx.rem_euclid(CHUNK_W as i32) as usize;
                    let lz = wz.rem_euclid(CHUNK_W as i32) as usize;
                    let src_start = DecodedChunk::flat_idx(lx, lz, 0);
                    let dst_start = (hx * HALO_W + hz) * CHUNK_H;
                    slab[dst_start..dst_start + CHUNK_H]
                        .copy_from_slice(&chunk.voxels[src_start..src_start + CHUNK_H]);
                }
            }
        }
        slab
    }
}
