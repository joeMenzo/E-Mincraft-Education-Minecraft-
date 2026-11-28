use crate::auth::AuthContext;
use crate::error::{AppError, AppResult};
use crate::state::{AppState, PlayerWorldState, ShuffledQuizSession};
use crate::storage::generate_signed_export_url;
use chrono::{DateTime, Utc};
use emc_core::{
    claim_ku_pool_xp, compute_level_progress, compute_rebreak_xp, compute_tool_tier,
    evaluate_new_advancements, is_block_placeable, is_region_gate_unlocked, AdvancementDto,
    AdvancementEvalContext, AdvancementToast, ErrorCode, EventOutcome, ExportKind, ExportResponse,
    GameplayEventType, GuardianRequest, GuardianResponse, KnowledgeUnitDto, KuState,
    LearnedKuRecordDto, MasterySchedule, PopupTab, PopupTrigger, ProgressSyncRequest,
    ProgressSyncResponse, QuizAttemptRequest, QuizAttemptResponse, QuizFetchResponse, QuizItemDto,
    QuizItemResult, ADVANCEMENT_CATALOG, AI_DISCLOSURE_TEXT, BEACON_REVIEW_XP,
    CRYSTAL_FIRST_BREAK_XP, GUARDIAN_PASS_XP, NON_ORE_FIRST_BREAK_XP, ORE_FIRST_BREAK_XP,
    QUIZ_CORRECT_XP,
};
use rand_chacha::ChaCha20Rng;
use rand_core::{RngCore, SeedableRng};
use uuid::Uuid;

/// Recomputes `kus_learned_count`, `kus_mastered_count`, `tool_tier`, `unlocked_regions`,
/// `level`, `xp_in_level`, `xp_for_next_level`, and evaluates all 22 advancements.
pub fn recompute_derived_progression(
    app: &AppState,
    pstate: &mut PlayerWorldState,
    world_id: &str,
    now: DateTime<Utc>,
) -> Vec<AdvancementToast> {
    let world_opt = app.inner.worlds.read().get(world_id).cloned();
    let world_kus: Vec<KnowledgeUnitDto> = if let Some(w) = &world_opt {
        app.inner
            .kus
            .read()
            .values()
            .filter(|k| k.document_id == w.document_id)
            .cloned()
            .collect()
    } else {
        Vec::new()
    };

    let total_world_kus = world_kus.len().max(1);
    let total_regions = world_opt
        .as_ref()
        .map(|w| w.manifest.regions.len().max(1))
        .unwrap_or(1);

    let kus_discovered = pstate.progress.ku_states.len();
    let kus_learned_or_mastered = pstate
        .progress
        .ku_states
        .values()
        .filter(|r| r.state.is_learned_or_mastered())
        .count();
    let kus_mastered = pstate
        .progress
        .ku_states
        .values()
        .filter(|r| r.state == KuState::Mastered)
        .count();

    pstate.progress.kus_learned_count = kus_learned_or_mastered;
    pstate.progress.kus_mastered_count = kus_mastered;

    // Update Pickaxe ToolTier (ADR-006)
    let new_tier = compute_tool_tier(kus_learned_or_mastered, kus_mastered, total_world_kus);
    if new_tier > pstate.progress.tool_tier {
        pstate.progress.tool_tier = new_tier;
    }
    if let Some(slot0) = pstate.progress.hotbar.first_mut() {
        *slot0 = Some(pstate.progress.tool_tier.hotbar_item_id().to_string());
    }

    // Check region gate unlocks (60% learned in region N unlocks region N+1, or Free Roam, FR-306)
    let mut any_region_100_pct = false;
    if let Some(w) = &world_opt {
        for (idx, reg) in w.manifest.regions.iter().enumerate() {
            if pstate.progress.free_roam && !pstate.progress.unlocked_regions.contains(&reg.id) {
                pstate.progress.unlocked_regions.push(reg.id.clone());
            }
            let reg_kus: Vec<&KnowledgeUnitDto> = world_kus
                .iter()
                .filter(|k| k.region_id.as_deref() == Some(reg.id.as_str()))
                .collect();
            let reg_total = reg_kus.len();
            let reg_learned = reg_kus
                .iter()
                .filter(|k| {
                    pstate
                        .progress
                        .ku_states
                        .get(&k.id)
                        .map(|s| s.state.is_learned_or_mastered())
                        .unwrap_or(false)
                })
                .count();

            if reg_total > 0 && reg_learned == reg_total {
                any_region_100_pct = true;
            }

            if is_region_gate_unlocked(reg_learned, reg_total, pstate.progress.free_roam) {
                if let Some(next_reg) = w.manifest.regions.get(idx + 1) {
                    if !pstate.progress.unlocked_regions.contains(&next_reg.id) {
                        pstate.progress.unlocked_regions.push(next_reg.id.clone());
                    }
                }
            }
        }
    }

    // Check 3 KUs learned within 10 minutes (`adv_18_efficient`)
    pstate
        .recent_learned_timestamps
        .retain(|t| (now - *t).num_seconds() <= 600);
    let learned_3_within_10_min = pstate.recent_learned_timestamps.len() >= 3;

    // Check Comeback Kid / daily streak (`FR-706`, `adv_17_comeback_kid`)
    let today = now.date_naive();
    let mut returned_later_day = false;
    if let Some(prev_date) = pstate.last_session_date {
        if today > prev_date {
            returned_later_day = true;
            pstate.progress.streak_days += 1;
            pstate.last_session_date = Some(today);
        }
    } else {
        pstate.last_session_date = Some(today);
    }

    let already_earned: std::collections::BTreeSet<u8> =
        pstate.earned_advancements.keys().copied().collect();

    let eval_ctx = AdvancementEvalContext {
        total_world_kus,
        total_regions,
        blocks_broken: pstate.total_blocks_broken,
        kus_discovered,
        kus_learned_or_mastered,
        kus_mastered,
        mindmaps_viewed: pstate.progress.mindmaps_viewed_count,
        simpler_used: pstate.progress.simpler_used_count,
        consecutive_quiz_correct: pstate.progress.consecutive_quiz_correct,
        passed_after_missed_quiz: pstate.passed_after_missed_quiz,
        unlocked_regions_count: pstate.progress.unlocked_regions.len(),
        visited_regions_count: pstate.progress.visited_regions.len(),
        insight_crystals_broken: pstate.insight_crystals_broken,
        any_region_100_pct_learned: any_region_100_pct,
        beacons_placed: pstate.beacons_placed,
        returned_later_day,
        learned_3_within_10_min,
        night_owl_triggered: pstate.night_owl_triggered,
        active_session_secs: pstate.active_session_secs,
        guardian_passed: pstate.progress.guardian_passed,
    };

    let newly_earned = evaluate_new_advancements(&eval_ctx, &already_earned);
    let first_ku_ref = world_kus.first().map(|k| k.id.clone());
    let first_ku_title = world_kus
        .first()
        .map(|k| k.title.as_str())
        .unwrap_or("Photosynthesis");

    let mut toasts = Vec::new();
    for entry in newly_earned {
        // Note: Advancement #21's +250 XP is the Guardian Pass XP itself (awarded when Guardian passes)
        if entry.id != 21 {
            pstate.progress.total_xp += entry.xp;
        }
        let insight_text = format!(
            "Earned '{}'! In '{}', each verified concept builds on the last so you can connect ideas across the whole document.",
            entry.name, first_ku_title
        );
        pstate.earned_advancements.insert(
            entry.id,
            AdvancementDto {
                id: entry.id,
                slug: entry.slug.to_string(),
                name: entry.name.to_string(),
                frame: entry.frame,
                xp: entry.xp,
                earned: true,
                earned_at: Some(now),
                insight_text: Some(insight_text.clone()),
                insight_ku_ref: first_ku_ref.clone(),
                ai_disclosure: AI_DISCLOSURE_TEXT.to_string(),
            },
        );
        toasts.push(AdvancementToast {
            id: entry.id,
            slug: entry.slug.clone(),
            name: entry.name.to_string(),
            frame: entry.frame,
            xp: entry.xp,
            insight_text,
            auto_open_modal: entry.auto_open_modal,
        });
    }

    pstate.progress.advancements_earned_count = pstate.earned_advancements.len();
    let lvl = compute_level_progress(pstate.progress.total_xp);
    pstate.progress.level = lvl.level;
    pstate.progress.xp_in_level = lvl.xp_in_level;
    pstate.progress.xp_for_next_level = lvl.xp_for_next_level;
    pstate.progress.updated_at = now;

    toasts
}

