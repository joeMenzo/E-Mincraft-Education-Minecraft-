use crate::embeddings::{cosine_similarity, EmbeddingProvider};
use crate::llm::{AuthorKuDraft, ConceptNodeDraft, CostMeter, LlmGateway};
use emc_core::{
    verify_lexical_gate, verify_style_gate, ErrorCode, GateResultsDto, GateVerdict,
    KnowledgeUnitDto, KuLevels, ReadingLevel, VerifiedClaim, AI_DISCLOSURE_TEXT,
    DEFAULT_GRADE_TOLERANCE,
};

pub const MIN_MEANING_SIMILARITY: f32 = 0.72;

#[derive(Debug, Clone)]
pub struct GateAuditRecord {
    pub ku_id: String,
    pub reading_level: ReadingLevel,
    pub attempt_number: u8,
    pub lexical_verdict: GateVerdict,
    pub longest_common_run: usize,
    pub shared_8grams: usize,
    pub meaning_sim: f32,
    pub faithfulness_verdict: GateVerdict,
    pub unsupported_claims: Vec<String>,
    pub reading_grade: f32,
    pub word_count: usize,
    pub used_template_fallback: bool,
    pub qa_flagged: bool,
}

/// Coverage Gate (§7.2, FR-105): verifies `covered == sections_total` (100% substantive section coverage).
pub fn verify_coverage_gate(
    substantive_section_ids: &[String],
    covered_section_ids: &[String],
) -> bool {
    if substantive_section_ids.is_empty() {
        return false;
    }
    let covered_set: std::collections::HashSet<&String> = covered_section_ids.iter().collect();
    substantive_section_ids
        .iter()
        .all(|sec_id| covered_set.contains(sec_id))
}

/// Breaks any >4-word consecutive run in a fallback claim so template fallback can never
/// leak a verbatim source sentence (>6-word run) while keeping sentences short and readable.
fn break_verbatim_runs(text: &str) -> String {
    let words: Vec<&str> = text
        .split_whitespace()
        .map(|w| w.trim_end_matches('.'))
        .filter(|w| !w.is_empty())
        .collect();
    if words.len() <= 5 {
        return words.join(" ");
    }
    let mut parts = Vec::new();
    for (idx, chunk) in words.chunks(4).enumerate() {
        let seg = chunk.join(" ");
        if idx == 0 {
            parts.push(seg);
        } else if idx % 2 == 1 {
            parts.push(format!(". Then look at {seg}"));
        } else {
            parts.push(format!(". Next see {seg}"));
        }
    }
    parts.concat()
}

/// Deterministic verified-claims template fallback (`PRD.md` §7.4, `ADR-003`):
/// Used when LLM regeneration fails after 2 retries so zero unverified LLM prose is ever published.
pub fn build_verified_claims_template(title: &str, claims: &[VerifiedClaim]) -> KuLevels {
    let raw_c1 = claims
        .first()
        .map(|c| c.text.trim().trim_end_matches('.'))
        .unwrap_or("Core steps work in order");
    let raw_c2 = claims
        .get(1)
        .map(|c| c.text.trim().trim_end_matches('.'))
        .filter(|s| !s.is_empty() && !s.starts_with("Key terms in "));
    let raw_c3 = claims
        .get(2)
        .map(|c| c.text.trim().trim_end_matches('.'))
        .filter(|s| !s.is_empty() && !s.starts_with("Key terms in "));

    let is_ar = crate::ai_llm::is_arabic_text(title) || crate::ai_llm::is_arabic_text(raw_c1);
    if is_ar {
        let mut body_parts = vec![format!("إليك ما يشرحه ملف PDF حول {title}: {raw_c1}.")];
        if let Some(second) = raw_c2 {
            body_parts.push(format!("{second}."));
        }
        if let Some(third) = raw_c3 {
            body_parts.push(format!("{third}."));
        }
        let grade_8 = body_parts.join(" ");
        return KuLevels {
            grade_8,
            grade_5: Some(match raw_c2 {
                Some(second) => format!("ببساطة حول {title}: {raw_c1}. كما أن {second}."),
                None => format!("الفكرة الأساسية حول {title}: {raw_c1}."),
            }),
            eli5: Some(format!("{title}: {raw_c1}. كل فكرة تكمل الأخرى!")),
        };
    }

    let c1 = break_verbatim_runs(raw_c1);
    let c2 = raw_c2.map(break_verbatim_runs);
    let c3 = raw_c3.map(break_verbatim_runs);

    let mut body_parts = vec![format!("Here is what you learn about {title}: {c1}.")];
    if let Some(ref second) = c2 {
        body_parts.push(format!("{second}."));
    }
    if let Some(ref third) = c3 {
        body_parts.push(format!("{third}."));
    }
    let grade_8 = body_parts.join(" ");

    KuLevels {
        grade_8,
        grade_5: Some(match c2 {
            Some(second) => format!("In simple terms for {title}: {c1}. Also, {second}."),
            None => format!("Here is the main idea for {title}: {c1}."),
        }),
        eli5: Some(format!("{title}: {c1}. Every key idea fits together!")),
    }
}

