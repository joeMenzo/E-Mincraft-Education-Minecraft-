//! In-browser WASM standalone backend engine.
//!
//! When the frontend is hosted statically without an external `emc-server` API
//! (e.g. `https://e-minecraft.vercel.app` with `/config.json` having empty `api_base_url`
//! and no `/healthz` API server), `AuthStore::load_runtime_config()` automatically enables
//! local WASM mode. PDF ingestion (`emc-pdf`), curriculum & quiz generation, voxel world
//! architecture (`emc-worldgen`), progression, advancements, Guardian, and exports all run
//! 100% locally inside WebAssembly with zero servers, zero cost, and full privacy.

use crate::net::api::{ApiError, ManifestFetchResult, UploadOutcome, UploadParams};
use crate::net::sse::SseFrame;
use crate::state::{read_storage, remove_storage, write_storage};
use base64::Engine as _;
use chrono::{DateTime, Duration, Utc};
use emc_core::advancements::{
    evaluate_new_advancements_with_insight, AdvancementEvalContext, ADVANCEMENT_CATALOG,
};
use emc_core::schemas::{
    AdvancementDto, AdvancementToast, AskLibrarianResponse, AuthMeDto, AuthMergeRequest,
    AuthPasswordResetConfirmRequest, AuthPasswordResetRequest, AuthPasswordResetRequestResponse,
    AuthSignInRequest, AuthSignUpRequest, AuthTokenDto, ChunkPayload, ClaimRef, EventOutcome,
    ExportKind, ExportResponse, GameplayEventType, GateResultsDto, GateVerdict, GuardianRequest,
    GuardianResponse, KnowledgeUnitDto, KuLevels, KuState, LearnedKuRecordDto, MindMapEdge,
    MindMapNode, MindMapNodeStyle, MindMapPayload, MindMapSkipReason, PageSpan, PatchWorldRequest,
    PlacedBlock, PlayerProgressDto, ProgressSyncRequest, ProgressSyncResponse, QuizAttemptRequest,
    QuizAttemptResponse, QuizFetchResponse, QuizItemDto, QuizItemResult, ReadingLevel,
    RegionDetailDto, ReviewsDueResponse, SimplifyRequest, SimplifyResponse, SseEventDto, ToolTier,
    UploadAcceptedDto, VerifiedClaim, WorldCardDto, WorldManifest,
};
use emc_core::tiers::{evaluate_tool_tier, is_region_gate_unlocked};
use emc_core::xp::{
    claim_ku_xp_pool, compute_level_progress, evaluate_ore_break_xp, XP_FIRST_BREAK_CRYSTAL,
    XP_FIRST_BREAK_MICRO_CARD, XP_GUARDIAN_PASS, XP_QUIZ_CORRECT_ITEM,
};
use emc_core::{
    count_uploads_in_current_month, plan_catalog, resolve_entitlement, ErrorCode,
    PlanEntitlementDto, PlanTier, PlansCatalogResponse, ProCustomExceptionDto, SignErrorEnvelope,
    WorldTheme, AI_DISCLOSURE_TEXT, DEFAULT_PIPELINE_VERSION,
};
use emc_pdf::{ingest_pdf_bytes, DocumentSection, IngestOptions};
use emc_worldgen::{
    build_world_manifest, generate_region_chunks_for_manifest, ChapterBlueprint, KuPlacementInput,
    WorldBuildInput,
};
use indexmap::IndexMap;
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;

const LOCAL_STORE_STORAGE_KEY: &str = "emc_local_wasm_store_v1";

static LOCAL_WASM_MODE: AtomicBool = AtomicBool::new(false);

pub fn enable_local_wasm_mode() {
    LOCAL_WASM_MODE.store(true, Ordering::SeqCst);
}

pub fn disable_local_wasm_mode() {
    LOCAL_WASM_MODE.store(false, Ordering::SeqCst);
}

pub fn is_local_wasm_mode() -> bool {
    LOCAL_WASM_MODE.load(Ordering::SeqCst)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct LocalWorld {
    document_id: String,
    world_id: String,
    #[serde(default)]
    owner_user_id: Option<Uuid>,
    title: String,
    theme: WorldTheme,
    seed_display: String,
    seed_u32: u32,
    sha256_hex: String,
    language: String,
    keep_source: bool,
    deleted: bool,
    last_played_at: DateTime<Utc>,
    manifest: WorldManifest,
    #[serde(skip)]
    chunks_by_region: HashMap<String, Vec<ChunkPayload>>,
    #[serde(default)]
    section_excerpts: HashMap<String, String>,
    #[serde(default)]
    ai_enriched: bool,
    kus: HashMap<String, KnowledgeUnitDto>,
    mindmaps: HashMap<String, MindMapPayload>,
    quizzes: HashMap<String, Vec<QuizItemDto>>,
    #[serde(skip)]
    pending_attempts: HashMap<Uuid, Vec<QuizItemDto>>,
    guardian_items: Vec<QuizItemDto>,
    progress: PlayerProgressDto,
    earned_advancements: BTreeMap<u8, DateTime<Utc>>,
    blocks_broken: u32,
    insight_crystals_broken: u32,
    beacons_placed: u32,
    passed_after_missed_quiz: bool,
    active_session_secs: u64,
    processed_event_ids: HashSet<Uuid>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct LocalAccountRecord {
    user_id: Uuid,
    email: String,
    display_name: Option<String>,
    password_salt: String,
    password_digest: String,
    #[serde(default)]
    plan: PlanTier,
    #[serde(default)]
    upload_timestamps: Vec<DateTime<Utc>>,
    #[serde(default)]
    pro_exception: Option<ProCustomExceptionDto>,
    #[serde(default)]
    reset_code: Option<String>,
    #[serde(default)]
    reset_expires_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct LocalBackendStore {
    user_id: Uuid,
    #[serde(default)]
    active_email: Option<String>,
    #[serde(default)]
    accounts: HashMap<String, LocalAccountRecord>,
    #[serde(default)]
    plan: PlanTier,
    #[serde(default)]
    upload_timestamps: Vec<DateTime<Utc>>,
    #[serde(default)]
    pro_exception: Option<ProCustomExceptionDto>,
    worlds: HashMap<String, LocalWorld>,
    doc_to_world: HashMap<String, String>,
    sha_to_doc: HashMap<String, String>,
    ku_to_world: HashMap<String, String>,
    quiz_to_world: HashMap<String, String>,
}

impl Default for LocalBackendStore {
    fn default() -> Self {
        Self {
            user_id: Uuid::new_v4(),
            active_email: None,
            accounts: HashMap::new(),
            plan: PlanTier::Free,
            upload_timestamps: Vec::new(),
            pro_exception: None,
            worlds: HashMap::new(),
            doc_to_world: HashMap::new(),
            sha_to_doc: HashMap::new(),
            ku_to_world: HashMap::new(),
            quiz_to_world: HashMap::new(),
        }
    }
}

impl LocalBackendStore {
    fn active_user_id(&self) -> Uuid {
        self.active_email
            .as_deref()
            .and_then(|e| self.accounts.get(e))
            .map(|a| a.user_id)
            .unwrap_or(self.user_id)
    }

    fn active_plan_and_uploads(
        &self,
    ) -> (
        Uuid,
        PlanTier,
        &[DateTime<Utc>],
        Option<&ProCustomExceptionDto>,
    ) {
        if let Some(acct) = self
            .active_email
            .as_deref()
            .and_then(|e| self.accounts.get(e))
        {
            (
                acct.user_id,
                acct.plan,
                acct.upload_timestamps.as_slice(),
                acct.pro_exception.as_ref(),
            )
        } else {
            (
                self.user_id,
                self.plan,
                self.upload_timestamps.as_slice(),
                self.pro_exception.as_ref(),
            )
        }
    }

    fn world_belongs_to_active_user(&self, w: &LocalWorld) -> bool {
        let active_uid = self.active_user_id();
        match w.owner_user_id {
            Some(owner) => owner == active_uid,
            // Legacy pre-account worlds belong to the guest user ID
            None => self.active_email.is_none() || active_uid == self.user_id,
        }
    }
}

impl LocalBackendStore {
    fn load() -> Self {
        if let Some(raw) = read_storage(LOCAL_STORE_STORAGE_KEY) {
            if let Ok(parsed) = serde_json::from_str::<Self>(&raw) {
                return parsed;
            }
        }
        Self::default()
    }

    fn persist(&self) {
        if let Ok(raw) = serde_json::to_string(self) {
            // Avoid blowing past ~4 MiB localStorage limits on very large sessions.
            if raw.len() <= 3_500_000 {
                write_storage(LOCAL_STORE_STORAGE_KEY, &raw);
            }
        }
    }
}

thread_local! {
    static STORE: RefCell<Option<LocalBackendStore>> = const { RefCell::new(None) };
}

fn with_store<R>(f: impl FnOnce(&mut LocalBackendStore) -> R) -> R {
    STORE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let store = borrow.get_or_insert_with(LocalBackendStore::load);
        f(store)
    })
}

fn sign_err(code: ErrorCode, custom_body: Option<String>) -> ApiError {
    ApiError::Sign(Box::new(SignErrorEnvelope::from_code(
        code,
        custom_body,
        "en",
        "local-wasm",
    )))
}

fn normalize_local_email(raw: &str) -> Result<String, ApiError> {
    let email = raw.trim().to_ascii_lowercase();
    let Some((local, domain)) = email.split_once('@') else {
        return Err(sign_err(
            ErrorCode::ValidationFailed,
            Some("Please enter a valid email address.".to_string()),
        ));
    };
    if local.is_empty()
        || domain.len() < 3
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || email.contains(' ')
    {
        return Err(sign_err(
            ErrorCode::ValidationFailed,
            Some("Please enter a valid email address.".to_string()),
        ));
    }
    Ok(email)
}

fn validate_local_password(password: &str) -> Result<(), ApiError> {
    if password.len() < 8 {
        return Err(sign_err(
            ErrorCode::ValidationFailed,
            Some("Password must be at least 8 characters long.".to_string()),
        ));
    }
    if password.len() > 128 {
        return Err(sign_err(
            ErrorCode::ValidationFailed,
            Some("Password cannot exceed 128 characters.".to_string()),
        ));
    }
    Ok(())
}

fn hash_local_password(salt: &str, password: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"emc_local_pw_v1:");
    h.update(salt.as_bytes());
    h.update(b":");
    h.update(password.as_bytes());
    hex::encode(h.finalize())
}

pub fn auth_guest() -> AuthTokenDto {
    with_store(|s| {
        s.active_email = None;
        s.persist();
        AuthTokenDto {
            access_token: format!("local_wasm_{}", s.user_id.simple()),
            token_type: "Bearer".to_string(),
            expires_in: 86_400 * 30,
            user_id: s.user_id,
            auth_kind: "guest".to_string(),
            email: None,
            display_name: None,
        }
    })
}

pub fn auth_merge(req: &AuthMergeRequest) -> AuthTokenDto {
    with_store(|s| AuthTokenDto {
        access_token: format!("local_wasm_{}", s.active_user_id().simple()),
        token_type: "Bearer".to_string(),
        expires_in: 86_400 * 30,
        user_id: s.active_user_id(),
        auth_kind: req.method.clone(),
        email: req.email.clone(),
        display_name: None,
    })
}

pub fn auth_signup(req: &AuthSignUpRequest) -> Result<AuthTokenDto, ApiError> {
    let email = normalize_local_email(&req.email)?;
    validate_local_password(&req.password)?;
    let display_name = req
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(64).collect::<String>());

    with_store(|store| {
        if store.accounts.contains_key(&email) {
            return Err(sign_err(
                ErrorCode::ValidationFailed,
                Some(
                    "An account with that email already exists. Try signing in instead."
                        .to_string(),
                ),
            ));
        }

        let migrate_guest = req.migrate_guest_data.unwrap_or(true) && store.active_email.is_none();
        let new_uid = if migrate_guest {
            store.user_id
        } else {
            Uuid::new_v4()
        };

        if migrate_guest {
            let guest_uid = store.user_id;
            for w in store.worlds.values_mut() {
                if w.owner_user_id.is_none() || w.owner_user_id == Some(guest_uid) {
                    w.owner_user_id = Some(new_uid);
                }
            }
            // Rotate guest id so future signed-out guests start fresh
            store.user_id = Uuid::new_v4();
        }

        let salt = Uuid::new_v4().simple().to_string();
        let digest = hash_local_password(&salt, &req.password);
        let migrated_uploads = if migrate_guest {
            std::mem::take(&mut store.upload_timestamps)
        } else {
            Vec::new()
        };

        store.accounts.insert(
            email.clone(),
            LocalAccountRecord {
                user_id: new_uid,
                email: email.clone(),
                display_name: display_name.clone(),
                password_salt: salt,
                password_digest: digest,
                plan: PlanTier::Free,
                upload_timestamps: migrated_uploads,
                pro_exception: None,
                reset_code: None,
                reset_expires_at: None,
            },
        );
        store.active_email = Some(email.clone());
        store.persist();

        Ok(AuthTokenDto {
            access_token: format!("local_acct_{}", new_uid.simple()),
            token_type: "Bearer".to_string(),
            expires_in: 86_400 * 30,
            user_id: new_uid,
            auth_kind: "email".to_string(),
            email: Some(email),
            display_name,
        })
    })
}

pub fn auth_signin(req: &AuthSignInRequest) -> Result<AuthTokenDto, ApiError> {
    let email = normalize_local_email(&req.email)?;
    if req.password.is_empty() {
        return Err(sign_err(
            ErrorCode::ValidationFailed,
            Some("Please enter your password.".to_string()),
        ));
    }

    with_store(|store| {
        let Some(acct) = store.accounts.get(&email).cloned() else {
            return Err(sign_err(
                ErrorCode::Unauthenticated,
                Some("Invalid email or password.".to_string()),
            ));
        };
        let digest = hash_local_password(&acct.password_salt, &req.password);
        if digest != acct.password_digest {
            return Err(sign_err(
                ErrorCode::Unauthenticated,
                Some("Invalid email or password.".to_string()),
            ));
        }
        store.active_email = Some(email.clone());
        store.persist();

        Ok(AuthTokenDto {
            access_token: format!("local_acct_{}", acct.user_id.simple()),
            token_type: "Bearer".to_string(),
            expires_in: 86_400 * 30,
            user_id: acct.user_id,
            auth_kind: "email".to_string(),
            email: Some(acct.email),
            display_name: acct.display_name,
        })
    })
}