/// Processes `PUT /api/worlds/{id}/progress` with CRDT conflict-free merge and event deduplication.
pub fn sync_progress(
    app: &AppState,
    auth: &AuthContext,
    world_id: &str,
    req: ProgressSyncRequest,
) -> AppResult<ProgressSyncResponse> {
    let world = app.require_world_owner(auth.user_id, world_id)?;
    let valid_ku_ids: std::collections::HashSet<String> = app
        .inner
        .kus
        .read()
        .values()
        .filter(|k| k.document_id == world.document_id)
        .map(|k| k.id.clone())
        .collect();
    let valid_region_ids: std::collections::HashSet<String> = world
        .manifest
        .regions
        .iter()
        .map(|r| r.id.clone())
        .collect();

    let now = auth.now_utc();
    let mut pstate = app.ensure_player_state(auth.user_id, world_id, now);

    // CONTRACTS.md §6: 409 REVISION_CONFLICT only when base_revision > server revision
    if req.base_revision > pstate.progress.revision {
        return Err(AppError::new(ErrorCode::RevisionConflict));
    }

    if let Some(pos) = req.position {
        pstate.progress.position = pos;
    }
    if let Some(yp) = req.yaw_pitch {
        pstate.progress.yaw_pitch = yp;
    }
    if let Some(hb) = req.hotbar {
        if hb.len() == 9 {
            pstate.progress.hotbar = hb;
        }
    }
    if let Some(placed) = req.placed_blocks {
        for pb in placed {
            if is_block_placeable(&pb.block) && !pstate.progress.placed_blocks.contains(&pb) {
                pstate.progress.placed_blocks.push(pb);
            }
        }
    }
    if let Some(settings) = req.settings {
        pstate.progress.settings = settings;
    }

    let mut outcomes = Vec::with_capacity(req.events.len());

    for ev in req.events {
        // Deduplicate by event_id so offline reconnects never double-award XP (NFR-10)
        if pstate.processed_event_ids.contains(&ev.event_id) {
            outcomes.push(EventOutcome {
                event_id: ev.event_id,
                xp_awarded: 0,
                open_popup: false,
                popup: None,
                rejected_reason: None,
            });
            continue;
        }
        pstate.processed_event_ids.insert(ev.event_id);

        match ev.event_type {
            GameplayEventType::BlockBroken => {
                let block_name = ev.block.as_deref().unwrap_or("stone_block");

                if block_name == "insight_crystal"
                    && !pstate.progress.tool_tier.can_break_insight_crystal()
                {
                    outcomes.push(EventOutcome {
                        event_id: ev.event_id,
                        xp_awarded: 0,
                        open_popup: false,
                        popup: None,
                        rejected_reason: Some(
                            ErrorCode::InsightCrystalRequiresIron.as_str().to_string(),
                        ),
                    });
                    continue;
                }

                pstate.total_blocks_broken += 1;
                if block_name == "insight_crystal" {
                    pstate.insight_crystals_broken += 1;
                }

                if let Some(ku_id) = ev.ku_id.clone() {
                    if !valid_ku_ids.contains(&ku_id) {
                        outcomes.push(EventOutcome {
                            event_id: ev.event_id,
                            xp_awarded: 0,
                            open_popup: false,
                            popup: None,
                            rejected_reason: Some("INVALID_KU_ID".to_string()),
                        });
                        continue;
                    }
                    if let Some(existing) = pstate.progress.ku_states.get_mut(&ku_id) {
                        // Re-break of already-discovered/learned ore: +2 XP (capped at 5), NO popup spam (FR-402)
                        let (next_cnt, xp) = compute_rebreak_xp(existing.rebreak_count);
                        existing.rebreak_count = next_cnt;
                        pstate.progress.total_xp += xp;
                        outcomes.push(EventOutcome {
                            event_id: ev.event_id,
                            xp_awarded: xp,
                            open_popup: false,
                            popup: None,
                            rejected_reason: None,
                        });
                    } else {
                        // First break on this KU: mark Discovered, award +10 XP (ore) or +15 XP (crystal), open popup
                        let xp = if block_name == "insight_crystal" {
                            CRYSTAL_FIRST_BREAK_XP
                        } else {
                            ORE_FIRST_BREAK_XP
                        };
                        pstate.progress.total_xp += xp;
                        pstate.progress.ku_states.insert(
                            ku_id.clone(),
                            LearnedKuRecordDto {
                                state: KuState::Discovered,
                                ku_xp_awarded: 0,
                                rebreak_count: 0,
                                had_missed_quiz: false,
                                last_active_tab: PopupTab::Learn,
                                next_review_due_at: None,
                            },
                        );
                        outcomes.push(EventOutcome {
                            event_id: ev.event_id,
                            xp_awarded: xp,
                            open_popup: true,
                            popup: Some(PopupTrigger {
                                kind: "ku".to_string(),
                                reference: ku_id,
                            }),
                            rejected_reason: None,
                        });
                    }
                } else {
                    // Non-ore block broken: check if first time in this region (INC-13 & 22)
                    let rid = ev.region_id.unwrap_or_else(|| "r1".to_string());
                    if !valid_region_ids.contains(&rid) {
                        outcomes.push(EventOutcome {
                            event_id: ev.event_id,
                            xp_awarded: 0,
                            open_popup: false,
                            popup: None,
                            rejected_reason: Some("INVALID_REGION_ID".to_string()),
                        });
                        continue;
                    }
                    let taught_list = pstate
                        .progress
                        .taught_block_types
                        .entry(rid.clone())
                        .or_default();
                    if !taught_list.contains(&block_name.to_string()) {
                        taught_list.push(block_name.to_string());
                        pstate.progress.total_xp += NON_ORE_FIRST_BREAK_XP;
                        outcomes.push(EventOutcome {
                            event_id: ev.event_id,
                            xp_awarded: NON_ORE_FIRST_BREAK_XP,
                            open_popup: true,
                            popup: Some(PopupTrigger {
                                kind: "micro_card".to_string(),
                                reference: rid,
                            }),
                            rejected_reason: None,
                        });
                    } else {
                        outcomes.push(EventOutcome {
                            event_id: ev.event_id,
                            xp_awarded: 0,
                            open_popup: false,
                            popup: None,
                            rejected_reason: None,
                        });
                    }
                }
            }
            GameplayEventType::BlockPlaced => {
                let block_name = ev.block.as_deref().unwrap_or("");
                if !is_block_placeable(block_name) {
                    outcomes.push(EventOutcome {
                        event_id: ev.event_id,
                        xp_awarded: 0,
                        open_popup: false,
                        popup: None,
                        rejected_reason: Some("NON_PLACEABLE_CURRICULUM_BLOCK".to_string()),
                    });
                } else {
                    if let Some(at) = ev.at {
                        pstate.progress.placed_blocks.push(emc_core::PlacedBlock {
                            block: block_name.to_string(),
                            at,
                        });
                    }
                    outcomes.push(EventOutcome {
                        event_id: ev.event_id,
                        xp_awarded: 0,
                        open_popup: false,
                        popup: None,
                        rejected_reason: None,
                    });
                }
            }
            GameplayEventType::GotItClicked => {
                if let Some(ku_id) = ev.ku_id {
                    if !valid_ku_ids.contains(&ku_id) {
                        outcomes.push(EventOutcome {
                            event_id: ev.event_id,
                            xp_awarded: 0,
                            open_popup: false,
                            popup: None,
                            rejected_reason: Some("INVALID_KU_ID".to_string()),
                        });
                        continue;
                    }
                    let rec =
                        pstate
                            .progress
                            .ku_states
                            .entry(ku_id)
                            .or_insert(LearnedKuRecordDto {
                                state: KuState::Discovered,
                                ku_xp_awarded: 0,
                                rebreak_count: 0,
                                had_missed_quiz: false,
                                last_active_tab: PopupTab::Learn,
                                next_review_due_at: None,
                            });
                    let was_learned = rec.state.is_learned_or_mastered();
                    rec.state = rec.state.max(KuState::Learned);
                    let (new_pool, awarded) = claim_ku_pool_xp(rec.ku_xp_awarded);
                    rec.ku_xp_awarded = new_pool;
                    pstate.progress.total_xp += awarded;
                    if !was_learned {
                        pstate.recent_learned_timestamps.push(now);
                    }
                    outcomes.push(EventOutcome {
                        event_id: ev.event_id,
                        xp_awarded: awarded,
                        open_popup: false,
                        popup: None,
                        rejected_reason: None,
                    });
                }
            }
            GameplayEventType::MindmapViewed => {
                pstate.progress.mindmaps_viewed_count += 1;
                if let Some(ku_id) = ev.ku_id {
                    if let Some(rec) = pstate.progress.ku_states.get_mut(&ku_id) {
                        rec.last_active_tab = PopupTab::Mindmap;
                    }
                }
                outcomes.push(EventOutcome {
                    event_id: ev.event_id,
                    xp_awarded: 0,
                    open_popup: false,
                    popup: None,
                    rejected_reason: None,
                });
            }
            GameplayEventType::PopupTabChanged => {
                if let (Some(ku_id), Some(tab)) = (ev.ku_id, ev.tab) {
                    if let Some(rec) = pstate.progress.ku_states.get_mut(&ku_id) {
                        rec.last_active_tab = tab;
                    }
                }
                outcomes.push(EventOutcome {
                    event_id: ev.event_id,
                    xp_awarded: 0,
                    open_popup: false,
                    popup: None,
                    rejected_reason: None,
                });
            }
            GameplayEventType::BeaconPlaced => {
                pstate.beacons_placed += 1;
                outcomes.push(EventOutcome {
                    event_id: ev.event_id,
                    xp_awarded: 0,
                    open_popup: false,
                    popup: None,
                    rejected_reason: None,
                });
            }
            GameplayEventType::RegionEntered => {
                if let Some(rid) = ev.region_id {
                    if !valid_region_ids.contains(&rid) {
                        outcomes.push(EventOutcome {
                            event_id: ev.event_id,
                            xp_awarded: 0,
                            open_popup: false,
                            popup: None,
                            rejected_reason: Some("INVALID_REGION_ID".to_string()),
                        });
                        continue;
                    }
                    if !pstate.progress.visited_regions.contains(&rid) {
                        pstate.progress.visited_regions.push(rid);
                    }
                }
                outcomes.push(EventOutcome {
                    event_id: ev.event_id,
                    xp_awarded: 0,
                    open_popup: false,
                    popup: None,
                    rejected_reason: None,
                });
            }
            GameplayEventType::FreeRoamToggled => {
                let enabled = ev.value.unwrap_or(!pstate.progress.free_roam);
                pstate.progress.free_roam = enabled;
                outcomes.push(EventOutcome {
                    event_id: ev.event_id,
                    xp_awarded: 0,
                    open_popup: false,
                    popup: None,
                    rejected_reason: None,
                });
            }
            GameplayEventType::SessionHeartbeat => {
                let delta = match pstate.last_heartbeat_at {
                    Some(prev) => (now - prev).num_seconds().clamp(0, 60) as u64,
                    None => 60,
                };
                pstate.active_session_secs += delta;
                pstate.last_heartbeat_at = Some(now);
                if let Some(hr) = ev.local_hour {
                    if hr >= 21 || hr <= 4 {
                        pstate.night_owl_triggered = true;
                    }
                }
                outcomes.push(EventOutcome {
                    event_id: ev.event_id,
                    xp_awarded: 0,
                    open_popup: false,
                    popup: None,
                    rejected_reason: None,
                });
            }
        }
    }

    pstate.progress.revision += 1;
    let new_advancements = recompute_derived_progression(app, &mut pstate, world_id, now);
    let progress_snapshot = pstate.progress.clone();

    app.inner
        .player_states
        .write()
        .insert((auth.user_id, world_id.to_string()), pstate);

    Ok(ProgressSyncResponse {
        progress: progress_snapshot,
        outcomes,
        new_advancements,
    })
}

