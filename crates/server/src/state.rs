use crate::config::AppConfig;
use crate::error::{AppError, AppResult};
use chrono::{DateTime, Utc};
use emc_core::{
    count_uploads_in_current_month, resolve_entitlement, validate_pro_exception_request,
    AdvancementDto, AnalyticsEventItem, ErrorCode, GrantProExceptionRequest, KnowledgeUnitDto,
    MasterySchedule, MindMapPayload, PlanEntitlementDto, PlanTier, PlayerProgressDto,
    ProCustomExceptionDto, QuizItemDto, SseEventDto, ToolTier, WorldManifest,
};
use emc_pdf::IngestedDocument;
use emc_pipeline::PipelineOrchestrator;
use indexmap::IndexMap;
use parking_lot::RwLock;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct UserRecord {
    pub id: Uuid,
    pub auth_kind: String,
    pub device_fingerprint: Option<String>,
    pub email: Option<String>,
    pub password_argon2: Option<String>,
    pub plan: String,
    pub age_bracket: Option<String>,
    pub guardian_consent_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub purge_after: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct DocumentRecord {
    pub id: String,
    pub user_id: Uuid,
    pub world_id: String,
    pub title: String,
    pub sha256_hex: String,
    pub seed_u32: u32,
    pub byte_size: usize,
    pub page_count: u32,
    pub word_count: usize,
    pub mini_world: bool,
    pub language: String,
    pub status: String,
    pub keep_source: bool,
    pub encrypted_blob: Option<(Vec<u8>, [u8; 12])>,
    pub ingested: Option<IngestedDocument>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub purge_after: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct WorldRecord {
    pub id: String,
    pub document_id: String,
    pub user_id: Uuid,
    pub title: String,
    pub seed_hex: String,
    pub seed_display: String,
    pub decoration_nonce: u32,
    pub theme: String,
    pub manifest: WorldManifest,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub last_played_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub purge_after: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct PlayerWorldState {
    pub progress: PlayerProgressDto,
    pub schedules: HashMap<String, MasterySchedule>,
    pub earned_advancements: BTreeMap<u8, AdvancementDto>,
    pub processed_event_ids: HashSet<Uuid>,
    pub recent_learned_timestamps: Vec<DateTime<Utc>>,
    pub active_session_secs: u64,
    pub last_heartbeat_at: Option<DateTime<Utc>>,
    pub last_session_date: Option<chrono::NaiveDate>,
    pub night_owl_triggered: bool,
    pub passed_after_missed_quiz: bool,
    pub total_blocks_broken: u32,
    pub insight_crystals_broken: u32,
    pub beacons_placed: u32,
}

#[derive(Debug, Clone)]
pub struct ShuffledQuizSession {
    pub quiz_id: String,
    pub user_id: Uuid,
    /// For each item_id: (original QuizItemDto, shuffled_options, new_correct_index, shuffled_explanations)
    pub items: Vec<(QuizItemDto, Vec<String>, usize, Vec<String>)>,
    pub used: bool,
}

#[derive(Default)]
pub struct InMemoryStore {
    pub users: RwLock<HashMap<Uuid, UserRecord>>,
    pub documents: RwLock<IndexMap<String, DocumentRecord>>,
    pub worlds: RwLock<IndexMap<String, WorldRecord>>,
    pub kus: RwLock<IndexMap<String, KnowledgeUnitDto>>,
    pub mindmaps: RwLock<IndexMap<String, MindMapPayload>>,
    pub quizzes: RwLock<IndexMap<String, QuizItemDto>>,
    pub player_states: RwLock<HashMap<(Uuid, String), PlayerWorldState>>,
    pub quiz_nonces: RwLock<HashMap<Uuid, ShuffledQuizSession>>,
    pub guardian_nonces: RwLock<HashMap<Uuid, ShuffledQuizSession>>,
    pub sse_events: RwLock<HashMap<String, Vec<(String, SseEventDto)>>>,
    pub exports: RwLock<HashMap<String, (String, Vec<u8>)>>,
    pub analytics: RwLock<Vec<(Option<Uuid>, AnalyticsEventItem)>>,
    pub rate_windows: RwLock<HashMap<(Uuid, String), Vec<Instant>>>,
    pub pro_exceptions: RwLock<HashMap<Uuid, ProCustomExceptionDto>>,
    pub monthly_uploads: RwLock<HashMap<Uuid, Vec<DateTime<Utc>>>>,
}

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub orchestrator: Arc<PipelineOrchestrator>,
    pub inner: Arc<InMemoryStore>,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new(AppConfig::from_env(), PipelineOrchestrator::default())
    }
}

impl AppState {
    pub fn new(config: AppConfig, orchestrator: PipelineOrchestrator) -> Self {
        Self {
            config: Arc::new(config),
            orchestrator: Arc::new(orchestrator),
            inner: Arc::new(InMemoryStore::default()),
        }
    }

    /// Enforces sliding-window rate limits (`PRD.md` §11.5, `BACKEND-PLAN.md` §10).
    pub fn check_rate_limit(
        &self,
        user_id: Uuid,
        bucket: &str,
        max_requests: usize,
        window_secs: u64,
    ) -> AppResult<()> {
        let now = Instant::now();
        let mut guard = self.inner.rate_windows.write();
        let entry = guard.entry((user_id, bucket.to_string())).or_default();
        entry.retain(|t| now.duration_since(*t).as_secs() < window_secs);
        if entry.len() >= max_requests {
            return Err(AppError::rate_limited(window_secs.min(60) as u32));
        }
        entry.push(now);
        Ok(())
    }

    pub fn ensure_player_state(
        &self,
        user_id: Uuid,
        world_id: &str,
        now: DateTime<Utc>,
    ) -> PlayerWorldState {
        let mut guard = self.inner.player_states.write();
        if let Some(existing) = guard.get(&(user_id, world_id.to_string())) {
            return existing.clone();
        }

        let spawn_pos = self
            .inner
            .worlds
            .read()
            .get(world_id)
            .map(|w| {
                [
                    w.manifest.spawn.x as f32,
                    w.manifest.spawn.y as f32,
                    w.manifest.spawn.z as f32,
                ]
            })
            .unwrap_or([64.0, 34.0, 64.0]);

        let progress = PlayerProgressDto {
            world_id: world_id.to_string(),
            revision: 1,
            updated_at: now,
            position: spawn_pos,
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
            unlocked_regions: vec!["r1".to_string()],
            visited_regions: vec!["r1".to_string()],
            taught_block_types: BTreeMap::new(),
            ku_states: IndexMap::new(),
            placed_blocks: Vec::new(),
            hotbar: vec![
                Some("wooden_pickaxe".to_string()),
                None,
                None,
                None,
                None,
                None,
                Some("codex_book".to_string()),
                Some("compass".to_string()),
                None,
            ],
            settings: serde_json::json!({
                "reduced_motion": false,
                "colorblind_patterns": true,
                "audio_captions": true,
                "difficulty_mode": "scholar"
            }),
        };

        let state = PlayerWorldState {
            progress,
            schedules: HashMap::new(),
            earned_advancements: BTreeMap::new(),
            processed_event_ids: HashSet::new(),
            recent_learned_timestamps: Vec::new(),
            active_session_secs: 0,
            last_heartbeat_at: None,
            last_session_date: Some(now.date_naive()),
            night_owl_triggered: false,
            passed_after_missed_quiz: false,
            total_blocks_broken: 0,
            insight_crystals_broken: 0,
            beacons_placed: 0,
        };
        guard.insert((user_id, world_id.to_string()), state.clone());
        state
    }

    pub fn earned_advancement_ids(&self, user_id: Uuid, world_id: &str) -> BTreeSet<u8> {
        self.inner
            .player_states
            .read()
            .get(&(user_id, world_id.to_string()))
            .map(|s| s.earned_advancements.keys().copied().collect())
            .unwrap_or_default()
    }

    /// Verifies that `world_id` exists, is not soft-deleted, and belongs to `user_id` (`REV-002` / `BUG-005`).
    pub fn require_world_owner(&self, user_id: Uuid, world_id: &str) -> AppResult<WorldRecord> {
        let w = self
            .inner
            .worlds
            .read()
            .get(world_id)
            .cloned()
            .ok_or_else(|| AppError::new(emc_core::ErrorCode::NotFound))?;
        if w.deleted_at.is_some() {
            return Err(AppError::new(emc_core::ErrorCode::NotFound));
        }
        if w.user_id != user_id {
            return Err(AppError::new(emc_core::ErrorCode::Forbidden));
        }
        Ok(w)
    }

    /// Verifies that `document_id` exists, is not soft-deleted, and belongs to `user_id` (`REV-002` / `BUG-005`).
    pub fn require_document_owner(
        &self,
        user_id: Uuid,
        document_id: &str,
    ) -> AppResult<DocumentRecord> {
        let d = self
            .inner
            .documents
            .read()
            .get(document_id)
            .cloned()
            .ok_or_else(|| AppError::new(emc_core::ErrorCode::NotFound))?;
        if d.deleted_at.is_some() {
            return Err(AppError::new(emc_core::ErrorCode::NotFound));
        }
        if d.user_id != user_id {
            return Err(AppError::new(emc_core::ErrorCode::Forbidden));
        }
        Ok(d)
    }

    /// Verifies that `ku_id` exists and its parent document belongs to `user_id` and is not deleted (`REV-002` / `BUG-005`).
    pub fn require_ku_owner(&self, user_id: Uuid, ku_id: &str) -> AppResult<KnowledgeUnitDto> {
        let ku = self
            .inner
            .kus
            .read()
            .get(ku_id)
            .cloned()
            .ok_or_else(|| AppError::new(emc_core::ErrorCode::NotFound))?;
        let _ = self.require_document_owner(user_id, &ku.document_id)?;
        Ok(ku)
    }

    pub fn user_plan(&self, user_id: Uuid) -> PlanTier {
        self.inner
            .users
            .read()
            .get(&user_id)
            .and_then(|u| PlanTier::parse_str(&u.plan))
            .unwrap_or(PlanTier::Free)
    }

    pub fn resolve_user_entitlement(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> PlanEntitlementDto {
        let plan = self.user_plan(user_id);
        let used = self
            .inner
            .monthly_uploads
            .read()
            .get(&user_id)
            .map(|stamps| count_uploads_in_current_month(stamps, now))
            .unwrap_or(0);
        let exception = self.inner.pro_exceptions.read().get(&user_id).cloned();
        resolve_entitlement(user_id, plan, used, exception.as_ref(), now)
    }

    pub fn set_user_plan(
        &self,
        user_id: Uuid,
        plan: PlanTier,
        now: DateTime<Utc>,
    ) -> PlanEntitlementDto {
        {
            let mut users_guard = self.inner.users.write();
            let user = users_guard.entry(user_id).or_insert_with(|| UserRecord {
                id: user_id,
                auth_kind: "guest".to_string(),
                device_fingerprint: None,
                email: None,
                password_argon2: None,
                plan: PlanTier::Free.as_str().to_string(),
                age_bracket: None,
                guardian_consent_at: None,
                created_at: now,
                deleted_at: None,
                purge_after: None,
            });
            user.plan = plan.as_str().to_string();
        }
        self.resolve_user_entitlement(user_id, now)
    }

    pub fn record_monthly_upload(&self, user_id: Uuid, at: DateTime<Utc>) {
        self.inner
            .monthly_uploads
            .write()
            .entry(user_id)
            .or_default()
            .push(at);
    }

    pub fn grant_pro_exception(
        &self,
        target_user_id: Uuid,
        req: GrantProExceptionRequest,
        now: DateTime<Utc>,
    ) -> AppResult<PlanEntitlementDto> {
        let target_plan = {
            let users_guard = self.inner.users.read();
            let user = users_guard
                .get(&target_user_id)
                .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
            if user.deleted_at.is_some() {
                return Err(AppError::new(ErrorCode::NotFound));
            }
            PlanTier::parse_str(&user.plan).unwrap_or(PlanTier::Free)
        };

        validate_pro_exception_request(target_plan, &req, now)
            .map_err(|msg| AppError::with_message(ErrorCode::ValidationFailed, msg))?;

        let granted_by = req
            .granted_by
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("admin")
            .to_string();

        let record = ProCustomExceptionDto {
            user_id: target_user_id,
            custom_monthly_pdf_limit: req.custom_monthly_pdf_limit,
            reason: req.reason.trim().to_string(),
            granted_by,
            granted_at: now,
            expires_at: req.expires_at,
        };

        self.inner
            .pro_exceptions
            .write()
            .insert(target_user_id, record);
        Ok(self.resolve_user_entitlement(target_user_id, now))
    }

    pub fn revoke_pro_exception(
        &self,
        target_user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<PlanEntitlementDto> {
        let exists = self
            .inner
            .users
            .read()
            .get(&target_user_id)
            .is_some_and(|u| u.deleted_at.is_none());
        if !exists {
            return Err(AppError::new(ErrorCode::NotFound));
        }
        self.inner.pro_exceptions.write().remove(&target_user_id);
        Ok(self.resolve_user_entitlement(target_user_id, now))
    }

    pub fn list_pro_exceptions(&self, now: DateTime<Utc>) -> Vec<ProCustomExceptionDto> {
        let users_guard = self.inner.users.read();
        let mut out: Vec<ProCustomExceptionDto> = self
            .inner
            .pro_exceptions
            .read()
            .values()
            .filter(|ex| {
                ex.is_active_at(now)
                    && users_guard
                        .get(&ex.user_id)
                        .and_then(|u| PlanTier::parse_str(&u.plan))
                        .is_some_and(PlanTier::supports_custom_exceptions)
            })
            .cloned()
            .collect();
        out.sort_by_key(|ex| ex.granted_at);
        out
    }
}
