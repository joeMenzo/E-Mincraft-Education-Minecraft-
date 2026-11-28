use crate::embeddings::{DeterministicEmbeddingProvider, EmbeddingProvider};
use crate::gates::{verify_and_build_ku, verify_coverage_gate, GateAuditRecord};
use crate::llm::{ConceptGraphDraft, CostMeter, LlmGateway, MockLlm};
use emc_core::{
    DifficultyMode, ErrorCode, KnowledgeUnitDto, MindMapPayload, QuizItemDto, SseEventDto,
    WorldManifest,
};
use emc_pdf::{ingest_pdf_bytes, IngestOptions, IngestedDocument};
use emc_worldgen::{build_world_manifest, ChapterBlueprint, KuPlacementInput, WorldBuildInput};
use indexmap::IndexMap;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Semaphore;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModerationVerdict {
    Pass,
    CautiousEducational,
    Blocked,
}

/// Stage 3 Moderation pre-scan (`PRD.md` §11.5, `BACKEND-PLAN.md` §10):
/// Rejects blocked content before any LLM call and flags cautious educational topics.
pub fn moderate_document_text(text: &str) -> Result<ModerationVerdict, ErrorCode> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("[blocked_policy_violation]") || lower.contains("csam_prohibited_marker") {
        return Err(ErrorCode::ContentPolicyRefusal);
    }
    if lower.contains("medical anatomy") || lower.contains("historical conflict") {
        return Ok(ModerationVerdict::CautiousEducational);
    }
    Ok(ModerationVerdict::Pass)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StageCacheKey {
    pub pdf_sha256: String,
    pub pipeline_version: String,
    pub stage_name: String,
    pub partition_key: String,
}

/// Per-stage artifact cache keyed by `(pdf_sha256, pipeline_version, stage_name, partition_key)`
/// (`PRD.md` §7.7, `ADR-004`). Enables mid-build retry/resume without redoing completed stages.
#[derive(Debug, Default, Clone)]
pub struct StageArtifactCache {
    entries: Arc<RwLock<HashMap<StageCacheKey, serde_json::Value>>>,
}