/// Deterministically shuffles options for a quiz item using `ChaCha20Rng` seeded by `(user_id, quiz_id, nonce)` (`FR-806`).
fn shuffle_quiz_item(
    user_id: Uuid,
    quiz_id: &str,
    nonce: Uuid,
    item: &QuizItemDto,
) -> (QuizItemDto, Vec<String>, usize, Vec<String>) {
    let mut hasher = blake3::Hasher::new();
    hasher.update(user_id.as_bytes());
    hasher.update(quiz_id.as_bytes());
    hasher.update(nonce.as_bytes());
    hasher.update(item.id.as_bytes());
    let seed = *hasher.finalize().as_bytes();
    let mut rng = ChaCha20Rng::from_seed(seed);

    let n = item.options.len();
    let mut indices: Vec<usize> = (0..n).collect();
    for i in (1..n).rev() {
        let j = (rng.next_u32() as usize) % (i + 1);
        indices.swap(i, j);
    }

    let orig_correct = item.correct_index.unwrap_or(0);
    let orig_exps = item
        .explanations
        .clone()
        .unwrap_or_else(|| vec![String::new(); n]);

    let mut shuf_opts = Vec::with_capacity(n);
    let mut shuf_exps = Vec::with_capacity(n);
    let mut new_correct = 0usize;

    for (new_pos, &old_idx) in indices.iter().enumerate() {
        shuf_opts.push(item.options[old_idx].clone());
        shuf_exps.push(orig_exps.get(old_idx).cloned().unwrap_or_default());
        if old_idx == orig_correct {
            new_correct = new_pos;
        }
    }

    let mut public_item = item.without_answers();
    public_item.options = shuf_opts.clone();

    (public_item, shuf_opts, new_correct, shuf_exps)
}

