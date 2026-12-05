use crate::theme::WorldTheme;
use crate::world_math::WorldDimensions;
use chrono::{DateTime, Utc};
use indexmap::IndexMap;
use serde::de::{self, MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;
use uuid::Uuid;

pub const AI_DISCLOSURE_TEXT: &str = "AI-generated study aid — verify with your source.";

pub fn default_ai_disclosure() -> String {
    AI_DISCLOSURE_TEXT.to_string()
}

pub type PageSpan = [u32; 2];
pub type XZ = [i32; 2];
pub type XYZ = [i32; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ReadingLevel {
    #[serde(rename = "8")]
    #[default]
    Grade8,
    #[serde(rename = "5")]
    Grade5,
    #[serde(rename = "eli5")]
    Eli5,
}

impl ReadingLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Grade8 => "8",
            Self::Grade5 => "5",
            Self::Eli5 => "eli5",
        }
    }

    pub fn next_simpler(self) -> Self {
        match self {
            Self::Grade8 => Self::Grade5,
            Self::Grade5 | Self::Eli5 => Self::Eli5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateVerdict {
    Pass,
    Fail,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedClaim {
    pub text: String,
    pub page_span: PageSpan,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GateResultsDto {
    pub lexical: GateVerdict,
    pub meaning_sim: f32,
    pub faithfulness: GateVerdict,
    pub reading_grade: f32,
    #[serde(default)]
    pub used_template_fallback: bool,
    #[serde(default)]
    pub qa_flagged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KuLevels {
    #[serde(rename = "8")]
    pub grade_8: String,
    #[serde(rename = "5", default, skip_serializing_if = "Option::is_none")]
    pub grade_5: Option<String>,
    #[serde(rename = "eli5", default, skip_serializing_if = "Option::is_none")]
    pub eli5: Option<String>,
}

impl KuLevels {
    pub fn get(&self, level: ReadingLevel) -> Option<&str> {
        match level {
            ReadingLevel::Grade8 => Some(&self.grade_8),
            ReadingLevel::Grade5 => self.grade_5.as_deref(),
            ReadingLevel::Eli5 => self.eli5.as_deref(),
        }
    }

    pub fn set(&mut self, level: ReadingLevel, text: String) {
        match level {
            ReadingLevel::Grade8 => self.grade_8 = text,
            ReadingLevel::Grade5 => self.grade_5 = Some(text),
            ReadingLevel::Eli5 => self.eli5 = Some(text),
        }
    }
}

/// PRD §20.2 Knowledge Unit JSON Schema.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnowledgeUnitDto {
    pub id: String,
    pub document_id: String,
    pub node_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region_id: Option<String>,
    pub title: String,
    pub page_span: PageSpan,
    pub confidence: f32,
    #[serde(default)]
    pub is_advanced: bool,
    pub levels: KuLevels,
    pub analogy: String,
    pub example: String,
    pub connection_hook: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection_target_ku_id: Option<String>,
    pub claims: Vec<VerifiedClaim>,
    pub gate_results: GateResultsDto,
    pub quiz_ids: Vec<String>,
    pub mindmap_available: bool,
    #[serde(default = "default_ai_disclosure")]
    pub ai_disclosure: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExclusionReason {
    CoverOrTitlePage,
    BlankPage,
    BibliographyOrReferences,
    TableOfContents,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageExclusion {
    pub page_span: PageSpan,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    pub reason: ExclusionReason,
}

/// PRD §7.2 & §20.3 Coverage Report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageReportDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages_total: Option<u32>,
    pub sections_total: u32,
    pub covered: u32,
    pub exclusions: Vec<CoverageExclusion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpawnPoint {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub structure: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuneDoorGate {
    #[serde(rename = "type")]
    pub gate_type: String,
    pub requires_learned_pct: u8,
    pub at: XZ,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LandmarkType {
    Grove,
    Tower,
    Ruin,
    LabBench,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LandmarkPlacement {
    #[serde(rename = "type")]
    pub landmark_type: LandmarkType,
    pub heading_ref: String,
    pub at: XZ,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionManifest {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signpost_line: Option<String>,
    pub chapter_ref: String,
    pub biome: String,
    pub polygon: Vec<XZ>,
    pub gate: RuneDoorGate,
    pub landmarks: Vec<LandmarkPlacement>,
    pub beacon_plaza: XZ,
    #[serde(default)]
    pub streamed_ready: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurriculumBlockType {
    KnowledgeOre,
    InsightCrystal,
    StoryCampfire,
    FormulaPlinth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StructurePlacementType {
    QuizChest,
    GuardianShrine,
    ChapterStone,
    LoreBookshelf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Placement {
    KuCluster {
        ku_id: String,
        block: CurriculumBlockType,
        cluster: Vec<XYZ>,
    },
    Structure {
        #[serde(rename = "type")]
        structure_type: StructurePlacementType,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        region: Option<String>,
        at: XZ,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationSummary {
    pub min_size_ok: bool,
    pub all_kus_placed: bool,
    pub all_reachable: bool,
}

/// PRD §20.3 World Manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldManifest {
    pub world_id: String,
    pub document_id: String,
    pub seed: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed_display: Option<String>,
    #[serde(default)]
    pub decoration_nonce: u32,
    pub pipeline_version: String,
    #[serde(default)]
    pub mini_world: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mini_world_notice: Option<String>,
    pub size: WorldDimensions,
    pub theme: String,
    pub spawn: SpawnPoint,
    pub coverage: CoverageReportDto,
    pub regions: Vec<RegionManifest>,
    pub placements: Vec<Placement>,
    pub validation: ValidationSummary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MindMapNodeStyle {
    GrassBlock,
    KnowledgeOre,
    Crystal,
    Plinth,
    Sign,
    Book,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MindMapNode {
    pub id: String,
    pub label: String,
    pub style: MindMapNodeStyle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ku_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MindMapEdge {
    pub from: String,
    pub to: String,
    pub label: String,
    #[serde(default)]
    pub loops_back: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MindMapSkipReason {
    #[serde(rename = "fewer_than_3_related_concepts")]
    FewerThan3RelatedConcepts,
    PurelyLinearContent,
    SingleIsolatedFact,
    LowExtractionConfidence,
}

/// PRD §20.4 Mind Map payload (`available` serialized as a true JSON boolean).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MindMapPayload {
    Available {
        center: String,
        nodes: Vec<MindMapNode>,
        edges: Vec<MindMapEdge>,
        depth: u8,
    },
    Skipped {
        reason: MindMapSkipReason,
    },
}

impl MindMapPayload {
    pub fn is_available(&self) -> bool {
        matches!(self, Self::Available { .. })
    }
}

impl Serialize for MindMapPayload {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Available {
                center,
                nodes,
                edges,
                depth,
            } => {
                let mut map = serializer.serialize_map(Some(5))?;
                map.serialize_entry("available", &true)?;
                map.serialize_entry("center", center)?;
                map.serialize_entry("nodes", nodes)?;
                map.serialize_entry("edges", edges)?;
                map.serialize_entry("depth", depth)?;
                map.end()
            }
            Self::Skipped { reason } => {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("available", &false)?;
                map.serialize_entry("reason", reason)?;
                map.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for MindMapPayload {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MindMapVisitor;

        impl<'de> Visitor<'de> for MindMapVisitor {
            type Value = MindMapPayload;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a PRD §20.4 MindMapPayload object with boolean `available`")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut access: M) -> Result<Self::Value, M::Error> {
                let mut available: Option<bool> = None;
                let mut center: Option<String> = None;
                let mut nodes: Option<Vec<MindMapNode>> = None;
                let mut edges: Option<Vec<MindMapEdge>> = None;
                let mut depth: Option<u8> = None;
                let mut reason: Option<MindMapSkipReason> = None;

                while let Some(key) = access.next_key::<String>()? {
                    match key.as_str() {
                        "available" => available = Some(access.next_value()?),
                        "center" => center = Some(access.next_value()?),
                        "nodes" => nodes = Some(access.next_value()?),
                        "edges" => edges = Some(access.next_value()?),
                        "depth" => depth = Some(access.next_value()?),
                        "reason" => reason = Some(access.next_value()?),
                        _ => {
                            let _: serde_json::Value = access.next_value()?;
                        }
                    }
                }

                match available {
                    Some(true) => Ok(MindMapPayload::Available {
                        center: center.ok_or_else(|| de::Error::missing_field("center"))?,
                        nodes: nodes.ok_or_else(|| de::Error::missing_field("nodes"))?,
                        edges: edges.ok_or_else(|| de::Error::missing_field("edges"))?,
                        depth: depth.ok_or_else(|| de::Error::missing_field("depth"))?,
                    }),
                    Some(false) => Ok(MindMapPayload::Skipped {
                        reason: reason.ok_or_else(|| de::Error::missing_field("reason"))?,
                    }),
                    None => Err(de::Error::missing_field("available")),
                }
            }
        }

        deserializer.deserialize_map(MindMapVisitor)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimRef {
    pub page_span: PageSpan,
}

/// PRD §20.7 Quiz Item (`correct_index` and `explanations` omitted on GET, revealed on POST /attempts).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuizItemDto {
    pub id: String,
    pub ku_id: String,
    pub question: String,
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correct_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explanations: Option<Vec<String>>,
    pub claim_refs: Vec<ClaimRef>,
}

impl QuizItemDto {
    pub fn without_answers(&self) -> Self {
        let mut copy = self.clone();
        copy.correct_index = None;
        copy.explanations = None;
        copy
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuizFetchResponse {
    pub attempt_nonce: Uuid,
    pub items: Vec<QuizItemDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuizAnswer {
    pub item_id: String,
    pub selected_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuizAttemptRequest {
    pub world_id: String,
    pub attempt_nonce: Uuid,
    pub answers: Vec<QuizAnswer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuizItemResult {
    pub item_id: String,
    pub correct: bool,
    pub correct_index: usize,
    pub explanations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuizAttemptResponse {
    pub results: Vec<QuizItemResult>,
    pub score_pct: u8,
    pub xp_awarded: u32,
    pub ku_states: BTreeMap<String, KuState>,
    pub progress: PlayerProgressDto,
    #[serde(default)]
    pub new_advancements: Vec<AdvancementToast>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnedKuRecordDto {
    pub state: KuState,
    pub ku_xp_awarded: u8,
    #[serde(default)]
    pub rebreak_count: u8,
    #[serde(default)]
    pub had_missed_quiz: bool,
    #[serde(default)]
    pub last_active_tab: PopupTab,
    #[serde(default)]
    pub next_review_due_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacedBlock {
    pub block: String,
    pub at: XYZ,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerProgressDto {
    pub world_id: String,
    pub revision: u64,
    pub updated_at: DateTime<Utc>,
    pub position: [f32; 3],
    pub yaw_pitch: [f32; 2],
    pub total_xp: u32,
    pub level: u32,
    pub xp_in_level: u32,
    pub xp_for_next_level: u32,
    pub tool_tier: ToolTier,
    pub kus_learned_count: usize,
    pub kus_mastered_count: usize,
    pub advancements_earned_count: usize,
    pub simpler_used_count: u32,
    pub mindmaps_viewed_count: u32,
    pub consecutive_quiz_correct: u32,
    pub streak_days: u32,
    pub free_roam: bool,
    pub guardian_passed: bool,
    pub unlocked_regions: Vec<String>,
    pub visited_regions: Vec<String>,
    pub taught_block_types: BTreeMap<String, Vec<String>>,
    pub ku_states: IndexMap<String, LearnedKuRecordDto>,
    pub placed_blocks: Vec<PlacedBlock>,
    pub hotbar: Vec<Option<String>>,
    pub settings: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameplayEventType {
    BlockBroken,
    BlockPlaced,
    GotItClicked,
    MindmapViewed,
    PopupTabChanged,
    BeaconPlaced,
    RegionEntered,
    FreeRoamToggled,
    SessionHeartbeat,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameplayEvent {
    pub event_id: Uuid,
    #[serde(rename = "type")]
    pub event_type: GameplayEventType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<XYZ>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ku_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<PopupTab>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_hour: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressSyncRequest {
    pub base_revision: u64,
    pub client_timestamp: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yaw_pitch: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotbar: Option<Vec<Option<String>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placed_blocks: Option<Vec<PlacedBlock>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<serde_json::Value>,
    pub events: Vec<GameplayEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PopupTrigger {
    pub kind: String,
    #[serde(rename = "ref")]
    pub reference: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventOutcome {
    pub event_id: Uuid,
    pub xp_awarded: u32,
    pub open_popup: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub popup: Option<PopupTrigger>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejected_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressSyncResponse {
    pub progress: PlayerProgressDto,
    pub outcomes: Vec<EventOutcome>,
    #[serde(default)]
    pub new_advancements: Vec<AdvancementToast>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdvancementDto {
    pub id: u8,
    pub slug: String,
    pub name: String,
    pub frame: AdvancementFrame,
    pub xp: u32,
    pub earned: bool,
    pub earned_at: Option<DateTime<Utc>>,
    pub insight_text: Option<String>,
    pub insight_ku_ref: Option<String>,
    #[serde(default = "default_ai_disclosure")]
    pub ai_disclosure: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdvancementToast {
    pub id: u8,
    pub slug: String,
    pub name: String,
    pub frame: AdvancementFrame,
    pub xp: u32,
    pub insight_text: String,
    #[serde(default)]
    pub auto_open_modal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum GuardianRequest {
    Start,
    Submit {
        attempt_nonce: Uuid,
        answers: Vec<QuizAnswer>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardianResponse {
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt_nonce: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<QuizItemDto>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correct_count: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xp_awarded: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remediation_ku_ids: Option<Vec<String>>,
    #[serde(default)]
    pub certificate_available: bool,
    #[serde(default)]
    pub world_border_gold: bool,
    #[serde(default)]
    pub new_advancements: Vec<AdvancementToast>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportKind {
    Certificate,
    StudySheetMd,
    StudySheetPdf,
    MindmapPng,
    MindmapJson,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportRequest {
    pub kind: ExportKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportResponse {
    pub url: String,
    pub expires_at: DateTime<Utc>,
    #[serde(default = "default_ai_disclosure")]
    pub ai_disclosure: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewsDueResponse {
    pub due_count: usize,
    pub ku_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimplifyRequest {
    #[serde(default)]
    pub world_id: Option<String>,
    #[serde(default)]
    pub from_level: Option<ReadingLevel>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimplifyResponse {
    pub level: ReadingLevel,
    pub text: String,
    pub reading_grade: f32,
    pub cached: bool,
    #[serde(default = "default_ai_disclosure")]
    pub ai_disclosure: String,
    #[serde(default)]
    pub new_advancements: Vec<AdvancementToast>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskLibrarianRequest {
    pub question: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskLibrarianResponse {
    pub answer: String,
    pub refused: bool,
    pub page_refs: Vec<PageSpan>,
    #[serde(default = "default_ai_disclosure")]
    pub ai_disclosure: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldCardDto {
    pub world_id: String,
    pub document_id: String,
    pub title: String,
    pub theme: String,
    pub seed_display: String,
    pub coverage_pct: u8,
    pub mastery_pct: u8,
    pub last_played_at: DateTime<Utc>,
    pub status: String,
    pub source_available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatchWorldRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub theme: Option<WorldTheme>,
    #[serde(default)]
    pub reroll_decoration: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadAcceptedDto {
    pub document_id: String,
    pub world_id: String,
    pub events_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuplicateUploadDto {
    pub duplicate: bool,
    pub existing_document_id: String,
    pub existing_world_id: String,
    pub actions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthGuestRequest {
    #[serde(default)]
    pub device_fingerprint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthMergeRequest {
    pub method: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub oauth_code: Option<String>,
    #[serde(default)]
    pub age_bracket: Option<String>,
    #[serde(default)]
    pub guardian_consent_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthTokenDto {
    pub access_token: String,
    pub token_type: String,
    pub expires_in: u64,
    pub user_id: Uuid,
    pub auth_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthSignUpRequest {
    pub email: String,
    pub password: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub migrate_guest_data: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthSignInRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthPasswordResetRequest {
    pub email: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthPasswordResetRequestResponse {
    pub ok: bool,
    pub message: String,
    pub expires_in_secs: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset_token_preview: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthPasswordResetConfirmRequest {
    pub email: String,
    pub reset_token: String,
    pub new_password: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthMeDto {
    pub user_id: Uuid,
    pub auth_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    pub is_guest: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyticsEventItem {
    pub event_name: String,
    pub occurred_at: DateTime<Utc>,
    #[serde(default)]
    pub world_id: Option<String>,
    #[serde(default)]
    pub document_id: Option<String>,
    #[serde(default)]
    pub properties: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyticsBatchDto {
    pub events: Vec<AnalyticsEventItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkPayload {
    pub cx: i32,
    pub cz: i32,
    pub palette: Vec<String>,
    pub rle_base64: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegionDetailDto {
    pub region: RegionManifest,
    pub kus: Vec<KnowledgeUnitDto>,
    pub chunks: Vec<ChunkPayload>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SseEventDto {
    pub event_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress_pct: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coverage_ticker: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tip: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detected_language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sign_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initial_region_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coverage_banner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manifest_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed_display: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sign_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sign_body: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retryable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spawn_playable: Option<bool>,
}

// ---------------------------------------------------------------------------
// Compatibility layer for the flattened `emc-core` module layout.
// These aliases keep the pipeline, PDF, worldgen, and server crates speaking
// one schema vocabulary.
// ---------------------------------------------------------------------------

pub const MINI_WORLD_NOTICE: &str = "Small parchment, small quarry!";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KuState {
    #[default]
    Discovered,
    Learned,
    Mastered,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolTier {
    #[default]
    Wooden,
    Stone,
    Iron,
    Diamond,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PopupTab {
    #[default]
    Learn,
    Mindmap,
    Quiz,
    Overview,
}

impl PopupTab {
    /// Normalizes legacy `Overview` to `Learn` and clamps `Mindmap` to `Learn` when unavailable.
    pub const fn normalized(self, mindmap_available: bool) -> Self {
        match self {
            Self::Overview | Self::Learn => Self::Learn,
            Self::Mindmap => {
                if mindmap_available {
                    Self::Mindmap
                } else {
                    Self::Learn
                }
            }
            Self::Quiz => Self::Quiz,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdvancementFrame {
    Task,
    Goal,
    Challenge,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DifficultyMode {
    Apprentice,
    #[default]
    Scholar,
    Expert,
}

impl DifficultyMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Apprentice => "apprentice",
            Self::Scholar => "scholar",
            Self::Expert => "expert",
        }
    }
}

pub type WorldSize = WorldDimensions;
pub type CoverageReport = CoverageReportDto;
pub type RegionGate = RuneDoorGate;
pub type RegionLandmark = LandmarkPlacement;
pub type ManifestValidation = ValidationSummary;
pub type GateResultsSummary = GateResultsDto;
pub type ChunkData = ChunkPayload;
pub type LearnedKuRecord = LearnedKuRecordDto;
pub type WorldCard = WorldCardDto;
pub type AnalyticsBatch = AnalyticsBatchDto;
pub type UploadAccepted = UploadAcceptedDto;
pub type DuplicateUpload = DuplicateUploadDto;
pub type AuthToken = AuthTokenDto;

impl CoverageReportDto {
    pub fn to_dto(&self) -> Self {
        self.clone()
    }
}

impl QuizItemDto {
    pub fn redact_answers(self) -> Self {
        self.without_answers()
    }
}

impl KuLevels {
    pub fn new(_total: u16) -> Self {
        Self {
            grade_8: String::new(),
            grade_5: None,
            eli5: None,
        }
    }
}