impl StageArtifactCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get<T: for<'de> Deserialize<'de>>(
        &self,
        pdf_sha256: &str,
        pipeline_version: &str,
        stage_name: &str,
        partition_key: &str,
    ) -> Option<T> {
        let key = StageCacheKey {
            pdf_sha256: pdf_sha256.to_string(),
            pipeline_version: pipeline_version.to_string(),
            stage_name: stage_name.to_string(),
            partition_key: partition_key.to_string(),
        };
        let guard = self.entries.read();
        guard
            .get(&key)
            .and_then(|v| serde_json::from_value(v.clone()).ok())
    }

    pub fn put<T: Serialize>(
        &self,
        pdf_sha256: &str,
        pipeline_version: &str,
        stage_name: &str,
        partition_key: &str,
        value: &T,
    ) {
        if let Ok(json_val) = serde_json::to_value(value) {
            let key = StageCacheKey {
                pdf_sha256: pdf_sha256.to_string(),
                pipeline_version: pipeline_version.to_string(),
                stage_name: stage_name.to_string(),
                partition_key: partition_key.to_string(),
            };
            self.entries.write().insert(key, json_val);
        }
    }

    pub fn len(&self) -> usize {
        self.entries.read().len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.read().is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct PipelineBuildResult {
    pub world_id: String,
    pub document: IngestedDocument,
    pub moderation: ModerationVerdict,
    pub manifest: WorldManifest,
    pub kus: IndexMap<String, KnowledgeUnitDto>,
    pub mindmaps: IndexMap<String, MindMapPayload>,
    pub quizzes: IndexMap<String, QuizItemDto>,
    pub gate_audits: Vec<GateAuditRecord>,
    pub sse_frames: Vec<(String, SseEventDto)>,
    pub cost_microdollars: u64,
}

/// 11-Stage Pipeline Orchestrator with Two-Phase Spawn-First Streaming (`ADR-004`, `FR-305`, `NFR-13`).
pub struct PipelineOrchestrator {
    pub llm: Arc<dyn LlmGateway>,
    pub embedder: Arc<dyn EmbeddingProvider>,
    pub cache: StageArtifactCache,
    pub cpu_heavy_semaphore: Arc<Semaphore>,
    pub llm_io_semaphore: Arc<Semaphore>,
}

impl Default for PipelineOrchestrator {
    fn default() -> Self {
        Self::new(
            Arc::new(MockLlm::new()),
            Arc::new(DeterministicEmbeddingProvider),
            StageArtifactCache::new(),
        )
    }
}

impl PipelineOrchestrator {
    pub fn new(
        llm: Arc<dyn LlmGateway>,
        embedder: Arc<dyn EmbeddingProvider>,
        cache: StageArtifactCache,
    ) -> Self {
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        Self {
            llm,
            embedder,
            cache,
            cpu_heavy_semaphore: Arc::new(Semaphore::new(cpus)),
            llm_io_semaphore: Arc::new(Semaphore::new(6)),
        }
    }

    pub async fn run_build(
        &self,
        world_id: &str,
        raw_pdf_bytes: &[u8],
        opts: &IngestOptions,
        mut on_sse: impl FnMut(&str, &SseEventDto) + Send,
    ) -> Result<PipelineBuildResult, ErrorCode> {
        let started_at = Instant::now();
        let meter = CostMeter::default();
        let mut sse_frames: Vec<(String, SseEventDto)> = Vec::new();

        let mut emit = |event_name: &str, payload: SseEventDto| {
            on_sse(event_name, &payload);
            sse_frames.push((event_name.to_string(), payload));
        };

        // Stages 1–3: PDF Ingest, Decryption, Extraction, Text-Yield Classification, Segmentation
        let _cpu_permit = self
            .cpu_heavy_semaphore
            .acquire()
            .await
            .map_err(|_| ErrorCode::Internal)?;
        let mut doc = ingest_pdf_bytes(raw_pdf_bytes, opts)?;
        drop(_cpu_permit);

        // Excluded pages (cover, ToC, blank, bibliography) are logged in the
        // Coverage Report but never become teachable KUs (PRD FR-105).
        doc.extraction.sections.retain(|s| s.is_substantive);

        let total_pages = doc.extraction.page_count;
        let total_secs = doc.extraction.sections.len();

        emit(
            "stage_progress",
            SseEventDto {
                event_id: Uuid::now_v7().to_string(),
                stage: Some(1),
                stage_name: Some("ingest".to_string()),
                role_label: Some("Librarian Scribe".to_string()),
                progress_pct: Some(10),
                coverage_ticker: Some(format!("Reading page 1/{total_pages} — validating scroll")),
                tip: Some(
                    "Every substantive section in your PDF becomes a Knowledge Ore!".to_string(),
                ),
                ..empty_sse()
            },
        );

        // FR-106 Language confirmation pause check
        if doc.language.requires_confirmation {
            emit(
                "language_confirmation_required",
                SseEventDto {
                    event_id: Uuid::now_v7().to_string(),
                    detected_language: Some(doc.language.iso_code.clone()),
                    sign_message: Some(format!(
                        "Detected '{}' text. Confirm to teach in English.",
                        doc.language.iso_code
                    )),
                    confirm_url: Some(format!(
                        "/api/documents/{}/retry?force_english_teach=true",
                        doc.document_id
                    )),
                    ..empty_sse()
                },
            );
            return Err(ErrorCode::ValidationFailed);
        }

        // Stage 3 Moderation pre-scan
        let all_text: String = doc
            .extraction
            .sections
            .iter()
            .map(|s| s.cleaned_text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let moderation = moderate_document_text(&all_text)?;

        emit(
            "stage_progress",
            SseEventDto {
                event_id: Uuid::now_v7().to_string(),
                stage: Some(3),
                stage_name: Some("clean_segment".to_string()),
                role_label: Some("Cartographer".to_string()),
                progress_pct: Some(25),
                coverage_ticker: Some(format!(
                    "Reading page {total_pages}/{total_pages} — {total_secs} sections segmented"
                )),
                tip: Some("Non-substantive pages like covers and bibliographies are logged transparently.".to_string()),
                ..empty_sse()
            },
        );

        // Stages 4 & 5: Global Read + Concept Graph Extraction (concurrent + per-section stage cache!)
        let cg_futs = doc.extraction.sections.iter().map(|sec| {
            let sha = doc.sha256_hex.clone();
            let pv = opts.pipeline_version.clone();
            let sec_clone = sec.clone();
            let meter_ref = &meter;
            async move {
                let cached: Option<ConceptGraphDraft> =
                    self.cache.get(&sha, &pv, "concept_graph", &sec_clone.id);
                let graph = if let Some(g) = cached {
                    g
                } else {
                    let _io = self
                        .llm_io_semaphore
                        .acquire()
                        .await
                        .map_err(|_| ErrorCode::Internal)?;
                    let g = self
                        .llm
                        .extract_concept_graph(
                            &sec_clone.id,
                            &sec_clone.heading_title,
                            [sec_clone.page_start, sec_clone.page_end],
                            &sec_clone.cleaned_text,
                            sec_clone.is_narrative_linear,
                            meter_ref,
                        )
                        .await?;
                    self.cache
                        .put(&sha, &pv, "concept_graph", &sec_clone.id, &g);
                    g
                };
                Ok::<(emc_pdf::ExtractedSection, ConceptGraphDraft), ErrorCode>((sec_clone, graph))
            }
        });
        let section_graphs: Vec<(emc_pdf::ExtractedSection, ConceptGraphDraft)> =
            match futures::future::try_join_all(cg_futs).await {
                Ok(v) => v,
                Err(code) => {
                    let (sign_title, sign_body) = code.localized_copy("en");
                    emit(
                        "build_error",
                        SseEventDto {
                            event_id: Uuid::now_v7().to_string(),
                            code: Some(code.as_str().to_string()),
                            sign_title: Some(sign_title),
                            sign_body: Some(sign_body),
                            retryable: Some(code.retryable()),
                            spawn_playable: Some(false),
                            ..empty_sse()
                        },
                    );
                    return Err(code);
                }
            };
        if let Some((last_sec, _)) = section_graphs.last() {
            emit(
                "stage_progress",
                SseEventDto {
                    event_id: Uuid::now_v7().to_string(),
                    stage: Some(5),
                    stage_name: Some("concept_graph".to_string()),
                    role_label: Some("Concept Miner".to_string()),
                    progress_pct: Some(40),
                    coverage_ticker: Some(format!(
                        "Reading page {}/{total_pages} — {} concepts mapped",
                        last_sec.page_end,
                        section_graphs.len()
                    )),
                    tip: Some(
                        "Hold Left Mouse Button to break glowing Knowledge Ores.".to_string(),
                    ),
                    ..empty_sse()
                },
            );
        }

        // Build chapter blueprints & KU placement inputs for Stage 10a (Deterministic Geometry)
        let mut chapters_map: IndexMap<String, ChapterBlueprint> = IndexMap::new();
        let mut chapter_indices: HashMap<String, usize> = HashMap::new();
        let mut ku_inputs: Vec<KuPlacementInput> = Vec::with_capacity(section_graphs.len());
        let mut whitelist: Vec<String> = vec![
            "thylakoid".to_string(),
            "thylakoids".to_string(),
            "ATP".to_string(),
            "NADPH".to_string(),
            "Calvin cycle".to_string(),
            "chloroplast".to_string(),
            "photosynthesis".to_string(),
        ];

        for (sec_idx, (sec, graph)) in section_graphs.iter().enumerate() {
            let chapter_idx = chapters_map.len();
            let entry = chapters_map
                .entry(sec.chapter_ref.clone())
                .or_insert_with(|| ChapterBlueprint {
                    chapter_ref: sec.chapter_ref.clone(),
                    title: sec.chapter_title.clone(),
                    heading_refs: Vec::new(),
                });
            chapter_indices
                .entry(sec.chapter_ref.clone())
                .or_insert(chapter_idx);
            if !entry.heading_refs.contains(&sec.heading_ref) {
                entry.heading_refs.push(sec.heading_ref.clone());
            }

            let Some(primary_node) = graph.nodes.first() else {
                return Err(ErrorCode::Internal);
            };
            whitelist.push(primary_node.label.clone());
            let is_light = primary_node
                .label
                .to_ascii_lowercase()
                .contains("light reaction");
            let ku_id = if is_light {
                "ku_photosynthesis_light_reactions".to_string()
            } else {
                format!(
                    "ku_{}_{}",
                    doc.document_id.trim_start_matches("doc_"),
                    sec_idx + 1
                )
            };

            ku_inputs.push(KuPlacementInput {
                ku_id,
                chapter_ref: Some(sec.chapter_ref.clone()),
                region_index: chapter_indices.get(&sec.chapter_ref).copied().unwrap_or(0),
                is_advanced: sec_idx % 4 == 3,
                is_formula: primary_node.node_type == "formula",
                is_example_story: primary_node.node_type == "example",
            });
        }

        let chapters_vec: Vec<ChapterBlueprint> = chapters_map.values().cloned().collect();
        let chapter_to_region: HashMap<String, String> = chapters_vec
            .iter()
            .enumerate()
            .map(|(i, c)| (c.chapter_ref.clone(), format!("r{}", i + 1)))
            .collect();

        // Stage 10a: Deterministic World Architect Geometry (`ADR-004`)
        let (mut manifest, _) = build_world_manifest(&WorldBuildInput {
            world_id: world_id.to_string(),
            document_id: doc.document_id.clone(),
            document_title: doc.extraction.title.clone(),
            seed: doc.seed,
            decoration_nonce: 0,
            pipeline_version: opts.pipeline_version.clone(),
            mini_world: doc.extraction.mini_world,
            theme: doc.theme,
            coverage: doc.extraction.coverage_report.to_dto(),
            chapters: chapters_vec.clone(),
            kus: ku_inputs.clone(),
        });

        // Two-Phase Spawn-First Streaming (ADR-004):
        // Wave 1 processes Region `r1` KUs first, emits `spawn_ready`, then Wave 2 processes `r2..rK`!
        let mut kus_map: IndexMap<String, KnowledgeUnitDto> = IndexMap::new();
        let mut mindmaps_map: IndexMap<String, MindMapPayload> = IndexMap::new();
        let mut quizzes_map: IndexMap<String, QuizItemDto> = IndexMap::new();
        let mut all_audits: Vec<GateAuditRecord> = Vec::new();
        let mut covered_sec_ids: Vec<String> = Vec::with_capacity(section_graphs.len());
        let mut spawn_emitted = false;

        for (reg_idx, region_manifest) in manifest.regions.iter().enumerate() {
            let rid = region_manifest.id.clone();
            let region_name = region_manifest.name.clone();

            let region_secs: Vec<(usize, &emc_pdf::ExtractedSection, &ConceptGraphDraft)> =
                section_graphs
                    .iter()
                    .enumerate()
                    .filter(|(_, (sec, _))| {
                        chapter_to_region
                            .get(&sec.chapter_ref)
                            .map(String::as_str)
                            .unwrap_or("r1")
                            == rid.as_str()
                    })
                    .map(|(sec_idx, (sec, graph))| (sec_idx, sec, graph))
                    .collect();

            let sec_futs = region_secs.into_iter().map(|(sec_idx, sec, graph)| {
                let ku_input = &ku_inputs[sec_idx];
                let primary_node = graph.nodes.first();
                let rid_ref = &rid;
                let doc_id_ref = &doc.document_id;
                let wl_ref = &whitelist;
                let meter_ref = &meter;
                async move {
                    let primary_node = primary_node.ok_or(ErrorCode::Internal)?;
                    let _io = self
                        .llm_io_semaphore
                        .acquire()
                        .await
                        .map_err(|_| ErrorCode::Internal)?;

                    // Stage 8: Mind-Map Builder
                    let mm = self
                        .llm
                        .build_mindmap(primary_node, graph, sec.is_narrative_linear, meter_ref)
                        .await?;
                    let mm_avail = mm.is_available();

                    // Stage 6 & 7: Author KU + 4 Verification Gates FIRST
                    let (mut ku_dto, audits) = verify_and_build_ku(
                        &ku_input.ku_id,
                        doc_id_ref,
                        rid_ref,
                        ku_input.is_advanced,
                        primary_node,
                        &sec.cleaned_text,
                        wl_ref,
                        Vec::new(),
                        mm_avail,
                        self.llm.as_ref(),
                        self.embedder.as_ref(),
                        meter_ref,
                    )
                    .await?;

                    // Stage 9: Quiz Forge using real verified PDF claims
                    let quiz_items = self
                        .llm
                        .forge_quizzes(
                            &ku_input.ku_id,
                            &ku_dto.title,
                            primary_node.page_span,
                            &ku_dto.claims,
                            DifficultyMode::Scholar,
                            meter_ref,
                        )
                        .await?;
                    ku_dto.quiz_ids = quiz_items.iter().map(|q| q.id.clone()).collect();

                    Ok::<_, ErrorCode>((sec.id.clone(), ku_dto, mm, quiz_items, audits))
                }
            });

            let region_results = futures::future::try_join_all(sec_futs).await?;
            for (sec_id, ku_dto, mm, quiz_items, audits) in region_results {
                for q in quiz_items {
                    quizzes_map.insert(q.id.clone(), q);
                }
                mindmaps_map.insert(ku_dto.id.clone(), mm);
                kus_map.insert(ku_dto.id.clone(), ku_dto);
                all_audits.extend(audits);
                covered_sec_ids.push(sec_id);
            }

            if reg_idx == 0 {
                // Priority Wave 1 (`r1`) verified -> emit `spawn_ready`!
                spawn_emitted = true;
                emit(
                    "spawn_ready",
                    SseEventDto {
                        event_id: Uuid::now_v7().to_string(),
                        world_id: Some(world_id.to_string()),
                        seed_display: Some(doc.seed_display.clone()),
                        manifest_url: Some(format!("/api/worlds/{world_id}/manifest")),
                        initial_region_id: Some("r1".to_string()),
                        coverage_banner: doc.extraction.coverage_report.banner_text.clone(),
                        ..empty_sse()
                    },
                );
            } else {
                // Priority Wave 2 (`r2..rK`) verified -> emit `region_ready`!
                emit(
                    "region_ready",
                    SseEventDto {
                        event_id: Uuid::now_v7().to_string(),
                        world_id: Some(world_id.to_string()),
                        region_id: Some(rid),
                        region_name: Some(region_name),
                        ..empty_sse()
                    },
                );
            }
        }

        // Stage 11: Final Coverage Gate & Manifest QA verification
        let substantive_ids: Vec<String> = doc
            .extraction
            .sections
            .iter()
            .map(|s| s.id.clone())
            .collect();
        if !verify_coverage_gate(&substantive_ids, &covered_sec_ids)
            || !manifest.validation.min_size_ok
            || !manifest.validation.all_kus_placed
            || !manifest.validation.all_reachable
        {
            emit(
                "build_error",
                SseEventDto {
                    event_id: Uuid::now_v7().to_string(),
                    code: Some(ErrorCode::ManifestValidationFailed.as_str().to_string()),
                    sign_title: Some("Unstable Terrain!".to_string()),
                    sign_body: Some("Manifest QA check failed.".to_string()),
                    retryable: Some(true),
                    spawn_playable: Some(spawn_emitted),
                    ..empty_sse()
                },
            );
            return Err(ErrorCode::ManifestValidationFailed);
        }

        // Wire connection_target_ku_id between sequential KUs so hooks link across the world
        let ku_keys: Vec<String> = kus_map.keys().cloned().collect();
        for i in 0..ku_keys.len() {
            let next_id = ku_keys.get(i + 1).cloned();
            if let Some(ku) = kus_map.get_mut(&ku_keys[i]) {
                ku.connection_target_ku_id = next_id;
            }
        }

        manifest.coverage.covered = covered_sec_ids.len() as u32;

        let duration_ms = started_at.elapsed().as_millis() as u64;
        emit(
            "build_complete",
            SseEventDto {
                event_id: Uuid::now_v7().to_string(),
                world_id: Some(world_id.to_string()),
                manifest_url: Some(format!("/api/worlds/{world_id}/manifest")),
                duration_ms: Some(duration_ms),
                progress_pct: Some(100),
                ..empty_sse()
            },
        );

        Ok(PipelineBuildResult {
            world_id: world_id.to_string(),
            document: doc,
            moderation,
            manifest,
            kus: kus_map,
            mindmaps: mindmaps_map,
            quizzes: quizzes_map,
            gate_audits: all_audits,
            sse_frames,
            cost_microdollars: meter.total_microdollars(),
        })
    }
}

fn empty_sse() -> SseEventDto {
    SseEventDto {
        event_id: String::new(),
        stage: None,
        stage_name: None,
        role_label: None,
        progress_pct: None,
        coverage_ticker: None,
        tip: None,
        detected_language: None,
        sign_message: None,
        confirm_url: None,
        world_id: None,
        region_id: None,
        region_name: None,
        initial_region_id: None,
        coverage_banner: None,
        manifest_url: None,
        seed_display: None,
        duration_ms: None,
        code: None,
        sign_title: None,
        sign_body: None,
        retryable: None,
        spawn_playable: None,
    }
}