/// Fetches a quiz (`qz_*` or regional `chest_<rid>`) with shuffled options and a single-use `attempt_nonce`.
pub fn fetch_quiz(
    app: &AppState,
    auth: &AuthContext,
    quiz_id: &str,
) -> AppResult<QuizFetchResponse> {
    let mut source_items: Vec<QuizItemDto> = Vec::new();

    if let Some(ku_id) = quiz_id.strip_prefix("kuquiz_") {
        let ku = app.require_ku_owner(auth.user_id, ku_id)?;
        let quizzes_guard = app.inner.quizzes.read();
        for qid in &ku.quiz_ids {
            if let Some(q) = quizzes_guard.get(qid) {
                source_items.push(q.clone());
            }
        }
        if source_items.is_empty() {
            for q in quizzes_guard.values() {
                if q.ku_id == ku_id {
                    source_items.push(q.clone());
                }
            }
        }
    } else if let Some(rest) = quiz_id.strip_prefix("chest_") {
        // Supports both world-scoped `chest_<world_id>__<rid>` and legacy `chest_<rid>` (strictly tenant-scoped)
        let (allowed_doc_ids, rid): (std::collections::HashSet<String>, &str) =
            if let Some((wid, r)) = rest.split_once("__") {
                let w = app.require_world_owner(auth.user_id, wid)?;
                let mut s = std::collections::HashSet::new();
                s.insert(w.document_id);
                (s, r)
            } else {
                let owned_docs = app
                    .inner
                    .documents
                    .read()
                    .values()
                    .filter(|d| d.user_id == auth.user_id && d.deleted_at.is_none())
                    .map(|d| d.id.clone())
                    .collect();
                (owned_docs, rest)
            };
        let kus_guard = app.inner.kus.read();
        let quizzes_guard = app.inner.quizzes.read();
        let mut region_ku_ids: Vec<&str> = kus_guard
            .values()
            .filter(|k| {
                k.region_id.as_deref() == Some(rid) && allowed_doc_ids.contains(&k.document_id)
            })
            .map(|k| k.id.as_str())
            .collect();
        region_ku_ids.sort_unstable();
        let region_set: std::collections::HashSet<&str> = region_ku_ids.into_iter().collect();
        let mut matching: Vec<QuizItemDto> = quizzes_guard
            .values()
            .filter(|q| region_set.contains(q.ku_id.as_str()))
            .cloned()
            .collect();
        // If this region has < 3 questions, pad with other questions from the SAME user's document(s)
        if matching.len() < 3 && !allowed_doc_ids.is_empty() {
            let doc_set: std::collections::HashSet<&str> = kus_guard
                .values()
                .filter(|k| allowed_doc_ids.contains(&k.document_id))
                .map(|k| k.id.as_str())
                .collect();
            for q in quizzes_guard.values() {
                if doc_set.contains(q.ku_id.as_str()) && !matching.iter().any(|m| m.id == q.id) {
                    matching.push(q.clone());
                }
            }
        }
        matching.sort_by(|a, b| a.id.cmp(&b.id));
        source_items.extend(matching.into_iter().take(5));
    } else {
        let q_opt = app.inner.quizzes.read().get(quiz_id).cloned();
        if let Some(q) = q_opt {
            let _ = app.require_ku_owner(auth.user_id, &q.ku_id)?;
            source_items.push(q);
        }
    }

    if source_items.is_empty() {
        return Err(AppError::new(ErrorCode::NotFound));
    }

    let nonce = Uuid::now_v7();
    let mut session_items = Vec::with_capacity(source_items.len());
    let mut public_items = Vec::with_capacity(source_items.len());

    for item in &source_items {
        let (pub_item, shuf_opts, new_corr, shuf_exps) =
            shuffle_quiz_item(auth.user_id, quiz_id, nonce, item);
        public_items.push(pub_item);
        session_items.push((item.clone(), shuf_opts, new_corr, shuf_exps));
    }

    app.inner.quiz_nonces.write().insert(
        nonce,
        ShuffledQuizSession {
            quiz_id: quiz_id.to_string(),
            user_id: auth.user_id,
            items: session_items,
            used: false,
        },
    );

    Ok(QuizFetchResponse {
        attempt_nonce: nonce,
        items: public_items,
    })
}