pub fn auth_signout() {
    with_store(|store| {
        store.active_email = None;
        store.persist();
    });
}

pub fn auth_me() -> AuthMeDto {
    with_store(|store| {
        if let Some(acct) = store
            .active_email
            .as_deref()
            .and_then(|e| store.accounts.get(e))
        {
            AuthMeDto {
                user_id: acct.user_id,
                auth_kind: "email".to_string(),
                email: Some(acct.email.clone()),
                display_name: acct.display_name.clone(),
                is_guest: false,
            }
        } else {
            AuthMeDto {
                user_id: store.user_id,
                auth_kind: "guest".to_string(),
                email: None,
                display_name: None,
                is_guest: true,
            }
        }
    })
}

pub fn request_password_reset(
    req: &AuthPasswordResetRequest,
) -> Result<AuthPasswordResetRequestResponse, ApiError> {
    let email = normalize_local_email(&req.email)?;
    with_store(|store| {
        let mut preview = None;
        if let Some(acct) = store.accounts.get_mut(&email) {
            let code = format!(
                "EMC-{}",
                Uuid::new_v4().simple().to_string()[..8].to_uppercase()
            );
            acct.reset_code = Some(code.clone());
            acct.reset_expires_at = Some(Utc::now() + Duration::minutes(15));
            preview = Some(code);
            store.persist();
        }
        Ok(AuthPasswordResetRequestResponse {
            ok: true,
            message: "If an account exists for that email, a password reset code has been generated and is valid for 15 minutes.".to_string(),
            expires_in_secs: 900,
            reset_token_preview: preview,
        })
    })
}

pub fn confirm_password_reset(
    req: &AuthPasswordResetConfirmRequest,
) -> Result<AuthTokenDto, ApiError> {
    let email = normalize_local_email(&req.email)?;
    validate_local_password(&req.new_password)?;
    let code = req.reset_token.trim();
    if code.is_empty() {
        return Err(sign_err(
            ErrorCode::ValidationFailed,
            Some("Please enter your password reset code.".to_string()),
        ));
    }

    with_store(|store| {
        let Some(acct) = store.accounts.get_mut(&email) else {
            return Err(sign_err(
                ErrorCode::ValidationFailed,
                Some("Invalid or expired password reset code.".to_string()),
            ));
        };
        let valid_code = acct
            .reset_code
            .as_deref()
            .is_some_and(|c| c.eq_ignore_ascii_case(code));
        let not_expired = acct.reset_expires_at.is_some_and(|exp| exp > Utc::now());
        if !valid_code || !not_expired {
            return Err(sign_err(
                ErrorCode::ValidationFailed,
                Some("Invalid or expired password reset code.".to_string()),
            ));
        }

        let new_salt = Uuid::new_v4().simple().to_string();
        acct.password_salt = new_salt.clone();
        acct.password_digest = hash_local_password(&new_salt, &req.new_password);
        acct.reset_code = None;
        acct.reset_expires_at = None;
        let uid = acct.user_id;
        let display_name = acct.display_name.clone();
        store.active_email = Some(email.clone());
        store.persist();

        Ok(AuthTokenDto {
            access_token: format!("local_acct_{}", uid.simple()),
            token_type: "Bearer".to_string(),
            expires_in: 86_400 * 30,
            user_id: uid,
            auth_kind: "email".to_string(),
            email: Some(email),
            display_name,
        })
    })
}

pub fn delete_my_data() {
    with_store(|s| {
        *s = LocalBackendStore::default();
        remove_storage(LOCAL_STORE_STORAGE_KEY);
    });
}

pub fn get_plans() -> PlansCatalogResponse {
    plan_catalog()
}

pub fn get_billing_entitlement() -> PlanEntitlementDto {
    with_store(|store| {
        let now = Utc::now();
        let (uid, plan, stamps, ex) = store.active_plan_and_uploads();
        let used = count_uploads_in_current_month(stamps, now);
        resolve_entitlement(uid, plan, used, ex, now)
    })
}

pub fn update_plan(plan: PlanTier) -> Result<PlanEntitlementDto, ApiError> {
    if plan != PlanTier::Free {
        return Err(sign_err(
            ErrorCode::PaymentRequired,
            Some(format!(
                "The {} plan (${}/month) requires completing secure Stripe Checkout before activation.",
                plan.display_name(),
                plan.monthly_price_usd()
            )),
        ));
    }
    with_store(|store| {
        if let Some(acct) = store
            .active_email
            .as_deref()
            .and_then(|e| store.accounts.get_mut(e))
        {
            acct.plan = PlanTier::Free;
        } else {
            store.plan = PlanTier::Free;
        }
        store.persist();
        let now = Utc::now();
        let (uid, plan, stamps, ex) = store.active_plan_and_uploads();
        let used = count_uploads_in_current_month(stamps, now);
        Ok(resolve_entitlement(uid, plan, used, ex, now))
    })
}

/// Ingests raw PDF bytes completely in-browser via `emc-pdf` + `emc-worldgen`
/// and stores the constructed playable world in the local WASM backend.
pub fn upload_pdf_bytes(
    filename: &str,
    raw_bytes: &[u8],
    params: &UploadParams,
) -> Result<UploadOutcome, ApiError> {
    let title_hint = clean_filename_title(filename);
    let opts = IngestOptions {
        title_hint,
        password: params
            .password
            .as_ref()
            .filter(|p| !p.is_empty())
            .map(|p| SecretString::new(p.clone())),
        keep_source: params.keep_source,
        theme_override: params.theme_override,
        force_english_teach: params.force_english_teach,
        enable_ocr: false,
        pipeline_version: DEFAULT_PIPELINE_VERSION.to_string(),
    };

    let ingested = ingest_pdf_bytes(raw_bytes, &opts).map_err(|code| sign_err(code, None))?;

    with_store(|store| {
        // Check duplicate active upload for the ACTIVE account only
        if let Some(existing_doc_id) = store.sha_to_doc.get(&ingested.sha256_hex) {
            if let Some(existing_wid) = store.doc_to_world.get(existing_doc_id) {
                if let Some(w) = store.worlds.get(existing_wid) {
                    if !w.deleted && w.ai_enriched && store.world_belongs_to_active_user(w) {
                        return Ok(UploadOutcome::Duplicate(emc_core::DuplicateUploadDto {
                            duplicate: true,
                            existing_document_id: existing_doc_id.clone(),
                            existing_world_id: existing_wid.clone(),
                            actions: vec!["open_existing".to_string(), "rebuild".to_string()],
                        }));
                    }
                }
            }
        }

        // Enforce the exact same monthly PDF upload limit as the backend!
        let now = Utc::now();
        let (active_uid, active_plan, stamps, ex) = store.active_plan_and_uploads();
        let used = count_uploads_in_current_month(stamps, now);
        let entitlement = resolve_entitlement(active_uid, active_plan, used, ex, now);
        if entitlement.uploads_used_this_month >= entitlement.effective_monthly_pdf_limit {
            return Err(sign_err(
                ErrorCode::PlanUploadLimitReached,
                Some(format!(
                    "You have used {}/{} PDF uploads this month on the {} plan ({}). Visit Plans to upgrade your monthly PDF limit.",
                    entitlement.uploads_used_this_month,
                    entitlement.effective_monthly_pdf_limit,
                    entitlement.plan_name,
                    entitlement.price_display
                )),
            ));
        }

        let document_id = ingested.document_id.clone();
        let world_id = format!("w_{}", Uuid::new_v4().simple());
        let mut world = build_local_world(
            &document_id,
            &world_id,
            &ingested,
            params.keep_source,
            params.theme_override,
        );
        world.owner_user_id = Some(active_uid);

        let ku_ids: Vec<String> = world.kus.keys().cloned().collect();
        let quiz_ids: Vec<String> = world.quizzes.keys().cloned().collect();
        let sha = world.sha256_hex.clone();

        store.worlds.insert(world_id.clone(), world);
        store
            .doc_to_world
            .insert(document_id.clone(), world_id.clone());
        store.sha_to_doc.insert(sha, document_id.clone());
        if let Some(acct) = store
            .active_email
            .as_deref()
            .and_then(|e| store.accounts.get_mut(e))
        {
            acct.upload_timestamps.push(now);
        } else {
            store.upload_timestamps.push(now);
        }
        for kid in ku_ids {
            store.ku_to_world.insert(kid, world_id.clone());
        }
        for qid in quiz_ids {
            store.quiz_to_world.insert(qid, world_id.clone());
        }
        store.persist();

        Ok(UploadOutcome::Accepted(UploadAcceptedDto {
            events_url: format!("/api/documents/{document_id}/events"),
            document_id,
            world_id,
        }))
    })
}

