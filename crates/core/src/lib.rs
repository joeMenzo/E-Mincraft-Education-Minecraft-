pub mod advancements;
pub mod blocks;
pub mod compat;
pub mod error;
pub mod gates;
pub mod ids;
pub mod mastery;
pub mod plans;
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
pub use plans::{
    count_uploads_in_current_month, current_month_window, plan_catalog, resolve_entitlement,
    validate_pro_exception_request, BillingPortalResponse, CheckoutSessionResponse,
    CreateBillingPortalRequest, CreateCheckoutSessionRequest, GrantProExceptionRequest,
    PlanEntitlementDto, PlanSpec, PlanTier, PlansCatalogResponse, ProCustomExceptionDto,
    ProExceptionListResponse, StripeWebhookAck, SubscriptionStatus, UpdatePlanRequest,
    FREE_MONTHLY_PDF_LIMIT, MAX_PRO_CUSTOM_EXCEPTION_LIMIT, PLUS_MONTHLY_PDF_LIMIT,
    PLUS_MONTHLY_PRICE_USD, PRO_MONTHLY_PDF_LIMIT, PRO_MONTHLY_PRICE_USD, ULTRA_MONTHLY_PDF_LIMIT,
    ULTRA_MONTHLY_PRICE_USD,
};
pub use schemas::*;
pub use seed::{derive_seed_u32, format_seed_lower, WorldSeed, DEFAULT_PIPELINE_VERSION};
pub use theme::{is_block_placeable, WorldTheme};
pub use tiers::evaluate_tool_tier as compute_tool_tier;
pub use xp::*;