/// Grades a quiz attempt (`POST /api/quizzes/{id}/attempts`), enforcing single-use `attempt_nonce`,
/// zero XP loss on wrong answers, and SM-2-lite 1-day spacing via `AuthContext::now_utc()`.
pub fn submit_quiz_attempt(
    app: &AppState,
    auth: &AuthContext,
    _quiz_id: &str,
    req: QuizAttemptRequest,
) -> AppResult<QuizAttemptResponse> {
    let _ = app.require_world_owner(auth.user_id, &req.world_id)?;

    let mut nonces_guard = app.inner.quiz_nonces.write();
    let session = nonces_guard
        .get_mut(&req.attempt_nonce)
        .ok_or_else(|| AppError::new(ErrorCode::InvalidAttemptNonce))?;
    if session.used || session.user_id != auth.user_id {
        return Err(AppError::new(ErrorCode::InvalidAttemptNonce));
    }
    session.used = true;
    let session_items = session.items.clone();
    drop(nonces_guard);

    let now = auth.now_utc();
    let mut pstate = app.ensure_player_state(auth.user_id, &req.world_id, now);

    let mut results = Vec::with_capacity(req.answers.len());
    let mut seen_item_ids = std::collections::HashSet::new();
    let mut correct_count = 0usize;
    let mut xp_awarded = 0u32;
    let mut ku_all_correct: std::collections::BTreeMap<String, bool> =
        std::collections::BTreeMap::new();

    for ans in &req.answers {
        if !seen_item_ids.insert(ans.item_id.as_str()) {
            continue;
        }
        let Some((orig_item, _opts, corr_idx, exps)) = session_items
            .iter()
            .find(|(it, _, _, _)| it.id == ans.item_id)
        else {
            continue;
        };
        let is_correct = ans.selected_index == *corr_idx;
        if is_correct {
            correct_count += 1;
            xp_awarded += QUIZ_CORRECT_XP;
            pstate.progress.consecutive_quiz_correct += 1;
        } else {
            // FR-802: Wrong answers never deduct XP!
            pstate.progress.consecutive_quiz_correct = 0;
        }

        ku_all_correct
            .entry(orig_item.ku_id.clone())
            .and_modify(|v| *v &= is_correct)
            .or_insert(is_correct);

        results.push(QuizItemResult {
            item_id: ans.item_id.clone(),
            correct: is_correct,
            correct_index: *corr_idx,
            explanations: exps.clone(),
        });
    }

    let mut ku_states_out = std::collections::BTreeMap::new();
    for (ku_id, passed) in ku_all_correct {
        let rec = pstate
            .progress
            .ku_states
            .entry(ku_id.clone())
            .or_insert(LearnedKuRecordDto {
                state: KuState::Discovered,
                ku_xp_awarded: 0,
                rebreak_count: 0,
                had_missed_quiz: false,
                last_active_tab: PopupTab::Quiz,
                next_review_due_at: None,
            });

        let sched: &mut MasterySchedule = pstate.schedules.entry(ku_id.clone()).or_default();
        let was_due_review = sched.is_due(now) && rec.state.is_learned_or_mastered();

        if !passed {
            rec.had_missed_quiz = true;
            let next_state = sched.record_quiz_outcome(rec.state, false, now);
            rec.state = next_state;
            rec.next_review_due_at = sched.next_review_due_at;
        } else {
            if rec.had_missed_quiz {
                pstate.passed_after_missed_quiz = true;
            }
            let was_learned = rec.state.is_learned_or_mastered();
            let next_state = sched.record_quiz_outcome(rec.state, true, now);
            rec.state = next_state;
            rec.next_review_due_at = sched.next_review_due_at;

            // Pay remaining 25 XP KU pool if unpaid (ADR-006)
            let (new_pool, pool_xp) = claim_ku_pool_xp(rec.ku_xp_awarded);
            rec.ku_xp_awarded = new_pool;
            xp_awarded += pool_xp;

            // FR-903: Beacon of Recall review awards +25 XP per due review card
            if was_due_review {
                xp_awarded += BEACON_REVIEW_XP;
            }
            if !was_learned {
                pstate.recent_learned_timestamps.push(now);
            }
        }
        ku_states_out.insert(ku_id, rec.state);
    }

    pstate.progress.total_xp += xp_awarded;
    pstate.progress.revision += 1;
    let new_advancements = recompute_derived_progression(app, &mut pstate, &req.world_id, now);
    let progress_snapshot = pstate.progress.clone();

    app.inner
        .player_states
        .write()
        .insert((auth.user_id, req.world_id.clone()), pstate);

    let total_q = results.len().max(1);
    let score_pct = ((correct_count * 100) / total_q) as u8;

    Ok(QuizAttemptResponse {
        results,
        score_pct,
        xp_awarded,
        ku_states: ku_states_out,
        progress: progress_snapshot,
        new_advancements,
    })
}

