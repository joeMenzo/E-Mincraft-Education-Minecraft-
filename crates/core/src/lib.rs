pub mod advancements;
pub mod blocks;
pub mod compat;
pub mod error;
pub mod gates;
pub mod ids;
pub mod mastery;
pub mod schemas;
pub mod seed;
pub mod theme;
pub mod tiers;
pub mod world_math;
pub mod xp;

pub use advancements::{
    evaluate_new_advancements, evaluate_new_advancements_with_insight, AdvancementEvalContext,
    AdvancementSpec, ADVANCEMENT_CATALOG,
};
pub use compat::{claim_ku_pool_xp, compute_rebreak_xp, is_region_gate_unlocked};
pub use error::{ErrorCode, SignErrorDetail, SignErrorEnvelope};
pub use gates::{
    compute_flesch_kincaid_grade, verify_lexical_gate, verify_style_gate, LexicalGateOutcome,
    StyleGateOutcome, DEFAULT_GRADE_TOLERANCE, MAX_COMMON_WORD_RUN, MAX_POPUP_WORDS,
    MAX_SHARED_8GRAMS,
};
pub use mastery::{
    Clock, FixedClock, MasterySchedule, OffsetClock, SystemClock, MIN_MASTERY_SPACING_SECS,
};
pub use schemas::*;
pub use seed::{derive_seed_u32, format_seed_lower, WorldSeed, DEFAULT_PIPELINE_VERSION};
pub use theme::{is_block_placeable, WorldTheme};
pub use tiers::evaluate_tool_tier as compute_tool_tier;
pub use xp::*;