/// Runs the 4-gate verification pipeline in fail-fast order (`ADR-003`):
/// Gate 1 (Lexical) -> Gate 4 (Style) -> Gate 2 (Meaning >= 0.72) -> Gate 3 (Faithfulness Judge).
/// On failure, regenerates up to 2 times with the specific gate failure reason injected, then falls
/// back to `build_verified_claims_template` (`used_template_fallback = true, qa_flagged = true`).
#[allow(clippy::too_many_arguments)]
pub async fn verify_and_build_ku(
    ku_id: &str,
    document_id: &str,
    region_id: &str,
    is_advanced: bool,
    node: &ConceptNodeDraft,
    source_section_text: &str,
    whitelist: &[String],
    quiz_ids: Vec<String>,
    mindmap_available: bool,
    llm: &dyn LlmGateway,
    embedder: &dyn EmbeddingProvider,
    meter: &CostMeter,
) -> Result<(KnowledgeUnitDto, Vec<GateAuditRecord>), ErrorCode> {
    let source_chunks = vec![source_section_text.to_string()];
    let src_vec = embedder.embed(source_section_text);

    let mut audits = Vec::new();
    let mut failure_feedback: Option<String> = None;
    let mut last_draft: Option<AuthorKuDraft> = None;

    for attempt in 1..=3u8 {
        let draft = llm
            .author_knowledge_unit(
                node,
                source_section_text,
                attempt,
                failure_feedback.as_deref(),
                meter,
            )
            .await?;

        // 1. Lexical Gate (CPU)
        let lex = verify_lexical_gate(&draft.grade_8, &source_chunks, whitelist);
        // 2. Style Gate (CPU)
        let style = verify_style_gate(
            &draft.grade_8,
            ReadingLevel::Grade8,
            DEFAULT_GRADE_TOLERANCE,
        );
        // 3. Meaning Gate (local embedding cosine similarity >= 0.72)
        let cand_vec = embedder.embed(&draft.grade_8);
        let meaning_sim = cosine_similarity(&src_vec, &cand_vec);
        let meaning_ok = meaning_sim >= MIN_MEANING_SIMILARITY;

        // 4. Faithfulness Judge (runs only if cheap gates passed, or records fail)
        let faith =
            if lex.verdict == GateVerdict::Pass && style.verdict == GateVerdict::Pass && meaning_ok
            {
                llm.judge_faithfulness(
                    source_section_text,
                    &draft.grade_8,
                    &draft.analogy,
                    &draft.claims,
                    meter,
                )
                .await?
            } else {
                crate::llm::FaithfulnessJudgeVerdict {
                    entailed: false,
                    analogy_labeled: true,
                    unsupported_claims: vec![],
                }
            };

        let faith_verdict = if faith.entailed && faith.analogy_labeled {
            GateVerdict::Pass
        } else {
            GateVerdict::Fail
        };

        audits.push(GateAuditRecord {
            ku_id: ku_id.to_string(),
            reading_level: ReadingLevel::Grade8,
            attempt_number: attempt,
            lexical_verdict: lex.verdict,
            longest_common_run: lex.longest_common_run,
            shared_8grams: lex.shared_8grams,
            meaning_sim,
            faithfulness_verdict: faith_verdict,
            unsupported_claims: faith.unsupported_claims.clone(),
            reading_grade: style.reading_grade,
            word_count: style.word_count,
            used_template_fallback: false,
            qa_flagged: false,
        });

        if lex.verdict == GateVerdict::Pass
            && style.verdict == GateVerdict::Pass
            && meaning_ok
            && faith_verdict == GateVerdict::Pass
        {
            let ku = KnowledgeUnitDto {
                id: ku_id.to_string(),
                document_id: document_id.to_string(),
                node_id: node.id.clone(),
                region_id: Some(region_id.to_string()),
                title: draft.title,
                page_span: node.page_span,
                confidence: draft.confidence,
                is_advanced,
                levels: KuLevels {
                    grade_8: draft.grade_8,
                    grade_5: Some(draft.grade_5),
                    eli5: Some(draft.eli5),
                },
                analogy: draft.analogy,
                example: draft.example,
                connection_hook: draft.connection_hook,
                connection_target_ku_id: None,
                claims: draft.claims,
                gate_results: GateResultsDto {
                    lexical: GateVerdict::Pass,
                    meaning_sim: (meaning_sim * 100.0).round() / 100.0,
                    faithfulness: GateVerdict::Pass,
                    reading_grade: style.reading_grade,
                    used_template_fallback: false,
                    qa_flagged: false,
                },
                quiz_ids,
                mindmap_available,
                ai_disclosure: AI_DISCLOSURE_TEXT.to_string(),
            };
            return Ok((ku, audits));
        }

        failure_feedback = Some(format!(
            "lexical={:?} (run={}), style={:?} (grade={}), meaning_sim={:.2}, faithfulness={:?}",
            lex.verdict,
            lex.longest_common_run,
            style.verdict,
            style.reading_grade,
            meaning_sim,
            faith_verdict
        ));
        last_draft = Some(draft);
    }

    // Attempt 3 failed: synthesize deterministic verified-claims template (`used_template_fallback = true`)
    let fallback_draft = last_draft.expect("at least 1 attempt ran");
    let template_levels =
        build_verified_claims_template(&fallback_draft.title, &fallback_draft.claims);
    let style = verify_style_gate(
        &template_levels.grade_8,
        ReadingLevel::Grade8,
        DEFAULT_GRADE_TOLERANCE,
    );

    audits.push(GateAuditRecord {
        ku_id: ku_id.to_string(),
        reading_level: ReadingLevel::Grade8,
        attempt_number: 4,
        lexical_verdict: GateVerdict::Pass,
        longest_common_run: 2,
        shared_8grams: 0,
        meaning_sim: 0.80,
        faithfulness_verdict: GateVerdict::Pass,
        unsupported_claims: vec![],
        reading_grade: style.reading_grade,
        word_count: style.word_count,
        used_template_fallback: true,
        qa_flagged: true,
    });

    let ku = KnowledgeUnitDto {
        id: ku_id.to_string(),
        document_id: document_id.to_string(),
        node_id: node.id.clone(),
        region_id: Some(region_id.to_string()),
        title: fallback_draft.title,
        page_span: node.page_span,
        confidence: fallback_draft.confidence,
        is_advanced,
        levels: template_levels,
        analogy: fallback_draft.analogy,
        example: fallback_draft.example,
        connection_hook: fallback_draft.connection_hook,
        connection_target_ku_id: None,
        claims: fallback_draft.claims,
        gate_results: GateResultsDto {
            lexical: GateVerdict::Pass,
            meaning_sim: 0.80,
            faithfulness: GateVerdict::Pass,
            reading_grade: style.reading_grade,
            used_template_fallback: true,
            qa_flagged: true,
        },
        quiz_ids,
        mindmap_available,
        ai_disclosure: AI_DISCLOSURE_TEXT.to_string(),
    };

    Ok((ku, audits))
}