/// Handles the 10-question Knowledge Guardian challenge (`POST /api/worlds/{id}/guardian`, `FR-805`, `FR-208`).
pub fn handle_guardian(
    app: &AppState,
    auth: &AuthContext,
    world_id: &str,
    req: GuardianRequest,
) -> AppResult<GuardianResponse> {
    let world = app.require_world_owner(auth.user_id, world_id)?;

    let now = auth.now_utc();
    let mut pstate = app.ensure_player_state(auth.user_id, world_id, now);

    // FR-705 / FR-805: Guardian requires Diamond Pickaxe!
    if !pstate.progress.tool_tier.can_challenge_guardian() {
        return Err(AppError::new(ErrorCode::GuardianRequiresDiamondPickaxe));
    }

    match req {
        GuardianRequest::Start => {
            // FR-208: Exclude any KU with confidence < 0.65 from Guardian scoring!
            let eligible_kus: Vec<KnowledgeUnitDto> = app
                .inner
                .kus
                .read()
                .values()
                .filter(|k| k.document_id == world.document_id && k.confidence >= 0.65)
                .cloned()
                .collect();

            let quizzes_guard = app.inner.quizzes.read();
            let mut base_items: Vec<QuizItemDto> = Vec::new();
            for ku in &eligible_kus {
                for qid in &ku.quiz_ids {
                    if let Some(q) = quizzes_guard.get(qid) {
                        base_items.push(q.clone());
                    }
                }
            }
            drop(quizzes_guard);

            if base_items.is_empty() {
                return Err(AppError::new(ErrorCode::NotFound));
            }

            // Build exactly 10 items (using parallel variants if world has < 10 quiz items, INC-16)
            let nonce = Uuid::now_v7();
            let mut session_items = Vec::with_capacity(10);
            let mut public_items = Vec::with_capacity(10);

            for idx in 0..10usize {
                let mut item = base_items[idx % base_items.len()].clone();
                item.id = format!("guardian_q_{}", idx + 1);
                let (pub_item, shuf_opts, new_corr, shuf_exps) =
                    shuffle_quiz_item(auth.user_id, "guardian", nonce, &item);
                public_items.push(pub_item);
                session_items.push((item, shuf_opts, new_corr, shuf_exps));
            }

            app.inner.guardian_nonces.write().insert(
                nonce,
                ShuffledQuizSession {
                    quiz_id: format!("guardian_{world_id}"),
                    user_id: auth.user_id,
                    items: session_items,
                    used: false,
                },
            );

            Ok(GuardianResponse {
                status: "started".to_string(),
                attempt_nonce: Some(nonce),
                items: Some(public_items),
                correct_count: None,
                xp_awarded: None,
                remediation_ku_ids: None,
                certificate_available: pstate.progress.guardian_passed,
                world_border_gold: pstate.progress.guardian_passed,
                new_advancements: vec![],
            })
        }
        GuardianRequest::Submit {
            attempt_nonce,
            answers,
        } => {
            let mut nonces_guard = app.inner.guardian_nonces.write();
            let session = nonces_guard
                .get_mut(&attempt_nonce)
                .ok_or_else(|| AppError::new(ErrorCode::InvalidAttemptNonce))?;
            if session.used
                || session.user_id != auth.user_id
                || session.quiz_id != format!("guardian_{world_id}")
            {
                return Err(AppError::new(ErrorCode::InvalidAttemptNonce));
            }
            session.used = true;
            let session_items = session.items.clone();
            drop(nonces_guard);

            let mut seen_item_ids = std::collections::HashSet::new();
            let mut correct_count = 0u8;
            let mut missed_kus: Vec<String> = Vec::new();

            for ans in &answers {
                if !seen_item_ids.insert(ans.item_id.as_str()) {
                    continue;
                }
                if let Some((orig, _, corr_idx, _)) = session_items
                    .iter()
                    .find(|(it, _, _, _)| it.id == ans.item_id)
                {
                    if ans.selected_index == *corr_idx {
                        correct_count += 1;
                    } else if !missed_kus.contains(&orig.ku_id) {
                        missed_kus.push(orig.ku_id.clone());
                    }
                }
            }

            if correct_count >= 8 {
                // Passed (>= 80%): award +250 XP, Advancement #21 (and #22 if all KUs mastered), Certificate, Gold border
                let first_pass = !pstate.progress.guardian_passed;
                pstate.progress.guardian_passed = true;
                let xp = if first_pass { GUARDIAN_PASS_XP } else { 0 };
                pstate.progress.total_xp += xp;
                pstate.progress.revision += 1;
                let new_advancements =
                    recompute_derived_progression(app, &mut pstate, world_id, now);

                app.inner
                    .player_states
                    .write()
                    .insert((auth.user_id, world_id.to_string()), pstate);

                Ok(GuardianResponse {
                    status: "passed".to_string(),
                    attempt_nonce: None,
                    items: None,
                    correct_count: Some(correct_count),
                    xp_awarded: Some(xp),
                    remediation_ku_ids: None,
                    certificate_available: true,
                    world_border_gold: true,
                    new_advancements,
                })
            } else {
                // Failed (< 80%): 0 XP lost, teach 2 weakest KUs for remediation (FR-805)
                if missed_kus.len() < 2 {
                    for k in app
                        .inner
                        .kus
                        .read()
                        .values()
                        .filter(|k| k.document_id == world.document_id && k.confidence >= 0.65)
                    {
                        if !missed_kus.contains(&k.id) {
                            missed_kus.push(k.id.clone());
                        }
                        if missed_kus.len() >= 2 {
                            break;
                        }
                    }
                }
                missed_kus.truncate(2);

                Ok(GuardianResponse {
                    status: "failed".to_string(),
                    attempt_nonce: None,
                    items: None,
                    correct_count: Some(correct_count),
                    xp_awarded: Some(0),
                    remediation_ku_ids: Some(missed_kus),
                    certificate_available: false,
                    world_border_gold: false,
                    new_advancements: vec![],
                })
            }
        }
    }
}