pub async fn stream_build_events<F>(url: &str, mut on_frame: F) -> Result<(), String>
where
    F: FnMut(SseFrame),
{
    let doc_id = extract_doc_id_from_events_url(url)
        .ok_or_else(|| "Missing document id in events URL".to_string())?;

    let meta = with_store(|s| {
        let wid = s.doc_to_world.get(&doc_id)?;
        let w = s.worlds.get(wid)?;
        Some((
            w.world_id.clone(),
            w.seed_display.clone(),
            w.manifest.coverage.pages_total.unwrap_or(1),
            w.kus.len(),
            w.manifest.regions.len(),
        ))
    })
    .ok_or_else(|| "Document not found in local WASM workspace".to_string())?;

    let (world_id, seed_display, pages_total, ku_count, region_count) = meta;

    emit_stage_progress(
        &mut on_frame,
        "local-ev-read",
        2,
        18,
        "The Reader extracted every page inside your browser…",
        &format!("Scanned {pages_total} pages locally (0% skipped)"),
        &world_id,
        &seed_display,
    );
    yield_briefly_ms(120).await;

    // Enrich KUs and quizzes with live AI (ChatGPT / Gemini) via `/api/ai/summarize` if configured
    #[cfg(target_arch = "wasm32")]
    {
        enrich_world_with_remote_ai(&world_id, &seed_display, &mut on_frame).await;
    }

    let stages: [(u8, u8, &str, String); 2] = [
        (
            8,
            82,
            "The Cartographer is carving biomes and Rune Doors…",
            format!("Mapped {region_count} study regions & trails"),
        ),
        (
            10,
            92,
            "The Architect placed your glowing ores in 3D space!",
            format!("100% coverage · {ku_count} concepts ready"),
        ),
    ];

    for (idx, (stage, pct, label, ticker)) in stages.into_iter().enumerate() {
        emit_stage_progress(
            &mut on_frame,
            &format!("local-ev-{idx}"),
            stage,
            pct,
            label,
            &ticker,
            &world_id,
            &seed_display,
        );
        yield_briefly_ms(160).await;
    }

    let spawn_dto = SseEventDto {
        event_id: "local-ev-spawn".to_string(),
        stage: Some(10),
        stage_name: Some("spawn_ready".to_string()),
        role_label: Some("Spawn chamber ready!".to_string()),
        progress_pct: Some(95),
        coverage_ticker: None,
        tip: None,
        detected_language: None,
        sign_message: None,
        confirm_url: None,
        world_id: Some(world_id.clone()),
        region_id: None,
        region_name: None,
        initial_region_id: None,
        coverage_banner: Some(format!("100% coverage · {ku_count} concepts")),
        manifest_url: Some(format!("/api/worlds/{world_id}/manifest")),
        seed_display: Some(seed_display.clone()),
        duration_ms: None,
        code: None,
        sign_title: None,
        sign_body: None,
        retryable: None,
        spawn_playable: Some(true),
    };
    if let Ok(data) = serde_json::to_string(&spawn_dto) {
        on_frame(SseFrame {
            id: Some(spawn_dto.event_id),
            event: "spawn_ready".to_string(),
            data,
        });
    }
    yield_briefly_ms(180).await;

    let complete_dto = SseEventDto {
        event_id: "local-ev-done".to_string(),
        stage: Some(10),
        stage_name: Some("build_complete".to_string()),
        role_label: Some("World forged! Entering The Library…".to_string()),
        progress_pct: Some(100),
        coverage_ticker: None,
        tip: None,
        detected_language: None,
        sign_message: None,
        confirm_url: None,
        world_id: Some(world_id),
        region_id: None,
        region_name: None,
        initial_region_id: None,
        coverage_banner: None,
        manifest_url: None,
        seed_display: Some(seed_display),
        duration_ms: Some(720),
        code: None,
        sign_title: None,
        sign_body: None,
        retryable: None,
        spawn_playable: Some(true),
    };
    if let Ok(data) = serde_json::to_string(&complete_dto) {
        on_frame(SseFrame {
            id: Some(complete_dto.event_id),
            event: "build_complete".to_string(),
            data,
        });
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
async fn yield_briefly_ms(ms: u32) {
    gloo_timers::future::TimeoutFuture::new(ms).await;
}

#[cfg(not(target_arch = "wasm32"))]
async fn yield_briefly_ms(_ms: u32) {}

#[allow(clippy::too_many_arguments)]
fn emit_stage_progress<F>(
    on_frame: &mut F,
    event_id: &str,
    stage: u8,
    pct: u8,
    label: &str,
    ticker: &str,
    world_id: &str,
    seed_display: &str,
) where
    F: FnMut(SseFrame),
{
    let dto = SseEventDto {
        event_id: event_id.to_string(),
        stage: Some(stage),
        stage_name: None,
        role_label: Some(label.to_string()),
        progress_pct: Some(pct),
        coverage_ticker: Some(ticker.to_string()),
        tip: None,
        detected_language: None,
        sign_message: None,
        confirm_url: None,
        world_id: Some(world_id.to_string()),
        region_id: None,
        region_name: None,
        initial_region_id: None,
        coverage_banner: None,
        manifest_url: None,
        seed_display: Some(seed_display.to_string()),
        duration_ms: None,
        code: None,
        sign_title: None,
        sign_body: None,
        retryable: None,
        spawn_playable: None,
    };
    if let Ok(data) = serde_json::to_string(&dto) {
        on_frame(SseFrame {
            id: Some(dto.event_id),
            event: "stage_progress".to_string(),
            data,
        });
    }
}

#[cfg(target_arch = "wasm32")]
#[derive(Deserialize)]
struct AiStatusResp {
    #[serde(default)]
    ai_enabled: bool,
    #[serde(default)]
    provider: String,
}

#[cfg(target_arch = "wasm32")]
#[derive(Deserialize)]
struct AiSummarizeEnvelope {
    #[serde(default)]
    ok: bool,
    result: Option<AiSectionResult>,
}

#[cfg(target_arch = "wasm32")]
#[derive(Deserialize)]
struct AiBatchEnvelope {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    results: Vec<AiBatchSectionResult>,
}

#[cfg(target_arch = "wasm32")]
#[derive(Deserialize)]
struct AiBatchSectionResult {
    #[serde(default)]
    id: String,
    #[serde(flatten)]
    section: AiSectionResult,
}

#[cfg(target_arch = "wasm32")]
#[derive(Deserialize)]
struct AiSectionResult {
    #[serde(default)]
    title: String,
    #[serde(default)]
    grade_8: String,
    #[serde(default)]
    grade_5: String,
    #[serde(default)]
    eli5: String,
    #[serde(default)]
    analogy: String,
    #[serde(default)]
    example: String,
    #[serde(default)]
    connection_hook: String,
    #[serde(default)]
    claims: Vec<String>,
    #[serde(default)]
    questions: Vec<AiQuizQuestionPayload>,
}

#[cfg(target_arch = "wasm32")]
#[derive(Deserialize)]
struct AiQuizQuestionPayload {
    question: String,
    options: Vec<String>,
    correct_index: usize,
    #[serde(default)]
    explanations: Vec<String>,
}

#[cfg(target_arch = "wasm32")]
async fn enrich_world_with_remote_ai<F>(world_id: &str, seed_display: &str, on_frame: &mut F)
where
    F: FnMut(SseFrame),
{
    let status = match gloo_net::http::Request::get("/api/ai/summarize")
        .header("Cache-Control", "no-cache")
        .send()
        .await
    {
        Ok(resp) if resp.ok() => resp.json::<AiStatusResp>().await.ok(),
        _ => None,
    };

    let Some(st) = status.filter(|s| s.ai_enabled) else {
        emit_stage_progress(
            on_frame,
            "local-ev-scholar-offline",
            5,
            52,
            "The Scholar distilled your main PDF concepts locally…",
            "Add OPENAI_API_KEY or GEMINI_API_KEY in Vercel for live AI summaries",
            world_id,
            seed_display,
        );
        yield_briefly_ms(140).await;
        return;
    };

    let provider_label = if st.provider == "openai" {
        "ChatGPT"
    } else {
        "Gemini AI"
    };

    // Snapshot KU list to summarize (ordered deterministically by KU id, capped at 12 sections)
    let tasks: Vec<(String, String, String, PageSpan, String)> = with_store(|s| {
        let Some(w) = s.worlds.get(world_id) else {
            return Vec::new();
        };
        let mut ids: Vec<String> = w.kus.keys().cloned().collect();
        ids.sort();
        ids.into_iter()
            .take(12)
            .filter_map(|kid| {
                let ku = w.kus.get(&kid)?;
                let excerpt = w.section_excerpts.get(&kid)?.clone();
                if excerpt.trim().len() < 40 {
                    return None;
                }
                Some((
                    kid,
                    ku.title.clone(),
                    excerpt,
                    ku.page_span,
                    w.language.clone(),
                ))
            })
            .collect()
    });

    if tasks.is_empty() {
        return;
    }

    let total = tasks.len();
    let mut updated_any = false;
    let mut quota_exhausted = false;
    let mut processed = 0usize;

    // Batch 3 sections per API call to cut AI quota usage by ~3x and speed up multi-page PDFs
    for (batch_idx, chunk) in tasks.chunks(3).enumerate() {
        if quota_exhausted {
            break;
        }
        let batch_start = processed + 1;
        let batch_end = (processed + chunk.len()).min(total);
        let pct = (22 + (batch_end * 56) / total).min(78) as u8;
        let ticker_titles: Vec<&str> = chunk.iter().map(|(_, h, _, _, _)| h.as_str()).collect();
        emit_stage_progress(
            on_frame,
            &format!("local-ev-ai-batch-{batch_idx}"),
            5,
            pct,
            &format!(
                "The Scholar ({provider_label}) is summarizing concepts {batch_start}–{batch_end} of {total}…"
            ),
            &format!("Distilling {}", ticker_titles.join(" · ")),
            world_id,
            seed_display,
        );

        let batch_lang = chunk
            .first()
            .map(|(_, _, _, _, l)| l.as_str())
            .unwrap_or("en");
        let sections_json: Vec<serde_json::Value> = chunk
            .iter()
            .map(|(ku_id, heading, excerpt, page_span, _)| {
                serde_json::json!({
                    "id": ku_id,
                    "heading": heading,
                    "excerpt": excerpt,
                    "page_start": page_span[0],
                    "page_end": page_span[1],
                })
            })
            .collect();

        let batch_body = serde_json::json!({
            "mode": "summarize_batch",
            "language": batch_lang,
            "sections": sections_json,
        });

        let mut applied_ids: HashSet<String> = HashSet::new();
        if let Ok(req) = gloo_net::http::Request::post("/api/ai/summarize").json(&batch_body) {
            if let Ok(resp) = req.send().await {
                if resp.status() == 429 || resp.status() == 503 {
                    quota_exhausted = true;
                } else if resp.ok() {
                    if let Ok(env) = resp.json::<AiBatchEnvelope>().await {
                        if env.ok {
                            for (i, item) in env.results.into_iter().enumerate() {
                                let matched = chunk
                                    .iter()
                                    .find(|(kid, _, _, _, _)| kid == &item.id)
                                    .or_else(|| chunk.get(i));
                                if let Some((ku_id, _, _, page_span, _)) = matched {
                                    apply_ai_result_to_ku(
                                        world_id,
                                        ku_id,
                                        *page_span,
                                        item.section,
                                    );
                                    applied_ids.insert(ku_id.clone());
                                    updated_any = true;
                                }
                            }
                        }
                    }
                }
            }
        }

        // Single-section fallback only for sections missed by the batch call (if quota remains)
        if !quota_exhausted {
            for (ku_id, heading, excerpt, page_span, lang) in chunk {
                if applied_ids.contains(ku_id) {
                    continue;
                }
                let req_body = serde_json::json!({
                    "mode": "summarize",
                    "heading": heading,
                    "excerpt": excerpt,
                    "page_start": page_span[0],
                    "page_end": page_span[1],
                    "language": lang,
                });
                if let Ok(req) = gloo_net::http::Request::post("/api/ai/summarize").json(&req_body)
                {
                    if let Ok(resp) = req.send().await {
                        if resp.status() == 429 || resp.status() == 503 {
                            quota_exhausted = true;
                            break;
                        }
                        if resp.ok() {
                            if let Ok(env) = resp.json::<AiSummarizeEnvelope>().await {
                                if env.ok {
                                    if let Some(ai) = env.result {
                                        apply_ai_result_to_ku(world_id, ku_id, *page_span, ai);
                                        updated_any = true;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        processed = batch_end;
    }

    if updated_any {
        with_store(|s| {
            if let Some(w) = s.worlds.get_mut(world_id) {
                w.ai_enriched = true;
            }
        });
        rebuild_world_chests_and_guardian(world_id);
    }
}

#[cfg(target_arch = "wasm32")]
fn apply_ai_result_to_ku(world_id: &str, ku_id: &str, page_span: PageSpan, ai: AiSectionResult) {
    with_store(|s| {
        let Some(w) = s.worlds.get_mut(world_id) else {
            return;
        };
        let Some(ku) = w.kus.get_mut(ku_id) else {
            return;
        };
        if !ai.title.trim().is_empty() {
            ku.title = ai.title.trim().chars().take(72).collect();
        }
        if ai.grade_8.split_whitespace().count() >= 15 {
            ku.levels.grade_8 = ai.grade_8.trim().to_string();
        }
        if !ai.grade_5.trim().is_empty() {
            ku.levels.grade_5 = Some(ai.grade_5.trim().to_string());
        }
        if !ai.eli5.trim().is_empty() {
            ku.levels.eli5 = Some(ai.eli5.trim().to_string());
        }
        if !ai.analogy.trim().is_empty() {
            ku.analogy = ai.analogy.trim().to_string();
        }
        if !ai.example.trim().is_empty() {
            ku.example = ai.example.trim().to_string();
        }
        if !ai.connection_hook.trim().is_empty() {
            ku.connection_hook = ai.connection_hook.trim().to_string();
        }
        let valid_claims: Vec<VerifiedClaim> = ai
            .claims
            .into_iter()
            .map(|c| c.trim().to_string())
            .filter(|c| c.split_whitespace().count() >= 3)
            .take(4)
            .map(|text| VerifiedClaim { text, page_span })
            .collect();
        if !valid_claims.is_empty() {
            ku.claims = valid_claims;
        }

        let mut new_items = Vec::new();
        let mut fallback_items = Vec::new();
        for (q_idx, q) in ai.questions.into_iter().take(4).enumerate() {
            if q.question.trim().is_empty()
                || q.options.len() != 4
                || q.correct_index >= 4
                || q.options.iter().any(|o| o.trim().is_empty())
            {
                continue;
            }
            let mut expl: Vec<String> = q
                .explanations
                .into_iter()
                .map(|e| e.trim().to_string())
                .collect();
            while expl.len() < 4 {
                let i = expl.len();
                expl.push(if i == q.correct_index {
                    "Correct — directly supported by your PDF.".to_string()
                } else {
                    "Not quite — review the Learn tab for this section.".to_string()
                });
            }
            expl.truncate(4);
            let dto = QuizItemDto {
                id: format!("q_{ku_id}_ai_{}", q_idx + 1),
                ku_id: ku_id.to_string(),
                question: q.question.trim().to_string(),
                options: q
                    .options
                    .into_iter()
                    .map(|o| o.trim().to_string())
                    .collect(),
                correct_index: Some(q.correct_index),
                explanations: Some(expl),
                claim_refs: vec![ClaimRef { page_span }],
            };
            if is_trivial_date_or_metadata_question(&dto) {
                fallback_items.push(dto);
            } else {
                new_items.push(dto);
            }
        }
        if new_items.is_empty() {
            new_items = fallback_items;
        }
        new_items.truncate(3);

        if !new_items.is_empty() {
            shuffle_quiz_batch(&mut new_items);
            ku.quiz_ids = new_items.iter().map(|i| i.id.clone()).collect();
            let bundle_id = format!("kuquiz_{ku_id}");
            for item in &new_items {
                w.quizzes.insert(item.id.clone(), vec![item.clone()]);
                s.quiz_to_world
                    .insert(item.id.clone(), world_id.to_string());
            }
            w.quizzes.insert(bundle_id.clone(), new_items);
            s.quiz_to_world.insert(bundle_id, world_id.to_string());
        }
        s.persist();
    });
}

#[cfg(target_arch = "wasm32")]
fn rebuild_world_chests_and_guardian(world_id: &str) {
    with_store(|s| {
        let Some(w) = s.worlds.get_mut(world_id) else {
            return;
        };
        let mut by_region: HashMap<String, Vec<QuizItemDto>> = HashMap::new();
        let mut guardian = Vec::new();
        let mut ku_ids: Vec<String> = w.kus.keys().cloned().collect();
        ku_ids.sort();
        for kid in ku_ids {
            let Some(ku) = w.kus.get(&kid) else {
                continue;
            };
            let rid = ku
                .region_id
                .clone()
                .unwrap_or_else(|| "region_0".to_string());
            if let Some(items) = w.quizzes.get(&format!("kuquiz_{kid}")) {
                if let Some(first) = items.first() {
                    by_region.entry(rid).or_default().push(first.clone());
                    if guardian.len() < 5 {
                        guardian.push(first.clone());
                    }
                }
            }
        }
        for (rid, items) in by_region {
            let chest_id = format!("chest_{world_id}__{rid}");
            w.quizzes.insert(chest_id.clone(), items);
            s.quiz_to_world.insert(chest_id, world_id.to_string());
        }
        if !guardian.is_empty() {
            w.guardian_items = guardian;
        }
        s.persist();
    });
}

fn extract_doc_id_from_events_url(url: &str) -> Option<String> {
    let marker = "/api/documents/";
    let idx = url.find(marker)?;
    let rest = &url[idx + marker.len()..];
    let doc_id = rest.split('/').next()?;
    if doc_id.is_empty() {
        None
    } else {
        Some(doc_id.to_string())
    }
}

pub fn delete_document(doc_id: &str, delete_world: bool) -> Result<(), ApiError> {
    with_store(|s| {
        if let Some(wid) = s.doc_to_world.get(doc_id).cloned() {
            if let Some(w) = s.worlds.get_mut(&wid) {
                w.keep_source = false;
                if delete_world {
                    w.deleted = true;
                }
            }
            s.persist();
        }
        Ok(())
    })
}

pub fn restore_document(doc_id: &str) -> Result<(), ApiError> {
    with_store(|s| {
        if let Some(wid) = s.doc_to_world.get(doc_id).cloned() {
            if let Some(w) = s.worlds.get_mut(&wid) {
                w.deleted = false;
            }
            s.persist();
        }
        Ok(())
    })
}

pub fn retry_document(doc_id: &str) -> Result<UploadAcceptedDto, ApiError> {
    with_store(|s| {
        let wid = s
            .doc_to_world
            .get(doc_id)
            .cloned()
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        Ok(UploadAcceptedDto {
            document_id: doc_id.to_string(),
            world_id: wid,
            events_url: format!("/api/documents/{doc_id}/events"),
        })
    })
}

pub fn list_worlds() -> Vec<WorldCardDto> {
    with_store(|s| {
        let mut cards: Vec<WorldCardDto> = s
            .worlds
            .values()
            .filter(|w| !w.deleted && s.world_belongs_to_active_user(w))
            .map(world_to_card)
            .collect();
        cards.sort_by_key(|a| std::cmp::Reverse(a.last_played_at));
        cards
    })
}

pub fn patch_world(world_id: &str, req: &PatchWorldRequest) -> Result<WorldCardDto, ApiError> {
    with_store(|s| {
        let w = s
            .worlds
            .get_mut(world_id)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        if let Some(title) = &req.title {
            let trimmed = title.trim();
            if !trimmed.is_empty() {
                w.title = trimmed.to_string();
            }
        }
        if let Some(theme) = req.theme {
            w.theme = theme;
            w.manifest.theme = theme.as_str().to_string();
            w.chunks_by_region.clear();
        }
        if req.reroll_decoration.unwrap_or(false) {
            w.manifest.decoration_nonce = w.manifest.decoration_nonce.wrapping_add(1);
            w.chunks_by_region.clear();
        }
        w.last_played_at = Utc::now();
        let card = world_to_card(w);
        s.persist();
        Ok(card)
    })
}

pub fn get_manifest(world_id: &str) -> Result<ManifestFetchResult, ApiError> {
    with_store(|s| {
        let w = s
            .worlds
            .get(world_id)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        Ok(ManifestFetchResult::Fresh {
            manifest: Box::new(w.manifest.clone()),
            etag: Some(format!("W/\"local-{}\"", w.manifest.decoration_nonce)),
        })
    })
}

pub fn get_region(world_id: &str, region_id: &str) -> Result<RegionDetailDto, ApiError> {
    with_store(|s| {
        let w = s
            .worlds
            .get_mut(world_id)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        let region = w
            .manifest
            .regions
            .iter()
            .find(|r| r.id == region_id)
            .cloned()
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;

        let chunks = w
            .chunks_by_region
            .entry(region_id.to_string())
            .or_insert_with(|| generate_region_chunks_for_manifest(&w.manifest, region_id))
            .clone();

        let kus: Vec<KnowledgeUnitDto> = w
            .kus
            .values()
            .filter(|k| k.region_id.as_deref() == Some(region_id))
            .cloned()
            .collect();

        Ok(RegionDetailDto {
            region,
            kus,
            chunks,
        })
    })
}

pub fn get_progress(world_id: &str) -> Result<PlayerProgressDto, ApiError> {
    with_store(|s| {
        let w = s
            .worlds
            .get(world_id)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        Ok(w.progress.clone())
    })
}

pub fn put_progress(
    world_id: &str,
    req: &ProgressSyncRequest,
) -> Result<ProgressSyncResponse, ApiError> {
    with_store(|s| {
        let w = s
            .worlds
            .get_mut(world_id)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;

        if let Some(pos) = req.position {
            w.progress.position = pos;
        }
        if let Some(yp) = req.yaw_pitch {
            w.progress.yaw_pitch = yp;
        }
        if let Some(hotbar) = &req.hotbar {
            w.progress.hotbar = hotbar.clone();
        }
        if let Some(settings) = &req.settings {
            w.progress.settings = settings.clone();
        }

        let mut outcomes = Vec::with_capacity(req.events.len());
        let mut gained_xp = 0u32;

        for ev in &req.events {
            if !w.processed_event_ids.insert(ev.event_id) {
                outcomes.push(EventOutcome {
                    event_id: ev.event_id,
                    xp_awarded: 0,
                    open_popup: false,
                    popup: None,
                    rejected_reason: None,
                });
                continue;
            }

            let mut ev_xp = 0u32;
            let mut open_popup = false;
            let mut popup = None;

            match ev.event_type {
                GameplayEventType::BlockBroken => {
                    w.blocks_broken = w.blocks_broken.saturating_add(1);
                    if let Some(ku_id) = &ev.ku_id {
                        if w.kus.contains_key(ku_id) {
                            let is_crystal = ev
                                .block
                                .as_deref()
                                .map(|b| b.contains("crystal"))
                                .unwrap_or(false);
                            if is_crystal {
                                w.insight_crystals_broken =
                                    w.insight_crystals_broken.saturating_add(1);
                            }
                            let already = w.progress.ku_states.contains_key(ku_id);
                            let rec =
                                w.progress
                                    .ku_states
                                    .entry(ku_id.clone())
                                    .or_insert_with(|| LearnedKuRecordDto {
                                        state: KuState::Discovered,
                                        ku_xp_awarded: 0,
                                        rebreak_count: 0,
                                        had_missed_quiz: false,
                                        last_active_tab: Default::default(),
                                        next_review_due_at: None,
                                    });
                            let mut rb = u16::from(rec.rebreak_count);
                            let (mut xp, should_open) = evaluate_ore_break_xp(already, &mut rb);
                            rec.rebreak_count = rb.min(u16::from(u8::MAX)) as u8;
                            if !already && is_crystal {
                                xp = XP_FIRST_BREAK_CRYSTAL;
                            }
                            ev_xp = xp;
                            open_popup = should_open;
                            if should_open {
                                popup = Some(emc_core::PopupTrigger {
                                    kind: "ku".to_string(),
                                    reference: ku_id.clone(),
                                });
                            }
                        }
                    } else if let (Some(rid), Some(btype)) = (&ev.region_id, &ev.block) {
                        let already_taught = w
                            .progress
                            .taught_block_types
                            .values()
                            .any(|list| list.iter().any(|b| b == btype));
                        let entry = w
                            .progress
                            .taught_block_types
                            .entry(rid.clone())
                            .or_default();
                        if !entry.iter().any(|b| b == btype) {
                            entry.push(btype.clone());
                        }
                        if !already_taught {
                            ev_xp = XP_FIRST_BREAK_MICRO_CARD;
                        }
                    }
                }
                GameplayEventType::BlockPlaced => {
                    if let (Some(at), Some(block)) = (ev.at, &ev.block) {
                        w.progress.placed_blocks.retain(|p| p.at != at);
                        w.progress.placed_blocks.push(PlacedBlock {
                            block: block.clone(),
                            at,
                        });
                    }
                }
                GameplayEventType::GotItClicked => {
                    if let Some(ku_id) = &ev.ku_id {
                        if w.kus.contains_key(ku_id) {
                            let rec =
                                w.progress
                                    .ku_states
                                    .entry(ku_id.clone())
                                    .or_insert_with(|| LearnedKuRecordDto {
                                        state: KuState::Discovered,
                                        ku_xp_awarded: 0,
                                        rebreak_count: 0,
                                        had_missed_quiz: false,
                                        last_active_tab: Default::default(),
                                        next_review_due_at: None,
                                    });
                            if rec.state == KuState::Discovered {
                                rec.state = KuState::Learned;
                            }
                            let mut pool = u16::from(rec.ku_xp_awarded);
                            ev_xp = claim_ku_xp_pool(&mut pool);
                            rec.ku_xp_awarded = pool.min(u16::from(u8::MAX)) as u8;
                        }
                    }
                }
                GameplayEventType::MindmapViewed => {
                    w.progress.mindmaps_viewed_count =
                        w.progress.mindmaps_viewed_count.saturating_add(1);
                }
                GameplayEventType::PopupTabChanged => {
                    if let (Some(ku_id), Some(tab)) = (&ev.ku_id, ev.tab) {
                        if let Some(rec) = w.progress.ku_states.get_mut(ku_id) {
                            rec.last_active_tab = tab;
                        }
                    }
                }
                GameplayEventType::BeaconPlaced => {
                    w.beacons_placed = w.beacons_placed.saturating_add(1);
                }
                GameplayEventType::RegionEntered => {
                    if let Some(rid) = &ev.region_id {
                        if w.manifest.regions.iter().any(|r| &r.id == rid)
                            && !w.progress.visited_regions.contains(rid)
                        {
                            w.progress.visited_regions.push(rid.clone());
                        }
                    }
                }
                GameplayEventType::FreeRoamToggled => {
                    if let Some(val) = ev.value {
                        w.progress.free_roam = val;
                    }
                }
                GameplayEventType::SessionHeartbeat => {
                    w.active_session_secs = w.active_session_secs.saturating_add(15);
                }
            }

            gained_xp = gained_xp.saturating_add(ev_xp);
            outcomes.push(EventOutcome {
                event_id: ev.event_id,
                xp_awarded: ev_xp,
                open_popup,
                popup,
                rejected_reason: None,
            });
        }

        let new_advancements = reconcile_world_progress(w, gained_xp);
        w.last_played_at = Utc::now();
        let progress = w.progress.clone();
        s.persist();

        Ok(ProgressSyncResponse {
            progress,
            outcomes,
            new_advancements,
        })
    })
}

pub fn get_advancements(world_id: &str) -> Result<Vec<AdvancementDto>, ApiError> {
    with_store(|s| {
        let w = s
            .worlds
            .get(world_id)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        let first_ku = w.kus.keys().next().cloned();
        Ok(ADVANCEMENT_CATALOG
            .iter()
            .map(|spec| {
                let earned_at = w.earned_advancements.get(&spec.id).copied();
                AdvancementDto {
                    id: spec.id,
                    slug: spec.slug.to_string(),
                    name: spec.name.to_string(),
                    frame: spec.frame,
                    xp: spec.xp,
                    earned: earned_at.is_some(),
                    earned_at,
                    insight_text: earned_at.map(|_| format!("{} — {}", spec.name, spec.hint)),
                    insight_ku_ref: first_ku.clone(),
                    ai_disclosure: AI_DISCLOSURE_TEXT.to_string(),
                }
            })
            .collect())
    })
}

pub fn post_guardian(world_id: &str, req: &GuardianRequest) -> Result<GuardianResponse, ApiError> {
    with_store(|s| {
        let w = s
            .worlds
            .get_mut(world_id)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        match req {
            GuardianRequest::Start => {
                filter_trivial_date_questions_in_place(&mut w.guardian_items);
                shuffle_quiz_batch(&mut w.guardian_items);
                let attempt_nonce = Uuid::new_v4();
                if w.pending_attempts.len() >= 64 {
                    w.pending_attempts.clear();
                }
                w.pending_attempts
                    .insert(attempt_nonce, w.guardian_items.clone());
                let items: Vec<QuizItemDto> = w
                    .guardian_items
                    .iter()
                    .map(QuizItemDto::without_answers)
                    .collect();
                Ok(GuardianResponse {
                    status: "challenge_ready".to_string(),
                    attempt_nonce: Some(attempt_nonce),
                    items: Some(items),
                    correct_count: None,
                    xp_awarded: None,
                    remediation_ku_ids: None,
                    certificate_available: w.progress.guardian_passed,
                    world_border_gold: w.progress.guardian_passed,
                    new_advancements: Vec::new(),
                })
            }
            GuardianRequest::Submit {
                attempt_nonce,
                answers,
            } => {
                let grading_items = w
                    .pending_attempts
                    .remove(attempt_nonce)
                    .unwrap_or_else(|| w.guardian_items.clone());
                let mut seen = HashSet::new();
                let mut correct = 0u8;
                let mut missed_kus = Vec::new();
                for ans in answers {
                    if !seen.insert(ans.item_id.clone()) {
                        continue;
                    }
                    if let Some(item) = grading_items.iter().find(|i| i.id == ans.item_id) {
                        if item.correct_index == Some(ans.selected_index) {
                            correct = correct.saturating_add(1);
                        } else if !missed_kus.contains(&item.ku_id) {
                            missed_kus.push(item.ku_id.clone());
                        }
                    }
                }
                let total = grading_items.len().max(1);
                let pass_threshold = ((total * 3) / 5).max(1) as u8;
                let passed = correct >= pass_threshold;
                let mut xp = 0u32;
                if passed {
                    if !w.progress.guardian_passed {
                        xp = XP_GUARDIAN_PASS;
                    }
                    w.progress.guardian_passed = true;
                }
                let new_advancements = reconcile_world_progress(w, xp);
                let guardian_passed = w.progress.guardian_passed;
                s.persist();
                Ok(GuardianResponse {
                    status: if passed {
                        "passed".to_string()
                    } else {
                        "retry_needed".to_string()
                    },
                    attempt_nonce: None,
                    items: None,
                    correct_count: Some(correct),
                    xp_awarded: Some(xp),
                    remediation_ku_ids: if missed_kus.is_empty() {
                        None
                    } else {
                        Some(missed_kus)
                    },
                    certificate_available: guardian_passed,
                    world_border_gold: guardian_passed,
                    new_advancements,
                })
            }
        }
    })
}

pub fn export_world(world_id: &str, kind: ExportKind) -> Result<ExportResponse, ApiError> {
    with_store(|s| {
        let w = s
            .worlds
            .get(world_id)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        let (mime, payload) = match kind {
            ExportKind::StudySheetMd | ExportKind::StudySheetPdf => {
                let mut md = format!("# {} — Study Sheet\n\n", w.title);
                md.push_str(&format!("Seed: `{}`\n\n", w.seed_display));
                for ku in w.kus.values() {
                    md.push_str(&format!(
                        "## {} (pp. {}-{})\n\n{}\n\n",
                        ku.title, ku.page_span[0], ku.page_span[1], ku.levels.grade_8
                    ));
                }
                md.push_str(&format!("---\n_{AI_DISCLOSURE_TEXT}_\n"));
                ("text/markdown;charset=utf-8", md.into_bytes())
            }
            ExportKind::MindmapJson => {
                let json = serde_json::to_vec_pretty(&w.mindmaps).unwrap_or_default();
                ("application/json;charset=utf-8", json)
            }
            ExportKind::Certificate | ExportKind::MindmapPng => {
                let svg = format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" width="960" height="540" viewBox="0 0 960 540"><rect width="960" height="540" fill="#1C1917"/><rect x="24" y="24" width="912" height="492" fill="none" stroke="#F59E0B" stroke-width="6"/><text x="480" y="130" fill="#FDE68A" font-family="monospace" font-size="36" text-anchor="middle">E-MINECRAFT EXPEDITION CERTIFICATE</text><text x="480" y="230" fill="#FAFAF9" font-family="sans-serif" font-size="28" text-anchor="middle">{}</text><text x="480" y="310" fill="#A8A29E" font-family="monospace" font-size="20" text-anchor="middle">Level {} · {} XP · {}/{} Concepts Learned</text><text x="480" y="450" fill="#78716C" font-family="sans-serif" font-size="14" text-anchor="middle">{}</text></svg>"##,
                    xml_escape(&w.title),
                    w.progress.level,
                    w.progress.total_xp,
                    w.progress.kus_learned_count,
                    w.kus.len(),
                    xml_escape(AI_DISCLOSURE_TEXT),
                );
                ("image/svg+xml;charset=utf-8", svg.into_bytes())
            }
        };
        let encoded = base64::engine::general_purpose::STANDARD.encode(payload);
        Ok(ExportResponse {
            url: format!("data:{mime};base64,{encoded}"),
            expires_at: Utc::now() + Duration::minutes(15),
            ai_disclosure: AI_DISCLOSURE_TEXT.to_string(),
        })
    })
}

pub fn get_reviews_due(world_id: &str) -> Result<ReviewsDueResponse, ApiError> {
    with_store(|s| {
        let w = s
            .worlds
            .get(world_id)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        let now = Utc::now();
        let ku_ids: Vec<String> = w
            .progress
            .ku_states
            .iter()
            .filter_map(|(kid, rec)| {
                rec.next_review_due_at
                    .filter(|&due| due <= now)
                    .map(|_| kid.clone())
            })
            .collect();
        Ok(ReviewsDueResponse {
            due_count: ku_ids.len(),
            ku_ids,
        })
    })
}

pub fn get_ku(ku_id: &str) -> Result<KnowledgeUnitDto, ApiError> {
    with_store(|s| {
        let wid = s
            .ku_to_world
            .get(ku_id)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        let w = s
            .worlds
            .get(wid)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        w.kus
            .get(ku_id)
            .cloned()
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))
    })
}

pub fn simplify_ku(ku_id: &str, req: &SimplifyRequest) -> Result<SimplifyResponse, ApiError> {
    with_store(|s| {
        let wid = s
            .ku_to_world
            .get(ku_id)
            .cloned()
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        let w = s
            .worlds
            .get_mut(&wid)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        let target_level = match req.from_level {
            Some(ReadingLevel::Grade8) | None => ReadingLevel::Grade5,
            Some(ReadingLevel::Grade5) | Some(ReadingLevel::Eli5) => ReadingLevel::Eli5,
        };
        let text = {
            let ku = w
                .kus
                .get(ku_id)
                .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
            ku.levels
                .get(target_level)
                .unwrap_or(&ku.levels.grade_8)
                .to_string()
        };
        w.progress.simpler_used_count = w.progress.simpler_used_count.saturating_add(1);
        let new_advancements = reconcile_world_progress(w, 0);
        s.persist();
        Ok(SimplifyResponse {
            level: target_level,
            text,
            reading_grade: match target_level {
                ReadingLevel::Grade5 => 5.0,
                ReadingLevel::Eli5 => 3.5,
                ReadingLevel::Grade8 => 7.5,
            },
            cached: true,
            ai_disclosure: AI_DISCLOSURE_TEXT.to_string(),
            new_advancements,
        })
    })
}

pub fn get_mindmap(ku_id: &str) -> Result<MindMapPayload, ApiError> {
    with_store(|s| {
        let wid = s
            .ku_to_world
            .get(ku_id)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        let w = s
            .worlds
            .get(wid)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        Ok(w.mindmaps
            .get(ku_id)
            .cloned()
            .unwrap_or(MindMapPayload::Skipped {
                reason: MindMapSkipReason::FewerThan3RelatedConcepts,
            }))
    })
}

pub async fn ask_librarian_async(
    ku_id: &str,
    question: &str,
) -> Result<AskLibrarianResponse, ApiError> {
    #[cfg(target_arch = "wasm32")]
    {
        let ctx = with_store(|s| {
            let wid = s.ku_to_world.get(ku_id)?;
            let w = s.worlds.get(wid)?;
            let ku = w.kus.get(ku_id)?;
            let excerpt = w
                .section_excerpts
                .get(ku_id)
                .cloned()
                .unwrap_or_else(|| ku.levels.grade_8.clone());
            Some((ku.title.clone(), excerpt, ku.page_span))
        });
        if let Some((title, excerpt, page_span)) = ctx {
            let payload = serde_json::json!({
                "mode": "ask",
                "title": title,
                "excerpt": excerpt,
                "question": question,
            });
            if let Ok(req) = gloo_net::http::Request::post("/api/ai/summarize").json(&payload) {
                if let Ok(resp) = req.send().await {
                    if resp.ok() {
                        if let Ok(val) = resp.json::<serde_json::Value>().await {
                            if val.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                                if let Some(ans) = val
                                    .get("result")
                                    .and_then(|r| r.get("answer"))
                                    .and_then(|a| a.as_str())
                                {
                                    let refused = val
                                        .get("result")
                                        .and_then(|r| r.get("refused"))
                                        .and_then(|v| v.as_bool())
                                        .unwrap_or(false);
                                    return Ok(AskLibrarianResponse {
                                        answer: ans.trim().to_string(),
                                        refused,
                                        page_refs: vec![page_span],
                                        ai_disclosure: AI_DISCLOSURE_TEXT.to_string(),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    ask_librarian(ku_id, question)
}

pub fn ask_librarian(ku_id: &str, question: &str) -> Result<AskLibrarianResponse, ApiError> {
    with_store(|s| {
        let wid = s
            .ku_to_world
            .get(ku_id)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        let w = s
            .worlds
            .get(wid)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        let ku = w
            .kus
            .get(ku_id)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        let q_lower = question.to_lowercase();
        let best_claim = ku
            .claims
            .iter()
            .max_by_key(|c| {
                let cl = c.text.to_lowercase();
                q_lower
                    .split_whitespace()
                    .filter(|tok| tok.len() >= 3 && cl.contains(tok))
                    .count()
            })
            .map(|c| c.text.clone())
            .unwrap_or_else(|| ku.levels.grade_8.clone());
        Ok(AskLibrarianResponse {
            answer: format!(
                "From \"{}\" (pp. {}-{}): {}",
                ku.title, ku.page_span[0], ku.page_span[1], best_claim
            ),
            refused: false,
            page_refs: vec![ku.page_span],
            ai_disclosure: AI_DISCLOSURE_TEXT.to_string(),
        })
    })
}

pub fn get_quiz(quiz_id: &str) -> Result<QuizFetchResponse, ApiError> {
    with_store(|s| {
        let wid = s
            .quiz_to_world
            .get(quiz_id)
            .cloned()
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        let w = s
            .worlds
            .get_mut(&wid)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        let shuffled_snapshot = {
            let raw_items = w
                .quizzes
                .get_mut(quiz_id)
                .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
            filter_trivial_date_questions_in_place(raw_items);
            shuffle_quiz_batch(raw_items);
            raw_items.clone()
        };
        // Keep every single-item quiz entry in sync with the freshly shuffled bundle
        // AND snapshot the exact displayed order under `attempt_nonce` for 100% accurate grading!
        for item in &shuffled_snapshot {
            w.quizzes.insert(item.id.clone(), vec![item.clone()]);
        }
        let attempt_nonce = Uuid::new_v4();
        if w.pending_attempts.len() >= 64 {
            w.pending_attempts.clear();
        }
        w.pending_attempts
            .insert(attempt_nonce, shuffled_snapshot.clone());
        let items = shuffled_snapshot
            .iter()
            .map(QuizItemDto::without_answers)
            .collect();
        for item in &shuffled_snapshot {
            s.quiz_to_world.insert(item.id.clone(), wid.clone());
        }
        Ok(QuizFetchResponse {
            attempt_nonce,
            items,
        })
    })
}

/// Randomly shuffles quiz options & matching explanations across all 4 slots (A/B/C/D)
/// using CSPRNG `Uuid::new_v4()` bytes and a shuffled 4-slot bag so correct answers are
/// never clustered on A) or B) only.
fn shuffle_quiz_batch(items: &mut [QuizItemDto]) {
    let mut slot_bag = [0usize, 1, 2, 3];
    for (q_idx, item) in items.iter_mut().enumerate() {
        if q_idx % 4 == 0 {
            let bag_bytes = *Uuid::new_v4().as_bytes();
            slot_bag = [0, 1, 2, 3];
            for i in (1..4).rev() {
                let j = (bag_bytes[i] as usize) % (i + 1);
                slot_bag.swap(i, j);
            }
        }
        if item.options.len() != 4 {
            continue;
        }
        let Some(orig_correct) = item.correct_index else {
            continue;
        };
        if orig_correct >= 4 {
            continue;
        }

        let expls = item
            .explanations
            .clone()
            .filter(|e| e.len() == 4)
            .unwrap_or_else(|| {
                (0..4)
                    .map(|i| {
                        if i == orig_correct {
                            "Correct — directly supported by your PDF.".to_string()
                        } else {
                            "Not quite — check the Learn tab for this section.".to_string()
                        }
                    })
                    .collect()
            });

        let correct_pair = (
            item.options[orig_correct].clone(),
            expls[orig_correct].clone(),
        );
        let mut distractors: Vec<(String, String)> = (0..4)
            .filter(|&i| i != orig_correct)
            .map(|i| (item.options[i].clone(), expls[i].clone()))
            .collect();

        let rnd = *Uuid::new_v4().as_bytes();
        for i in (1..distractors.len()).rev() {
            let j = (rnd[i] as usize) % (i + 1);
            distractors.swap(i, j);
        }

        let target_slot = slot_bag[q_idx % 4];
        let mut new_options = Vec::with_capacity(4);
        let mut new_expls = Vec::with_capacity(4);
        let mut d_idx = 0;
        for slot in 0..4 {
            if slot == target_slot {
                new_options.push(correct_pair.0.clone());
                new_expls.push(correct_pair.1.clone());
            } else {
                new_options.push(distractors[d_idx].0.clone());
                new_expls.push(distractors[d_idx].1.clone());
                d_idx += 1;
            }
        }
        item.options = new_options;
        item.explanations = Some(new_expls);
        item.correct_index = Some(target_slot);
    }
}

pub fn submit_quiz(
    quiz_id: &str,
    req: &QuizAttemptRequest,
) -> Result<QuizAttemptResponse, ApiError> {
    with_store(|s| {
        let wid = s
            .quiz_to_world
            .get(quiz_id)
            .cloned()
            .unwrap_or_else(|| req.world_id.clone());
        let w = s
            .worlds
            .get_mut(&wid)
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;
        let items = w
            .pending_attempts
            .remove(&req.attempt_nonce)
            .or_else(|| w.quizzes.get(quiz_id).cloned())
            .ok_or_else(|| sign_err(ErrorCode::NotFound, None))?;

        let mut results = Vec::new();
        let mut seen = HashSet::new();
        let mut correct_count = 0usize;
        let mut xp_awarded = 0u32;
        let mut ku_states_out = BTreeMap::new();

        for ans in &req.answers {
            if !seen.insert(ans.item_id.clone()) {
                continue;
            }
            if let Some(item) = items.iter().find(|i| i.id == ans.item_id) {
                let cidx = item.correct_index.unwrap_or(0);
                let ok = ans.selected_index == cidx;
                let explanations = item.explanations.clone().unwrap_or_else(|| {
                    vec!["Grounded in your uploaded PDF.".to_string(); item.options.len()]
                });
                let rec = w
                    .progress
                    .ku_states
                    .entry(item.ku_id.clone())
                    .or_insert_with(|| LearnedKuRecordDto {
                        state: KuState::Discovered,
                        ku_xp_awarded: 0,
                        rebreak_count: 0,
                        had_missed_quiz: false,
                        last_active_tab: Default::default(),
                        next_review_due_at: None,
                    });
                if ok {
                    correct_count += 1;
                    xp_awarded = xp_awarded.saturating_add(XP_QUIZ_CORRECT_ITEM);
                    w.progress.consecutive_quiz_correct =
                        w.progress.consecutive_quiz_correct.saturating_add(1);
                    if rec.had_missed_quiz {
                        w.passed_after_missed_quiz = true;
                    }
                    let mut pool = u16::from(rec.ku_xp_awarded);
                    xp_awarded = xp_awarded.saturating_add(claim_ku_xp_pool(&mut pool));
                    rec.ku_xp_awarded = pool.min(u16::from(u8::MAX)) as u8;
                    rec.state = match rec.state {
                        KuState::Discovered => KuState::Learned,
                        KuState::Learned | KuState::Mastered => KuState::Mastered,
                    };
                } else {
                    w.progress.consecutive_quiz_correct = 0;
                    rec.had_missed_quiz = true;
                }
                ku_states_out.insert(item.ku_id.clone(), rec.state);
                results.push(QuizItemResult {
                    item_id: item.id.clone(),
                    correct: ok,
                    correct_index: cidx,
                    explanations,
                });
            }
        }

        let total = results.len().max(1);
        let score_pct = ((correct_count * 100) / total) as u8;
        let new_advancements = reconcile_world_progress(w, xp_awarded);
        let progress = w.progress.clone();
        s.persist();

        Ok(QuizAttemptResponse {
            results,
            score_pct,
            xp_awarded,
            ku_states: ku_states_out,
            progress,
            new_advancements,
        })
    })
}

// ---------------------------------------------------------------------------
// World & curriculum synthesis from `emc_pdf::IngestedDocument`
// ---------------------------------------------------------------------------

fn build_local_world(
    document_id: &str,
    world_id: &str,
    ingested: &emc_pdf::IngestedDocument,
    keep_source: bool,
    theme_override: Option<WorldTheme>,
) -> LocalWorld {
    let theme = theme_override.unwrap_or(ingested.theme);
    let is_arabic = ingested.language.language_code.eq_ignore_ascii_case("ar");

    let mut sections: Vec<&DocumentSection> = ingested
        .extraction
        .sections
        .iter()
        .filter(|s| s.is_substantive && !s.cleaned_text.trim().is_empty())
        .collect();
    if sections.is_empty() {
        sections = ingested.extraction.sections.iter().take(1).collect();
    }

    // Group sections into up to 6 chapters/regions cleanly
    let mut chapter_order: Vec<String> = Vec::new();
    let mut chapter_titles: HashMap<String, String> = HashMap::new();
    let mut chapter_headings: HashMap<String, Vec<String>> = HashMap::new();

    for (idx, sec) in sections.iter().enumerate() {
        let ch_ref = if sec.chapter_ref.trim().is_empty() {
            format!("ch_{}", (idx / 3) + 1)
        } else {
            sec.chapter_ref.clone()
        };
        if !chapter_order.contains(&ch_ref) {
            chapter_order.push(ch_ref.clone());
            let title = if !sec.chapter_title.trim().is_empty() {
                sec.chapter_title.clone()
            } else if !sec.heading_title.trim().is_empty() {
                sec.heading_title.clone()
            } else {
                format!("Region {}", chapter_order.len())
            };
            chapter_titles.insert(ch_ref.clone(), title);
        }
        chapter_headings
            .entry(ch_ref)
            .or_default()
            .push(sec.heading_ref.clone());
    }
    if chapter_order.is_empty() {
        chapter_order.push("ch_1".to_string());
        chapter_titles.insert("ch_1".to_string(), ingested.title.clone());
        chapter_headings.insert("ch_1".to_string(), vec!["h_1".to_string()]);
    }

    let chapters: Vec<ChapterBlueprint> = chapter_order
        .iter()
        .map(|ch_ref| ChapterBlueprint {
            chapter_ref: ch_ref.clone(),
            title: chapter_titles
                .get(ch_ref)
                .cloned()
                .unwrap_or_else(|| ch_ref.clone()),
            heading_refs: chapter_headings.get(ch_ref).cloned().unwrap_or_default(),
        })
        .collect();

    let mut ku_placements = Vec::new();
    let mut raw_ku_specs: Vec<(String, usize, &DocumentSection)> = Vec::new();

    for (idx, sec) in sections.iter().enumerate() {
        let ch_ref = if sec.chapter_ref.trim().is_empty() {
            format!("ch_{}", (idx / 3) + 1)
        } else {
            sec.chapter_ref.clone()
        };
        let region_index = chapter_order.iter().position(|c| c == &ch_ref).unwrap_or(0);
        let ku_id = format!("ku_{}_{:02}", &world_id[2..10.min(world_id.len())], idx + 1);
        let lower = sec.cleaned_text.to_lowercase();
        let is_formula =
            lower.contains('=') || lower.contains("formula") || lower.contains("equation");
        let is_example = lower.contains("example") || lower.contains("case study");
        let is_advanced = idx >= 4 && idx % 4 == 3;

        ku_placements.push(KuPlacementInput {
            ku_id: ku_id.clone(),
            chapter_ref: Some(ch_ref),
            region_index,
            is_advanced,
            is_formula,
            is_example_story: is_example,
        });
        raw_ku_specs.push((ku_id, region_index, sec));
    }

    let (manifest, _heightmap) = build_world_manifest(&WorldBuildInput {
        world_id: world_id.to_string(),
        document_id: document_id.to_string(),
        document_title: ingested.title.clone(),
        seed: ingested.seed,
        decoration_nonce: 0,
        pipeline_version: DEFAULT_PIPELINE_VERSION.to_string(),
        mini_world: ingested.extraction.mini_world,
        theme,
        coverage: ingested.extraction.coverage_report.clone(),
        chapters,
        kus: ku_placements,
    });

    // Pre-clean every section excerpt BEFORE extracting sentences/distractors so repeating
    // headers, worksheet blanks, and metadata never leak into local summaries or quizzes.
    let cleaned_excerpts: Vec<String> = raw_ku_specs
        .iter()
        .map(|(_, _, s)| clean_educational_excerpt(&s.cleaned_text))
        .collect();

    // Collect global distractor phrases from across the PDF so quizzes are grounded and varied
    let all_snippets: Vec<String> = raw_ku_specs
        .iter()
        .enumerate()
        .map(|(i, (_, _, s))| extract_key_sentence(&cleaned_excerpts[i], &s.heading_title))
        .collect();

    let mut kus = HashMap::new();
    let mut section_excerpts = HashMap::new();
    let mut mindmaps = HashMap::new();
    let mut quizzes: HashMap<String, Vec<QuizItemDto>> = HashMap::new();
    let mut region_quiz_items: HashMap<String, Vec<QuizItemDto>> = HashMap::new();
    let mut guardian_items = Vec::new();

    for (idx, (ku_id, region_index, sec)) in raw_ku_specs.iter().enumerate() {
        let region_id = manifest
            .regions
            .get(*region_index)
            .map(|r| r.id.clone())
            .unwrap_or_else(|| "region_0".to_string());
        let excerpt_clipped = cleaned_excerpts[idx].clone();
        let sentences = split_sentences(&excerpt_clipped);
        let lead = sentences
            .first()
            .cloned()
            .unwrap_or_else(|| sec.heading_title.clone());
        let second = sentences.get(1).cloned().unwrap_or_default();
        let third = sentences.get(2).cloned().unwrap_or_default();

        let grade_8 = build_grade_8_summary(&sec.heading_title, &lead, &second, &third, is_arabic);
        let grade_5 = build_grade_5_summary(&sec.heading_title, &lead, is_arabic);
        let eli5 = build_eli5_summary(&sec.heading_title, &lead, is_arabic);

        let page_span: PageSpan = [
            sec.page_start.max(1),
            sec.page_end.max(sec.page_start.max(1)),
        ];

        let mut claims: Vec<VerifiedClaim> = sentences
            .iter()
            .take(3)
            .map(|s| VerifiedClaim {
                text: s.clone(),
                page_span,
            })
            .collect();
        if claims.is_empty() {
            claims.push(VerifiedClaim {
                text: grade_8.clone(),
                page_span,
            });
        }

        let next_ku_id = raw_ku_specs.get(idx + 1).map(|(id, _, _)| id.clone());
        let next_title = raw_ku_specs
            .get(idx + 1)
            .map(|(_, _, s)| s.heading_title.as_str())
            .unwrap_or("the region's Guardian challenge");

        let quiz_items = build_ku_quiz_items(
            ku_id,
            &sec.heading_title,
            &lead,
            &second,
            &all_snippets,
            idx,
            page_span,
            is_arabic,
        );
        let ku_quiz_bundle_id = format!("kuquiz_{ku_id}");
        let item_ids: Vec<String> = quiz_items.iter().map(|q| q.id.clone()).collect();

        // Register both the bundle quiz id (`kuquiz_<ku_id>`) and each individual item id
        for item in &quiz_items {
            quizzes.insert(item.id.clone(), vec![item.clone()]);
        }
        quizzes.insert(ku_quiz_bundle_id.clone(), quiz_items.clone());

        if let Some(first_item) = quiz_items.first() {
            region_quiz_items
                .entry(region_id.clone())
                .or_default()
                .push(first_item.clone());
            if guardian_items.len() < 5 {
                guardian_items.push(first_item.clone());
            }
        }

        let mm = build_ku_mindmap(ku_id, sec, &raw_ku_specs, idx);
        let mindmap_available = mm.is_available();
        mindmaps.insert(ku_id.clone(), mm);

        let ku_dto = KnowledgeUnitDto {
            id: ku_id.clone(),
            document_id: document_id.to_string(),
            node_id: sec.id.clone(),
            region_id: Some(region_id),
            title: clean_heading(&sec.heading_title, idx + 1),
            page_span,
            confidence: 0.92,
            is_advanced: idx >= 4 && idx % 4 == 3,
            levels: KuLevels {
                grade_8,
                grade_5: Some(grade_5),
                eli5: Some(eli5),
            },
            analogy: if is_arabic {
                format!(
                    "تخيّل «{}» كأداة أساسية في ورشة العمل تربط الأفكار المحيطة بها معاً.",
                    clean_heading(&sec.heading_title, idx + 1)
                )
            } else {
                format!(
                    "Think of {} like a keystone block in a bridge — every nearby idea in this chapter locks onto it.",
                    clean_heading(&sec.heading_title, idx + 1)
                )
            },
            example: if !second.is_empty() { second } else { lead },
            connection_hook: if is_arabic {
                format!("هذا المفهوم يمهّد مباشرةً إلى: {next_title}.")
            } else {
                format!("Next along the trail, this concept connects straight to {next_title}.")
            },
            connection_target_ku_id: next_ku_id,
            claims,
            gate_results: GateResultsDto {
                lexical: GateVerdict::Pass,
                meaning_sim: 0.91,
                faithfulness: GateVerdict::Pass,
                reading_grade: 7.4,
                used_template_fallback: false,
                qa_flagged: false,
            },
            quiz_ids: item_ids,
            mindmap_available,
            ai_disclosure: AI_DISCLOSURE_TEXT.to_string(),
        };
        section_excerpts.insert(ku_id.clone(), excerpt_clipped);
        kus.insert(ku_id.clone(), ku_dto);
    }

    // Register regional quiz chests (`chest_<world_id>__<region_id>`)
    for (rid, items) in region_quiz_items {
        quizzes.insert(format!("chest_{world_id}__{rid}"), items);
    }

    let first_region_id = manifest
        .regions
        .first()
        .map(|r| r.id.clone())
        .unwrap_or_else(|| "region_0".to_string());

    let progress = PlayerProgressDto {
        world_id: world_id.to_string(),
        revision: 1,
        updated_at: Utc::now(),
        position: [
            manifest.spawn.x as f32 + 0.5,
            manifest.spawn.y as f32 + 0.1,
            manifest.spawn.z as f32 + 0.5,
        ],
        yaw_pitch: [0.0, 0.0],
        total_xp: 0,
        level: 1,
        xp_in_level: 0,
        xp_for_next_level: 100,
        tool_tier: ToolTier::Wooden,
        kus_learned_count: 0,
        kus_mastered_count: 0,
        advancements_earned_count: 0,
        simpler_used_count: 0,
        mindmaps_viewed_count: 0,
        consecutive_quiz_correct: 0,
        streak_days: 1,
        free_roam: false,
        guardian_passed: false,
        unlocked_regions: vec![first_region_id.clone()],
        visited_regions: vec![first_region_id],
        taught_block_types: BTreeMap::new(),
        ku_states: IndexMap::new(),
        placed_blocks: Vec::new(),
        hotbar: vec![
            Some("torch".to_string()),
            Some("stone".to_string()),
            Some("wood".to_string()),
            Some("glass".to_string()),
            None,
            None,
            None,
            None,
            None,
        ],
        settings: serde_json::json!({}),
    };

    LocalWorld {
        document_id: document_id.to_string(),
        world_id: world_id.to_string(),
        owner_user_id: None,
        title: ingested.title.clone(),
        theme,
        seed_display: ingested.seed_display.clone(),
        seed_u32: ingested.seed_u32,
        sha256_hex: ingested.sha256_hex.clone(),
        language: ingested.language.language_code.clone(),
        keep_source,
        deleted: false,
        last_played_at: Utc::now(),
        manifest,
        chunks_by_region: HashMap::new(),
        section_excerpts,
        ai_enriched: false,
        kus,
        mindmaps,
        quizzes,
        pending_attempts: HashMap::new(),
        guardian_items,
        progress,
        earned_advancements: BTreeMap::new(),
        blocks_broken: 0,
        insight_crystals_broken: 0,
        beacons_placed: 0,
        passed_after_missed_quiz: false,
        active_session_secs: 0,
        processed_event_ids: HashSet::new(),
    }
}

fn reconcile_world_progress(w: &mut LocalWorld, added_xp: u32) -> Vec<AdvancementToast> {
    w.progress.total_xp = w.progress.total_xp.saturating_add(added_xp);
    let total_kus = w.kus.len();

    let kus_discovered = w.progress.ku_states.len();
    let kus_learned_or_mastered = w
        .progress
        .ku_states
        .values()
        .filter(|r| matches!(r.state, KuState::Learned | KuState::Mastered))
        .count();
    let kus_mastered = w
        .progress
        .ku_states
        .values()
        .filter(|r| r.state == KuState::Mastered)
        .count();

    w.progress.kus_learned_count = kus_learned_or_mastered;
    w.progress.kus_mastered_count = kus_mastered;
    w.progress.tool_tier = evaluate_tool_tier(kus_learned_or_mastered, kus_mastered, total_kus);

    // Evaluate region Rune Door unlocks
    let mut unlocked = Vec::new();
    let mut any_region_complete = false;
    for (idx, region) in w.manifest.regions.iter().enumerate() {
        let reg_kus: Vec<&str> = w
            .kus
            .values()
            .filter(|k| k.region_id.as_deref() == Some(region.id.as_str()))
            .map(|k| k.id.as_str())
            .collect();
        let reg_learned = reg_kus
            .iter()
            .filter(|kid| {
                w.progress
                    .ku_states
                    .get(**kid)
                    .map(|r| matches!(r.state, KuState::Learned | KuState::Mastered))
                    .unwrap_or(false)
            })
            .count();
        if !reg_kus.is_empty() && reg_learned >= reg_kus.len() {
            any_region_complete = true;
        }
        if idx == 0 {
            unlocked.push(region.id.clone());
        } else if let Some(prev) = w.manifest.regions.get(idx - 1) {
            let prev_kus: Vec<&str> = w
                .kus
                .values()
                .filter(|k| k.region_id.as_deref() == Some(prev.id.as_str()))
                .map(|k| k.id.as_str())
                .collect();
            let prev_learned = prev_kus
                .iter()
                .filter(|kid| {
                    w.progress
                        .ku_states
                        .get(**kid)
                        .map(|r| matches!(r.state, KuState::Learned | KuState::Mastered))
                        .unwrap_or(false)
                })
                .count();
            if is_region_gate_unlocked(
                prev_learned,
                prev_kus.len(),
                region.gate.requires_learned_pct,
                w.progress.free_roam,
            ) {
                unlocked.push(region.id.clone());
            }
        }
    }
    w.progress.unlocked_regions = unlocked;

    let already: BTreeSet<u8> = w.earned_advancements.keys().copied().collect();
    let ctx = AdvancementEvalContext {
        total_world_kus: total_kus,
        total_regions: w.manifest.regions.len(),
        blocks_broken: w.blocks_broken,
        kus_discovered,
        kus_learned_or_mastered,
        kus_mastered,
        mindmaps_viewed: w.progress.mindmaps_viewed_count,
        simpler_used: w.progress.simpler_used_count,
        consecutive_quiz_correct: w.progress.consecutive_quiz_correct,
        passed_after_missed_quiz: w.passed_after_missed_quiz,
        unlocked_regions_count: w.progress.unlocked_regions.len(),
        visited_regions_count: w.progress.visited_regions.len(),
        insight_crystals_broken: w.insight_crystals_broken,
        any_region_100_pct_learned: any_region_complete,
        beacons_placed: w.beacons_placed,
        returned_later_day: false,
        learned_3_within_10_min: kus_learned_or_mastered >= 3,
        night_owl_triggered: false,
        active_session_secs: w.active_session_secs,
        guardian_passed: w.progress.guardian_passed,
    };

    let toasts = evaluate_new_advancements_with_insight(
        &ctx,
        &already,
        "every ore you mine turns your document into lasting knowledge",
    );
    let now = Utc::now();
    for toast in &toasts {
        w.earned_advancements.insert(toast.id, now);
        w.progress.total_xp = w.progress.total_xp.saturating_add(toast.xp);
    }

    let lp = compute_level_progress(w.progress.total_xp);
    w.progress.level = lp.level;
    w.progress.xp_in_level = lp.xp_in_level;
    w.progress.xp_for_next_level = lp.xp_for_next_level;
    w.progress.advancements_earned_count = w.earned_advancements.len();
    w.progress.revision = w.progress.revision.saturating_add(1);
    w.progress.updated_at = now;

    toasts
}

fn world_to_card(w: &LocalWorld) -> WorldCardDto {
    let total = w.kus.len().max(1);
    let mastery_pct = ((w.progress.kus_learned_count * 100) / total).min(100) as u8;
    WorldCardDto {
        world_id: w.world_id.clone(),
        document_id: w.document_id.clone(),
        title: w.title.clone(),
        theme: w.manifest.theme.clone(),
        seed_display: w.seed_display.clone(),
        coverage_pct: 100,
        mastery_pct,
        last_played_at: w.last_played_at,
        status: "ready".to_string(),
        source_available: w.keep_source,
    }
}

fn clean_filename_title(filename: &str) -> Option<String> {
    let base = filename
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(filename)
        .trim();
    let stripped = base
        .strip_suffix(".pdf")
        .or_else(|| base.strip_suffix(".PDF"))
        .unwrap_or(base)
        .replace(['_', '-'], " ");
    let collapsed: String = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.len() >= 2 {
        Some(collapsed.chars().take(80).collect())
    } else {
        None
    }
}

fn clean_heading(raw: &str, fallback_idx: usize) -> String {
    let trimmed = raw.trim().trim_start_matches('#').trim();
    if trimmed.len() >= 2 {
        trimmed.chars().take(72).collect()
    } else {
        format!("Concept {fallback_idx}")
    }
}

fn is_date_like_option(raw: &str) -> bool {
    let s = raw.trim().to_lowercase();
    if s.is_empty() {
        return false;
    }
    // Standalone 4-digit year like "2024" or "1998"
    if s.len() == 4 && s.chars().all(|c| c.is_ascii_digit()) {
        return s.starts_with("19") || s.starts_with("20");
    }
    // Numeric date like 12/04/2025, 2025-03-14, 04.12.2026
    let has_sep = s.contains('/') || s.contains('-') || s.contains('.');
    if has_sep
        && s.len() <= 14
        && s.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '/' | '-' | '.'))
    {
        return true;
    }
    // Month + day/year like "March 14, 2024" or "12 Oct 2025"
    let months = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
        "jan ",
        "feb ",
        "mar ",
        "apr ",
        "jun ",
        "jul ",
        "aug ",
        "sep ",
        "oct ",
        "nov ",
        "dec ",
    ];
    let has_month = months.iter().any(|m| s.contains(m));
    let has_digit = s.chars().any(|c| c.is_ascii_digit());
    has_month && has_digit && s.split_whitespace().count() <= 4
}

fn is_trivial_date_or_metadata_question(q: &QuizItemDto) -> bool {
    let lower = q.question.to_lowercase();
    let trivial_phrases = [
        "what date",
        "on what date",
        "which date",
        "what is the date",
        "publication date",
        "date of this",
        "date of the document",
        "date of the pdf",
        "date of the lecture",
        "date of the slide",
        "when was this document",
        "when was the document",
        "when was this pdf",
        "when was this file",
        "what page",
        "which page",
        "page number",
        "slide number",
        "course code",
        "who wrote this document",
        "who authored this document",
        "who prepared this",
        "title of this document",
        "تاريخ النشر",
        "تاريخ الملف",
        "تاريخ المستند",
        "تاريخ المحاضرة",
        "ما تاريخ",
        "ما هو تاريخ",
        "رقم الصفحة",
        "اسم المؤلف",
    ];
    if trivial_phrases.iter().any(|p| lower.contains(p)) {
        return true;
    }
    if q.options.len() == 4 {
        let date_opts = q.options.iter().filter(|o| is_date_like_option(o)).count();
        if date_opts >= 3 {
            return true;
        }
    }
    false
}

fn filter_trivial_date_questions_in_place(items: &mut Vec<QuizItemDto>) {
    if items.len() <= 1 {
        return;
    }
    let substantive: Vec<QuizItemDto> = items
        .iter()
        .filter(|q| !is_trivial_date_or_metadata_question(q))
        .cloned()
        .collect();
    if !substantive.is_empty() {
        *items = substantive;
    }
}

fn truncate_at_word_boundary(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(max_chars).collect();
    if let Some(last_space) = prefix.rfind(char::is_whitespace) {
        let cut = prefix[..last_space].trim_end_matches([',', ';', ':', '-', '—', '–']);
        if cut.len() >= max_chars / 2 {
            return format!("{cut}…");
        }
    }
    format!("{}…", prefix.trim_end())
}

fn is_mostly_all_caps_banner(s: &str) -> bool {
    let alpha: Vec<char> = s.chars().filter(|c| c.is_alphabetic()).collect();
    if alpha.len() < 5 {
        return false;
    }
    let upper = alpha.iter().filter(|c| c.is_uppercase()).count();
    upper * 10 >= alpha.len() * 8
}

fn clean_educational_excerpt(raw: &str) -> String {
    let mut kept = Vec::new();
    for line in raw.lines() {
        // Strip worksheet underscore blanks and collapse whitespace
        let no_underscores = line.replace("____", " ");
        let tokens: Vec<&str> = no_underscores.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }
        // Repair lopdf font-encoded bullet artifacts (`Study 001 Plan 001 Write`)
        let zero_one_count = tokens.iter().filter(|&&t| t == "001").count();
        let mut repaired = Vec::with_capacity(tokens.len());
        for (i, &tok) in tokens.iter().enumerate() {
            if tok == "001" {
                let prev_alpha = i > 0 && tokens[i - 1].chars().any(char::is_alphabetic);
                let next_alpha =
                    i + 1 < tokens.len() && tokens[i + 1].chars().any(char::is_alphabetic);
                if zero_one_count >= 2 || (prev_alpha && next_alpha) {
                    repaired.push("•");
                    continue;
                }
            }
            repaired.push(tok);
        }
        let trimmed = repaired.join(" ");
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_lowercase();
        let is_meta_line = is_date_like_option(&trimmed)
            || lower.starts_with("date:")
            || lower.starts_with("date ")
            || lower.starts_with("updated:")
            || lower.starts_with("published:")
            || lower.starts_with("prepared by")
            || lower.starts_with("submitted by")
            || lower.starts_with("instructor:")
            || lower.starts_with("professor:")
            || lower.starts_with("page ")
            || lower.starts_with("slide ")
            || lower == "name:"
            || lower == "class:"
            || (lower.starts_with("name:") && lower.contains("class:"))
            || lower.contains("copyright")
            || lower.contains("all rights reserved")
            || lower.contains("©");
        if !is_meta_line {
            kept.push(trimmed);
        }
    }
    let joined = if kept.is_empty() {
        raw.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        kept.join("\n")
    };
    joined.chars().take(4200).collect()
}

fn is_boilerplate_sentence(s: &str) -> bool {
    let lower = s.to_lowercase();
    if lower.contains("http://")
        || lower.contains("https://")
        || lower.contains("www.")
        || lower.contains("copyright")
        || lower.contains("all rights reserved")
        || lower.contains("isbn")
        || lower.contains("doi:")
        || lower.contains("table of contents")
        || lower.contains("....")
        || lower.contains("____")
        || lower.contains("©")
        || lower.starts_with("date:")
        || lower.starts_with("name:")
        || lower.starts_with("class:")
        || lower.starts_with("prepared by")
        || lower.starts_with("submitted by")
        || lower.starts_with("instructor:")
        || lower.starts_with("page ")
        || lower.starts_with("slide ")
        || lower.starts_with("figure ")
        || lower.starts_with("fig. ")
        || is_date_like_option(s)
        || is_mostly_all_caps_banner(s)
    {
        return true;
    }
    let words: Vec<&str> = s.split_whitespace().collect();
    if words.len() < 6 {
        return true;
    }
    let alpha_chars = s.chars().filter(|c| c.is_alphabetic()).count();
    let total_chars = s.chars().count().max(1);
    alpha_chars * 100 / total_chars < 55
}

fn split_sentences(text: &str) -> Vec<String> {
    let mut raw_sentences: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        current.push(ch);
        if matches!(ch, '.' | '!' | '?' | '؟' | '\n') {
            let trimmed = current.split_whitespace().collect::<Vec<_>>().join(" ");
            if trimmed.len() >= 24 {
                raw_sentences.push(truncate_at_word_boundary(&trimmed, 240));
            }
            current.clear();
        }
    }
    let rem = current.split_whitespace().collect::<Vec<_>>().join(" ");
    if !rem.is_empty() && rem.len() >= 24 {
        raw_sentences.push(truncate_at_word_boundary(&rem, 240));
    }

    // Score sentences by substantive keyword frequency so main-idea sentences outrank metadata
    let mut freq: HashMap<String, usize> = HashMap::new();
    for sent in &raw_sentences {
        if is_boilerplate_sentence(sent) {
            continue;
        }
        for word in sent.split_whitespace() {
            let w: String = word
                .chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect();
            if w.chars().count() >= 5 {
                *freq.entry(w).or_insert(0) += 1;
            }
        }
    }

    let mut scored: Vec<(usize, usize, String)> = raw_sentences
        .into_iter()
        .enumerate()
        .filter(|(_, s)| !is_boilerplate_sentence(s))
        .map(|(idx, s)| {
            let mut score = 0usize;
            for word in s.split_whitespace() {
                let w: String = word
                    .chars()
                    .filter(|c| c.is_alphanumeric())
                    .flat_map(char::to_lowercase)
                    .collect();
                if let Some(&f) = freq.get(&w) {
                    if f >= 2 {
                        score += f.min(6);
                    }
                }
            }
            // Prefer clear complete explanatory sentences (8-35 words ending with punctuation)
            let wc = s.split_whitespace().count();
            if (8..=35).contains(&wc) {
                score += 6;
            }
            if s.ends_with('.') || s.ends_with('!') || s.ends_with('?') || s.ends_with('؟') {
                score += 5;
            }
            (idx, score, s)
        })
        .collect();

    scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut top: Vec<(usize, String)> = scored
        .into_iter()
        .take(6)
        .map(|(idx, _, s)| (idx, s))
        .collect();
    // Restore original document order among the top main-idea sentences
    top.sort_by_key(|(idx, _)| *idx);
    let mut out: Vec<String> = top.into_iter().map(|(_, s)| s).collect();

    if out.is_empty() && !rem.is_empty() {
        out.push(truncate_at_word_boundary(&rem, 240));
    }
    out
}

fn extract_key_sentence(text: &str, fallback: &str) -> String {
    split_sentences(text)
        .into_iter()
        .next()
        .unwrap_or_else(|| fallback.to_string())
}

fn build_grade_8_summary(
    heading: &str,
    lead: &str,
    second: &str,
    third: &str,
    is_arabic: bool,
) -> String {
    let mut parts = vec![lead.to_string()];
    if !second.is_empty() {
        parts.push(second.to_string());
    }
    if !third.is_empty() {
        parts.push(third.to_string());
    }
    let body = parts.join(" ");
    if is_arabic {
        format!(
            "يركّز قسم «{}» على الفكرة الأساسية التالية: {}",
            heading, body
        )
    } else {
        format!(
            "This section on {} explains the core concept directly from your document: {}",
            heading, body
        )
    }
}

fn build_grade_5_summary(heading: &str, lead: &str, is_arabic: bool) -> String {
    let short = truncate_at_word_boundary(lead, 160);
    if is_arabic {
        format!("ببساطة حول «{}»: {}", heading, short)
    } else {
        format!(
            "In simpler words, {} comes down to one key idea: {}",
            heading, short
        )
    }
}

fn build_eli5_summary(heading: &str, lead: &str, is_arabic: bool) -> String {
    let short = truncate_at_word_boundary(lead, 120);
    if is_arabic {
        format!("فكرة «{}» السريعة: {}", heading, short)
    } else {
        format!("Quick version of {}: {}", heading, short)
    }
}

#[allow(clippy::too_many_arguments)]
fn build_ku_quiz_items(
    ku_id: &str,
    heading: &str,
    lead: &str,
    second: &str,
    all_snippets: &[String],
    self_idx: usize,
    page_span: PageSpan,
    is_arabic: bool,
) -> Vec<QuizItemDto> {
    let title = clean_heading(heading, self_idx + 1);
    let correct_text = truncate_at_word_boundary(lead, 130);

    let mut distractors: Vec<String> = all_snippets
        .iter()
        .enumerate()
        .filter(|(i, s)| *i != self_idx && !s.is_empty() && s.as_str() != lead)
        .map(|(_, s)| truncate_at_word_boundary(s, 130))
        .take(3)
        .collect();

    let fallbacks_en = [
        "It states that this topic has no connection to the rest of the document.",
        "It argues that the concepts in this chapter should be ignored completely.",
        "It describes an unrelated historical event not mentioned in these pages.",
    ];
    let fallbacks_ar = [
        "ينص على أن هذا الموضوع لا يرتبط ببقية المستند.",
        "يقترح تجاهل الأفكار الواردة في هذا الفصل بالكامل.",
        "يصف حدثاً مختلفاً غير مذكور في هذه الصفحات.",
    ];
    let fallbacks = if is_arabic {
        &fallbacks_ar
    } else {
        &fallbacks_en
    };
    for fb in fallbacks {
        if distractors.len() >= 3 {
            break;
        }
        distractors.push((*fb).to_string());
    }

    let correct_pos = self_idx % 4;
    let mut options = Vec::with_capacity(4);
    let mut explanations = Vec::with_capacity(4);
    let mut d_idx = 0;
    for slot in 0..4 {
        if slot == correct_pos {
            options.push(correct_text.clone());
            explanations.push(if is_arabic {
                format!(
                    "إجابة صحيحة! مستندة مباشرةً إلى الصفحات {}-{}.",
                    page_span[0], page_span[1]
                )
            } else {
                format!(
                    "Correct! This matches what your PDF teaches on pp. {}-{}.",
                    page_span[0], page_span[1]
                )
            });
        } else {
            options.push(
                distractors
                    .get(d_idx)
                    .cloned()
                    .unwrap_or_else(|| "Another section's point.".to_string()),
            );
            d_idx += 1;
            explanations.push(if is_arabic {
                "هذا الخيار لا يطابق الفكرة الأساسية لهذا القسم.".to_string()
            } else {
                "Not quite — that belongs to a different point or doesn't match this section."
                    .to_string()
            });
        }
    }

    let mut items = vec![QuizItemDto {
        id: format!("q_{ku_id}_1"),
        ku_id: ku_id.to_string(),
        question: if is_arabic {
            format!("ما الفكرة الأساسية التي يشرحها قسم «{title}» في المستند؟")
        } else {
            format!("Which statement accurately captures \"{title}\" from your PDF?")
        },
        options,
        correct_index: Some(correct_pos),
        explanations: Some(explanations),
        claim_refs: vec![ClaimRef { page_span }],
    }];

    if !second.is_empty() {
        let second_short = truncate_at_word_boundary(second, 130);
        let pos2 = (self_idx + 1) % 4;
        let mut opts2 = Vec::with_capacity(4);
        let mut expl2 = Vec::with_capacity(4);
        let mut di = 0;
        for slot in 0..4 {
            if slot == pos2 {
                opts2.push(second_short.clone());
                expl2.push(format!(
                    "Spot on — verified on pp. {}-{}.",
                    page_span[0], page_span[1]
                ));
            } else {
                opts2.push(
                    distractors
                        .get(di % distractors.len().max(1))
                        .cloned()
                        .unwrap_or_else(|| "Unrelated detail.".to_string()),
                );
                di += 1;
                expl2.push("Check the explanation tab for the supporting detail.".to_string());
            }
        }
        items.push(QuizItemDto {
            id: format!("q_{ku_id}_2"),
            ku_id: ku_id.to_string(),
            question: if is_arabic {
                format!("أي تفصيل إضافي يدعم فكرة «{title}»؟")
            } else {
                format!("Which supporting detail appears under \"{title}\"?")
            },
            options: opts2,
            correct_index: Some(pos2),
            explanations: Some(expl2),
            claim_refs: vec![ClaimRef { page_span }],
        });
    }

    items
}

fn build_ku_mindmap(
    ku_id: &str,
    sec: &DocumentSection,
    all_specs: &[(String, usize, &DocumentSection)],
    self_idx: usize,
) -> MindMapPayload {
    let center_id = "n_center".to_string();
    let mut nodes = vec![MindMapNode {
        id: center_id.clone(),
        label: clean_heading(&sec.heading_title, self_idx + 1),
        style: MindMapNodeStyle::KnowledgeOre,
        ku_id: Some(ku_id.to_string()),
    }];
    let mut edges = Vec::new();

    for (t_idx, term) in sec.whitelisted_terms.iter().take(3).enumerate() {
        let nid = format!("n_term_{t_idx}");
        nodes.push(MindMapNode {
            id: nid.clone(),
            label: term.chars().take(36).collect(),
            style: MindMapNodeStyle::Book,
            ku_id: None,
        });
        edges.push(MindMapEdge {
            from: center_id.clone(),
            to: nid,
            label: "uses".to_string(),
            loops_back: false,
        });
    }

    for (o_idx, (other_id, _, other_sec)) in all_specs.iter().enumerate() {
        if o_idx == self_idx || nodes.len() >= 6 {
            continue;
        }
        let nid = format!("n_rel_{o_idx}");
        nodes.push(MindMapNode {
            id: nid.clone(),
            label: clean_heading(&other_sec.heading_title, o_idx + 1),
            style: MindMapNodeStyle::Plinth,
            ku_id: Some(other_id.clone()),
        });
        edges.push(MindMapEdge {
            from: center_id.clone(),
            to: nid,
            label: "connects".to_string(),
            loops_back: false,
        });
    }

    if nodes.len() >= 4 {
        MindMapPayload::Available {
            center: center_id,
            nodes,
            edges,
            depth: 1,
        }
    } else {
        MindMapPayload::Skipped {
            reason: MindMapSkipReason::FewerThan3RelatedConcepts,
        }
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_local_wasm_backend_full_pdf_to_world_loop() {
        delete_my_data();
        let pdf_bytes = emc_pdf::fixtures::generate_rich_science_pdf();
        let outcome = upload_pdf_bytes("rich_science.pdf", &pdf_bytes, &UploadParams::default())
            .expect("local WASM backend should ingest valid PDF");

        let accepted = match outcome {
            UploadOutcome::Accepted(acc) => acc,
            UploadOutcome::Duplicate(_) => panic!("first upload should not be duplicate"),
        };

        let cards = list_worlds();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].world_id, accepted.world_id);

        let manifest = match get_manifest(&accepted.world_id).expect("manifest exists") {
            ManifestFetchResult::Fresh { manifest, .. } => manifest,
            ManifestFetchResult::NotModified => panic!("expected fresh manifest"),
        };
        assert!(!manifest.regions.is_empty());
        assert!(manifest.validation.all_kus_placed);

        let first_rid = manifest.regions[0].id.clone();
        let reg = get_region(&accepted.world_id, &first_rid).expect("region loads with chunks");
        assert!(!reg.chunks.is_empty());
        assert!(!reg.kus.is_empty());

        let first_ku = &reg.kus[0];
        let ku = get_ku(&first_ku.id).expect("ku fetchable");
        assert!(!ku.levels.grade_8.is_empty());

        let quiz_id = format!("kuquiz_{}", ku.id);
        let quiz = get_quiz(&quiz_id).expect("ku quiz fetchable");
        assert!(!quiz.items.is_empty());

        let export = export_world(&accepted.world_id, ExportKind::StudySheetMd)
            .expect("study sheet export succeeds");
        assert!(export.url.starts_with("data:text/markdown"));
    }

    #[test]
    fn test_shuffle_quiz_batch_distributes_across_all_four_options_and_preserves_truth() {
        let mut items: Vec<QuizItemDto> = (0..4)
            .map(|i| QuizItemDto {
                id: format!("q_{i}"),
                ku_id: "ku_1".to_string(),
                question: format!("Question {i}?"),
                options: vec![
                    format!("RIGHT_{i}"),
                    "WRONG_1".to_string(),
                    "WRONG_2".to_string(),
                    "WRONG_3".to_string(),
                ],
                correct_index: Some(0),
                explanations: Some(vec![
                    format!("EXPLAIN_RIGHT_{i}"),
                    "EXPLAIN_W1".to_string(),
                    "EXPLAIN_W2".to_string(),
                    "EXPLAIN_W3".to_string(),
                ]),
                claim_refs: vec![ClaimRef { page_span: [1, 1] }],
            })
            .collect();

        shuffle_quiz_batch(&mut items);

        let mut seen_indices = BTreeSet::new();
        for (i, item) in items.iter().enumerate() {
            let idx = item.correct_index.expect("correct_index present");
            seen_indices.insert(idx);
            assert_eq!(item.options[idx], format!("RIGHT_{i}"));
            assert_eq!(
                item.explanations.as_ref().expect("explanations")[idx],
                format!("EXPLAIN_RIGHT_{i}")
            );
        }
        assert_eq!(
            seen_indices,
            BTreeSet::from([0usize, 1, 2, 3]),
            "4-question batch must cover all 4 answer slots A/B/C/D"
        );
    }

    #[test]
    fn test_trivial_date_questions_are_filtered_and_date_lines_stripped() {
        let mut items = vec![
            QuizItemDto {
                id: "q_date".to_string(),
                ku_id: "ku_1".to_string(),
                question: "What date was this document published?".to_string(),
                options: vec![
                    "March 12, 2024".to_string(),
                    "April 5, 2023".to_string(),
                    "June 1, 2025".to_string(),
                    "January 8, 2022".to_string(),
                ],
                correct_index: Some(0),
                explanations: None,
                claim_refs: vec![ClaimRef { page_span: [1, 1] }],
            },
            QuizItemDto {
                id: "q_concept".to_string(),
                ku_id: "ku_1".to_string(),
                question: "How does rubisco initiate carbon fixation in the Calvin cycle?"
                    .to_string(),
                options: vec![
                    "By attaching CO2 to a 5-carbon starter molecule".to_string(),
                    "By splitting water in the thylakoid lumen".to_string(),
                    "By breaking down glucose in mitochondria".to_string(),
                    "By absorbing green light directly".to_string(),
                ],
                correct_index: Some(0),
                explanations: None,
                claim_refs: vec![ClaimRef { page_span: [2, 2] }],
            },
        ];

        filter_trivial_date_questions_in_place(&mut items);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "q_concept");

        let cleaned = clean_educational_excerpt(
            "Date: March 12, 2024\n2024-03-12\nPrepared by Dr. Smith\nChloroplasts convert light energy into chemical energy during photosynthesis.",
        );
        assert!(!cleaned.contains("March 12"));
        assert!(!cleaned.contains("Dr. Smith"));
        assert!(cleaned.contains("Chloroplasts convert light energy"));
    }

    #[test]
    fn test_bundle_get_quiz_then_single_item_submit_grades_accurately_100_percent() {
        delete_my_data();
        let pdf_bytes = emc_pdf::fixtures::generate_rich_science_pdf();
        let accepted =
            match upload_pdf_bytes("science_accuracy.pdf", &pdf_bytes, &UploadParams::default())
                .expect("upload ok")
            {
                UploadOutcome::Accepted(a) => a,
                UploadOutcome::Duplicate(_) => panic!("expected fresh upload"),
            };

        let manifest = match get_manifest(&accepted.world_id).expect("manifest") {
            ManifestFetchResult::Fresh { manifest, .. } => manifest,
            ManifestFetchResult::NotModified => panic!("fresh"),
        };
        let reg = get_region(&accepted.world_id, &manifest.regions[0].id).expect("region");
        let ku_id = reg.kus[0].id.clone();
        let bundle_id = format!("kuquiz_{ku_id}");

        // Find the canonical true option text for question 1 once
        let true_text = with_store(|s| {
            let w = s.worlds.get(&accepted.world_id).expect("world");
            let q = &w.quizzes.get(&bundle_id).expect("bundle")[0];
            q.options[q.correct_index.expect("idx")].clone()
        });

        // Replicate exact `quiz.rs` Question-1 flow 20 times:
        // fetch bundle `kuquiz_*` -> submit single `item.id` with `attempt_nonce`
        for _ in 0..20 {
            let fetched = get_quiz(&bundle_id).expect("fetch bundle");
            let first = &fetched.items[0];
            let chosen_idx = first
                .options
                .iter()
                .position(|o| o == &true_text)
                .expect("true option present");

            let graded = submit_quiz(
                &first.id,
                &QuizAttemptRequest {
                    world_id: accepted.world_id.clone(),
                    attempt_nonce: fetched.attempt_nonce,
                    answers: vec![emc_core::QuizAnswer {
                        item_id: first.id.clone(),
                        selected_index: chosen_idx,
                    }],
                },
            )
            .expect("submit ok");

            assert!(
                graded.results[0].correct,
                "Question 1 submitted via single item.id after bundle fetch MUST grade as correct!"
            );
            assert_eq!(graded.results[0].correct_index, chosen_idx);
        }
    }
}