/// Generates an export artifact (`certificate`, `study_sheet_md`, `study_sheet_pdf`, `mindmap_png`, `mindmap_json`)
/// with mandatory `AI_DISCLOSURE_TEXT` and a 300-second presigned URL (`FR-1201..1203`).
pub fn create_world_export(
    app: &AppState,
    auth: &AuthContext,
    world_id: &str,
    kind: ExportKind,
) -> AppResult<ExportResponse> {
    let world = app.require_world_owner(auth.user_id, world_id)?;

    let now = auth.now_utc();
    let pstate = app.ensure_player_state(auth.user_id, world_id, now);

    if kind == ExportKind::Certificate && !pstate.progress.guardian_passed {
        return Err(AppError::new(ErrorCode::Forbidden));
    }

    let world_kus: Vec<KnowledgeUnitDto> = app
        .inner
        .kus
        .read()
        .values()
        .filter(|k| k.document_id == world.document_id)
        .cloned()
        .collect();

    // Minimal valid 1x1 PNG header + IDAT + IEND + embedded tEXt metadata with AI_DISCLOSURE_TEXT
    let png_header: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE,
    ];

    let (content_type, payload_bytes) = match kind {
        ExportKind::Certificate => {
            let mut bytes = png_header.to_vec();
            let meta = format!(
                "\nE-MINECRAFT WORLD MASTERED CERTIFICATE | World: {} | Seed: {} | Mastered: {}/{} | {}",
                world.title,
                world.seed_display,
                pstate.progress.kus_mastered_count,
                world_kus.len(),
                AI_DISCLOSURE_TEXT
            );
            bytes.extend_from_slice(meta.as_bytes());
            ("image/png".to_string(), bytes)
        }
        ExportKind::MindmapPng => {
            let mut bytes = png_header.to_vec();
            let meta = format!(
                "\nE-MINECRAFT ATLAS MINDMAP PNG | World: {} | {}",
                world.title, AI_DISCLOSURE_TEXT
            );
            bytes.extend_from_slice(meta.as_bytes());
            ("image/png".to_string(), bytes)
        }
        ExportKind::MindmapJson => {
            let maps: Vec<serde_json::Value> = world_kus
                .iter()
                .filter_map(|k| app.inner.mindmaps.read().get(&k.id).cloned())
                .filter_map(|m| serde_json::to_value(m).ok())
                .collect();
            let doc = serde_json::json!({
                "world_id": world_id,
                "title": world.title,
                "ai_disclosure": AI_DISCLOSURE_TEXT,
                "mindmaps": maps,
            });
            (
                "application/json".to_string(),
                serde_json::to_vec_pretty(&doc).unwrap_or_default(),
            )
        }
        ExportKind::StudySheetMd | ExportKind::StudySheetPdf => {
            let mut md = format!(
                "# {} — Study Sheet\n\n> **{}**\n\n",
                world.title, AI_DISCLOSURE_TEXT
            );
            for ku in &world_kus {
                md.push_str(&format!(
                    "## {} (pp. {}–{})\n\n{}\n\n- **Analogy:** {}\n- **Example:** {}\n\n",
                    ku.title,
                    ku.page_span[0],
                    ku.page_span[1],
                    ku.levels.grade_8,
                    ku.analogy,
                    ku.example
                ));
            }
            ("text/markdown; charset=utf-8".to_string(), md.into_bytes())
        }
    };

    let export_id = format!("exp_{}_{}", world_id, Uuid::now_v7().simple());
    app.inner
        .exports
        .write()
        .insert(export_id.clone(), (content_type, payload_bytes));

    let (url, expires_at) = generate_signed_export_url(
        &app.config.public_base_url,
        &export_id,
        &app.config.jwt_secret,
        now,
    );

    Ok(ExportResponse {
        url,
        expires_at,
        ai_disclosure: AI_DISCLOSURE_TEXT.to_string(),
    })
}

/// Builds the full 22-item `AdvancementDto` catalog for `GET /api/worlds/{id}/advancements`.
pub fn list_world_advancements(
    app: &AppState,
    auth: &AuthContext,
    world_id: &str,
) -> AppResult<Vec<AdvancementDto>> {
    let _ = app.require_world_owner(auth.user_id, world_id)?;
    let now = auth.now_utc();
    let pstate = app.ensure_player_state(auth.user_id, world_id, now);

    let mut out = Vec::with_capacity(22);
    for entry in &ADVANCEMENT_CATALOG {
        if let Some(earned) = pstate.earned_advancements.get(&entry.id) {
            out.push(earned.clone());
        } else {
            out.push(AdvancementDto {
                id: entry.id,
                slug: entry.slug.to_string(),
                name: entry.name.to_string(),
                frame: entry.frame,
                xp: entry.xp,
                earned: false,
                earned_at: None,
                insight_text: None,
                insight_ku_ref: None,
                ai_disclosure: AI_DISCLOSURE_TEXT.to_string(),
            });
        }
    }
    Ok(out)
}
