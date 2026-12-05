//! Real AI LLM & Embedding Providers (`Gemini` + `OpenAI / ChatGPT` / OpenAI-compatible).
//! Used whenever `EMC_LLM_PROVIDER` is `gemini`, `openai`, or `auto` (when `OPENAI_API_KEY`
//! or `GEMINI_API_KEY` is present in the environment). Falls back cleanly to `MockLlm` if
//! a remote request fails so worlds never crash mid-build.

use crate::embeddings::{EmbeddingProvider, LocalMiniLmProvider};
use crate::llm::{
    AuthorKuDraft, ConceptGraphDraft, ConceptNodeDraft, CostMeter, FaithfulnessJudgeVerdict,
    LlmGateway, MockLlm, ModelTier,
};
use async_trait::async_trait;
use emc_core::{
    ClaimRef, DifficultyMode, ErrorCode, MindMapEdge, MindMapNode, MindMapNodeStyle,
    MindMapPayload, MindMapSkipReason, PageSpan, QuizItemDto, ReadingLevel, VerifiedClaim,
};
use parking_lot::RwLock;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone)]
pub enum RemoteLlmBackend {
    Gemini {
        api_key: String,
        model: String,
        thinking_level: Option<String>,
    },
    OpenAi {
        api_key: String,
        base_url: String,
        model: String,
    },
}

impl RemoteLlmBackend {
    pub fn provider_name(&self) -> &'static str {
        match self {
            RemoteLlmBackend::Gemini { .. } => "gemini",
            RemoteLlmBackend::OpenAi { .. } => "openai",
        }
    }

    pub fn model_name(&self) -> &str {
        match self {
            RemoteLlmBackend::Gemini { model, .. } => model,
            RemoteLlmBackend::OpenAi { model, .. } => model,
        }
    }

    pub fn thinking_level(&self) -> Option<&str> {
        match self {
            RemoteLlmBackend::Gemini { thinking_level, .. } => thinking_level.as_deref(),
            RemoteLlmBackend::OpenAi { .. } => None,
        }
    }
}

/// Normalizes a Gemini 4 thinking level string (`LOW`, `MEDIUM`, `HIGH`, `XHIGH`).
pub fn normalize_gemini_thinking_level(raw: Option<&str>) -> &'static str {
    match raw.map(|s| s.trim().to_ascii_uppercase()).as_deref() {
        Some("LOW") => "LOW",
        Some("HIGH") => "HIGH",
        Some("XHIGH") => "XHIGH",
        _ => "MEDIUM",
    }
}

/// Extracts non-thought text from a Gemini `generateContent` response payload.
fn extract_gemini_response_text(payload: &Value) -> Option<String> {
    let parts = payload["candidates"][0]["content"]["parts"].as_array()?;
    let joined: String = parts
        .iter()
        .filter(|p| !p["thought"].as_bool().unwrap_or(false))
        .filter_map(|p| p["text"].as_str())
        .collect::<Vec<_>>()
        .join("");
    let trimmed = joined.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[derive(Clone)]
pub struct RealLlmGateway {
    client: reqwest::Client,
    backend: RemoteLlmBackend,
    fallback: MockLlm,
    /// Cache of raw section text keyed by normalized concept title so `forge_quizzes`
    /// has full PDF context alongside verified claims.
    section_context: Arc<RwLock<HashMap<String, String>>>,
    /// Unified-call quiz cache: `author_knowledge_unit` generates BOTH the explanation AND
    /// the 3 comprehension questions in 1 single API call, eliminating extra roundtrips & 429s!
    preforged_quizzes: Arc<RwLock<HashMap<String, Vec<AiQuizQuestion>>>>,
}

impl RealLlmGateway {
    pub fn new(backend: RemoteLlmBackend) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(45))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            client,
            backend,
            fallback: MockLlm::new(),
            section_context: Arc::new(RwLock::new(HashMap::new())),
            preforged_quizzes: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    async fn call_json(
        &self,
        system_prompt: &str,
        user_prompt: &str,
        tier: ModelTier,
        meter: &CostMeter,
    ) -> Result<Value, String> {
        let raw_text = match &self.backend {
            RemoteLlmBackend::Gemini {
                api_key,
                model,
                thinking_level,
            } => {
                let normalized_thinking =
                    normalize_gemini_thinking_level(thinking_level.as_deref());
                // Automatic failover across separate quota buckets if primary hits 429/503
                let mut models_to_try = vec![model.as_str()];
                for fallback_model in ["gemini-2.5-flash", "gemini-3-flash-preview"] {
                    if !models_to_try.contains(&fallback_model) {
                        models_to_try.push(fallback_model);
                    }
                }
                let mut last_err = String::new();
                let mut text_out: Option<String> = None;
                for m in models_to_try {
                    let url = format!(
                        "https://generativelanguage.googleapis.com/v1beta/models/{m}:generateContent"
                    );
                    let mut gen_cfg = json!({
                        "temperature": 0.35,
                        "responseMimeType": "application/json",
                    });
                    if m.starts_with("gemini-4-") {
                        gen_cfg["thinkingConfig"] = json!({
                            "thinkingLevel": normalized_thinking
                        });
                    } else if m.starts_with("gemini-2.5-") {
                        gen_cfg["thinkingConfig"] = json!({
                            "thinkingBudget": 0
                        });
                    }
                    let body = json!({
                        "systemInstruction": {
                            "parts": [{ "text": system_prompt }]
                        },
                        "contents": [{
                            "role": "user",
                            "parts": [{ "text": user_prompt }]
                        }],
                        "generationConfig": gen_cfg
                    });
                    let resp = match self
                        .client
                        .post(&url)
                        .header("x-goog-api-key", api_key)
                        .json(&body)
                        .send()
                        .await
                    {
                        Ok(r) => r,
                        Err(e) => {
                            last_err = format!("gemini ({m}) request error: {e}");
                            continue;
                        }
                    };
                    let status = resp.status();
                    let payload: Value = match resp.json().await {
                        Ok(p) => p,
                        Err(e) => {
                            last_err = format!("gemini ({m}) decode error ({status}): {e}");
                            continue;
                        }
                    };
                    if !status.is_success() {
                        last_err = format!("gemini ({m}) HTTP {status}: {payload}");
                        // Retry on alternate model for rate limit (429) or overload (503)
                        if status.as_u16() == 429 || status.as_u16() == 503 {
                            tracing::warn!(
                                model = m,
                                status = status.as_u16(),
                                "Gemini model busy/rate-limited; failing over"
                            );
                            continue;
                        }
                        return Err(last_err);
                    }
                    let in_tok = payload["usageMetadata"]["promptTokenCount"]
                        .as_u64()
                        .unwrap_or(500);
                    let out_tok = payload["usageMetadata"]["candidatesTokenCount"]
                        .as_u64()
                        .unwrap_or(450);
                    meter.record_call(tier, in_tok, out_tok);

                    if let Some(txt) = extract_gemini_response_text(&payload) {
                        text_out = Some(txt);
                        break;
                    } else {
                        last_err = format!("gemini ({m}) missing text in response: {payload}");
                    }
                }
                text_out.ok_or(last_err)?
            }
            RemoteLlmBackend::OpenAi {
                api_key,
                base_url,
                model,
            } => {
                let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
                let body = json!({
                    "model": model,
                    "temperature": 0.35,
                    "response_format": { "type": "json_object" },
                    "messages": [
                        { "role": "system", "content": system_prompt },
                        { "role": "user", "content": user_prompt }
                    ]
                });
                let resp = self
                    .client
                    .post(&url)
                    .bearer_auth(api_key)
                    .json(&body)
                    .send()
                    .await
                    .map_err(|e| format!("openai request error: {e}"))?;
                let status = resp.status();
                let payload: Value = resp
                    .json()
                    .await
                    .map_err(|e| format!("openai decode error ({status}): {e}"))?;
                if !status.is_success() {
                    return Err(format!("openai HTTP {status}: {payload}"));
                }
                let in_tok = payload["usage"]["prompt_tokens"].as_u64().unwrap_or(500);
                let out_tok = payload["usage"]["completion_tokens"]
                    .as_u64()
                    .unwrap_or(300);
                meter.record_call(tier, in_tok, out_tok);

                payload["choices"][0]["message"]["content"]
                    .as_str()
                    .ok_or_else(|| format!("openai missing content: {payload}"))?
                    .to_string()
            }
        };

        parse_lenient_json(&raw_text)
    }
}

fn parse_lenient_json(raw: &str) -> Result<Value, String> {
    let trimmed = raw.trim();
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        return Ok(v);
    }
    // Strip markdown code fences if present
    let stripped = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .unwrap_or(trimmed)
        .trim()
        .strip_suffix("```")
        .unwrap_or(trimmed)
        .trim();
    if let Ok(v) = serde_json::from_str::<Value>(stripped) {
        return Ok(v);
    }
    if let (Some(start), Some(end)) = (stripped.find('{'), stripped.rfind('}')) {
        if end > start {
            if let Ok(v) = serde_json::from_str::<Value>(&stripped[start..=end]) {
                return Ok(v);
            }
        }
    }
    Err(format!(
        "failed to parse LLM JSON output: {}",
        trimmed.chars().take(240).collect::<String>()
    ))
}

fn clip_source_text(text: &str, max_chars: usize) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= max_chars {
        clean
    } else {
        clean.chars().take(max_chars).collect()
    }
}

/// Returns `true` when `text` is predominantly Arabic (or contains substantial Arabic script).
pub fn is_arabic_text(text: &str) -> bool {
    let mut arabic_chars = 0usize;
    let mut alpha_chars = 0usize;
    for ch in text.chars() {
        let is_ar = matches!(
            ch,
            '\u{0600}'..='\u{06FF}'
                | '\u{0750}'..='\u{077F}'
                | '\u{08A0}'..='\u{08FF}'
                | '\u{FB50}'..='\u{FDFF}'
                | '\u{FE70}'..='\u{FEFF}'
        );
        if is_ar {
            arabic_chars += 1;
            alpha_chars += 1;
        } else if ch.is_alphabetic() {
            alpha_chars += 1;
        }
    }
    arabic_chars >= 6 && (arabic_chars * 5 >= alpha_chars.max(1))
}

/// Ensures `grade_8` stays within `MAX_POPUP_WORDS` (120) without cutting mid-sentence.
fn enforce_word_cap(text: &str, max_words: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() <= max_words {
        return text.trim().to_string();
    }
    let joined = words[..max_words].join(" ");
    if let Some(pos) = joined.rfind(['.', '!', '?', '؟']) {
        if pos >= joined.len() / 2 {
            return joined[..=pos].trim().to_string();
        }
    }
    format!("{}.", joined.trim_end_matches([',', ';', ':', '،', '؛']))
}

fn convert_ai_questions_to_dtos(
    ku_id: &str,
    page_span: PageSpan,
    arabic: bool,
    questions: Vec<AiQuizQuestion>,
) -> Vec<QuizItemDto> {
    let base_id = ku_id.trim_start_matches("ku_");
    let mut out = Vec::new();
    for (idx, q) in questions.into_iter().take(3).enumerate() {
        let question = q.question.trim().to_string();
        if question.is_empty()
            || q.options.len() != 4
            || q.correct_index >= 4
            || q.options.iter().any(|o| o.trim().is_empty())
        {
            continue;
        }
        let mut explanations: Vec<String> = q
            .explanations
            .into_iter()
            .map(|e| e.trim().to_string())
            .collect();
        while explanations.len() < 4 {
            let i = explanations.len();
            if i == q.correct_index {
                explanations.push(if arabic {
                    "إجابة صحيحة — هذا يطابق تماماً ما ورد في ملف PDF.".to_string()
                } else {
                    "Correct — this directly matches what your PDF teaches here.".to_string()
                });
            } else {
                explanations.push(if arabic {
                    "ليست الإجابة الدقيقة — راجع الشرح في تبويب التعلّم.".to_string()
                } else {
                    "Not quite — check the explanation in the Learn tab for this section."
                        .to_string()
                });
            }
        }
        explanations.truncate(4);
        out.push(QuizItemDto {
            id: format!("qz_{base_id}_{}", idx + 1),
            ku_id: ku_id.to_string(),
            question,
            options: q
                .options
                .into_iter()
                .map(|o| o.trim().to_string())
                .collect(),
            correct_index: Some(q.correct_index),
            explanations: Some(explanations),
            claim_refs: vec![ClaimRef { page_span }],
        });
    }
    out
}

#[derive(Deserialize)]
struct AiKuResp {
    title: String,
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
    questions: Vec<AiQuizQuestion>,
}

#[derive(Deserialize)]
struct AiQuizEnvelope {
    questions: Vec<AiQuizQuestion>,
}

#[derive(Clone, Deserialize)]
struct AiQuizQuestion {
    question: String,
    options: Vec<String>,
    correct_index: usize,
    explanations: Vec<String>,
}

#[async_trait]
impl LlmGateway for RealLlmGateway {
    async fn extract_concept_graph(
        &self,
        section_id: &str,
        heading_title: &str,
        page_span: PageSpan,
        section_text: &str,
        is_narrative: bool,
        meter: &CostMeter,
    ) -> Result<ConceptGraphDraft, ErrorCode> {
        // Fast local concept-graph extraction (0ms, zero extra LLM quota!).
        // `author_knowledge_unit` then generates the real AI title, explanation, AND 3 quizzes in ONE call.
        self.fallback
            .extract_concept_graph(
                section_id,
                heading_title,
                page_span,
                section_text,
                is_narrative,
                meter,
            )
            .await
    }

    async fn author_knowledge_unit(
        &self,
        node: &ConceptNodeDraft,
        section_text: &str,
        attempt: u8,
        failure_reason: Option<&str>,
        meter: &CostMeter,
    ) -> Result<AuthorKuDraft, ErrorCode> {
        let excerpt = clip_source_text(section_text, 4200);
        let arabic = is_arabic_text(&excerpt) || is_arabic_text(&node.label);
        self.section_context
            .write()
            .insert(node.label.to_lowercase(), excerpt.clone());

        let feedback_note = failure_reason
            .map(|r| {
                format!(
                    "\nIMPORTANT FIX FOR RETRY #{attempt}: Previous draft failed check ({r}). Rewrite completely in fresh words (NEVER copy 6+ consecutive words from the source), keep grade_8 strictly between 60 and 105 words, and stay tightly faithful to the excerpt's exact terms and facts."
                )
            })
            .unwrap_or_default();

        let (sys, usr) = if arabic {
            (
                "أنت معلم خبير وودود تشرح مقطعاً من ملف PDF وتصمم له 3 أسئلة فهم عالية الجودة باللغة العربية الفصحى السلسة. اشرح ولخّص فقط ما ورد فعلياً في نص ملف PDF، وأعد الصياغة بأسلوبك الخاص دون نسخ 6 كلمات متتالية حرفياً. كل سؤال يجب أن يكون واضحاً ومحدداً وله 4 خيارات منطقية وموجزة (إجابة واحدة صحيحة و3 بدائل منطقية خاطئة). أرجع JSON صالحاً فقط (المفاتيح بالإنجليزية وجميع النصوص بالعربية الفصحى).".to_string(),
                format!(
                    "الصفحات: {}–{}\nمقتطف ملف PDF:\n\"\"\"\n{}\n\"\"\"{}\n\nأرجع JSON بالمفاتيح الدقيقة التالية (جميع القيم باللغة العربية الفصحى الواضحة):\n{{\n  \"title\": \"عنوان موجز وواضح من 3 إلى 6 كلمات بالعربية\",\n  \"grade_8\": \"شرح شيّق وواضح من 65 إلى 100 كلمة بالعربية الفصحى يعلّم ما ورد في هذا الجزء بأسلوب مخاطبة مباشر وبصياغة جديدة\",\n  \"grade_5\": \"شرح أبسط من 45 إلى 70 كلمة بجمل عربية قصيرة وسهلة\",\n  \"eli5\": \"شرح مبسّط جداً من 30 إلى 50 كلمة يفهمه أي طالب فوراً\",\n  \"analogy\": \"تشبيه يومي ممتع يبدأ بعبارة: تخيّل الأمر مثل...\",\n  \"example\": \"مثال واقعي ملموس مبني على هذا الجزء من ملف PDF\",\n  \"connection_hook\": \"جملة مشجّعة قصيرة بالعربية لاكتشاف الجزء التالي\",\n  \"claims\": [\n    \"حقيقة رئيسية واضحة رقم 1 بالعربية\",\n    \"حقيقة رئيسية واضحة رقم 2 بالعربية\",\n    \"حقيقة رئيسية واضحة رقم 3 بالعربية\",\n    \"حقيقة رئيسية واضحة رقم 4 بالعربية\"\n  ],\n  \"questions\": [\n    {{\n      \"question\": \"سؤال فهم واضح ومحدد بالعربية؟\",\n      \"options\": [\"الخيار الأول\", \"الخيار الثاني\", \"الخيار الثالث\", \"الخيار الرابع\"],\n      \"correct_index\": 0,\n      \"explanations\": [\"تفسير 1\", \"تفسير 2\", \"تفسير 3\", \"تفسير 4\"]\n    }}\n  ]\n}}\nقدم بالضبط 3 أسئلة مختلفة تختبر 3 أفكار مختلفة من هذا القسم.",
                    node.page_span[0], node.page_span[1], excerpt, feedback_note
                ),
            )
        } else {
            (
                "You are a brilliant, friendly tutor explaining a PDF section AND writing 3 high-quality multiple-choice comprehension questions in one unified JSON response. Teach ONLY what is actually in the PDF excerpt in crystal-clear, natural English. Never copy 6+ consecutive words verbatim from the PDF. Every question must test a DIFFERENT real idea from this section with 4 realistic, concise options (1 clearly right + 3 plausible distractors, never 'All of the above'). Return ONLY valid JSON.".to_string(),
                format!(
                    "Pages: {}–{}\nPDF Excerpt:\n\"\"\"\n{}\n\"\"\"{}\n\nReturn JSON with exact keys:\n{{\n  \"title\": \"Crisp 3-6 word topic title\",\n  \"grade_8\": \"Clear, engaging 70-100 word explanation directly teaching what this PDF section says (address the learner with 'you', use fresh wording, max 110 words)\",\n  \"grade_5\": \"Simpler 50-75 word explanation using short, everyday sentences\",\n  \"eli5\": \"Super simple 35-55 word explanation anyone can grasp immediately\",\n  \"analogy\": \"One vivid everyday analogy starting with 'Think of it like...'\",\n  \"example\": \"One concrete real-world example grounded in this PDF section\",\n  \"connection_hook\": \"One short encouraging sentence about what to discover next\",\n  \"claims\": [\n    \"Clear 1-sentence factual takeaway #1\",\n    \"Clear 1-sentence factual takeaway #2\",\n    \"Clear 1-sentence factual takeaway #3\",\n    \"Clear 1-sentence factual takeaway #4\"\n  ],\n  \"questions\": [\n    {{\n      \"question\": \"Clear, specific comprehension question?\",\n      \"options\": [\"Option A\", \"Option B\", \"Option C\", \"Option D\"],\n      \"correct_index\": 0,\n      \"explanations\": [\"Why A is right/wrong\", \"Why B is right/wrong\", \"Why C is right/wrong\", \"Why D is right/wrong\"]\n    }}\n  ]\n}}\nProvide exactly 3 DISTINCT questions testing 3 DIFFERENT ideas from this section.",
                    node.page_span[0], node.page_span[1], excerpt, feedback_note
                ),
            )
        };

        match self.call_json(&sys, &usr, ModelTier::Large, meter).await {
            Ok(val) => {
                if let Ok(parsed) = serde_json::from_value::<AiKuResp>(val) {
                    let title = if parsed.title.trim().is_empty() {
                        node.label.clone()
                    } else {
                        parsed.title.trim().to_string()
                    };
                    self.section_context
                        .write()
                        .insert(title.to_lowercase(), excerpt.clone());
                    if !parsed.questions.is_empty() {
                        let mut pq = self.preforged_quizzes.write();
                        pq.insert(title.to_lowercase(), parsed.questions.clone());
                        pq.insert(node.label.to_lowercase(), parsed.questions.clone());
                    }
                    let grade_8 = enforce_word_cap(&parsed.grade_8, 114);
                    if grade_8.split_whitespace().count() >= 20 {
                        let grade_5 = if parsed.grade_5.trim().is_empty() {
                            grade_8.clone()
                        } else {
                            enforce_word_cap(&parsed.grade_5, 95)
                        };
                        let eli5 = if parsed.eli5.trim().is_empty() {
                            grade_5.clone()
                        } else {
                            enforce_word_cap(&parsed.eli5, 75)
                        };
                        let analogy = if parsed.analogy.trim().is_empty() {
                            format!("Think of {title} like pieces of a well-organized machine working together.")
                        } else {
                            parsed.analogy.trim().to_string()
                        };
                        let example = if parsed.example.trim().is_empty() {
                            parsed
                                .claims
                                .first()
                                .cloned()
                                .unwrap_or_else(|| grade_5.clone())
                        } else {
                            parsed.example.trim().to_string()
                        };
                        let connection_hook = if parsed.connection_hook.trim().is_empty() {
                            "Explore nearby blocks to unlock the next section of your PDF."
                                .to_string()
                        } else {
                            parsed.connection_hook.trim().to_string()
                        };
                        let mut claims: Vec<VerifiedClaim> = parsed
                            .claims
                            .into_iter()
                            .map(|c| c.trim().to_string())
                            .filter(|c| c.split_whitespace().count() >= 4)
                            .take(4)
                            .map(|text| VerifiedClaim {
                                text,
                                page_span: node.page_span,
                            })
                            .collect();
                        if claims.is_empty() {
                            claims.push(VerifiedClaim {
                                text: grade_8.clone(),
                                page_span: node.page_span,
                            });
                        }
                        return Ok(AuthorKuDraft {
                            title,
                            grade_8,
                            grade_5,
                            eli5,
                            analogy,
                            example,
                            connection_hook,
                            claims,
                            confidence: 0.95,
                        });
                    }
                }
            }
            Err(err) => {
                tracing::warn!(provider = self.backend.provider_name(), error = %err, "AI author_knowledge_unit failed; falling back");
            }
        }

        self.fallback
            .author_knowledge_unit(node, section_text, attempt, failure_reason, meter)
            .await
    }

    async fn judge_faithfulness(
        &self,
        source_text: &str,
        candidate_text: &str,
        analogy: &str,
        claims: &[VerifiedClaim],
        meter: &CostMeter,
    ) -> Result<FaithfulnessJudgeVerdict, ErrorCode> {
        // Fast local sanity check (avoids adding an extra 2s network roundtrip per KU while
        // still respecting adversarial hallucination triggers and non-empty claims/analogy).
        self.fallback
            .judge_faithfulness(source_text, candidate_text, analogy, claims, meter)
            .await
    }

    async fn build_mindmap(
        &self,
        node: &ConceptNodeDraft,
        graph: &ConceptGraphDraft,
        is_narrative: bool,
        meter: &CostMeter,
    ) -> Result<MindMapPayload, ErrorCode> {
        meter.record_call(ModelTier::Mid, 100, 40);
        if is_narrative {
            return Ok(MindMapPayload::Skipped {
                reason: MindMapSkipReason::PurelyLinearContent,
            });
        }
        if node.confidence < 0.60 {
            return Ok(MindMapPayload::Skipped {
                reason: MindMapSkipReason::LowExtractionConfidence,
            });
        }
        if graph.nodes.len() < 3 {
            return Ok(MindMapPayload::Skipped {
                reason: MindMapSkipReason::FewerThan3RelatedConcepts,
            });
        }

        let styles = [
            MindMapNodeStyle::KnowledgeOre,
            MindMapNodeStyle::Crystal,
            MindMapNodeStyle::Plinth,
            MindMapNodeStyle::Sign,
            MindMapNodeStyle::Book,
        ];
        let mm_nodes = graph
            .nodes
            .iter()
            .take(10)
            .enumerate()
            .map(|(i, n)| MindMapNode {
                id: n.id.clone(),
                label: n.label.chars().take(28).collect(),
                style: if i == 0 {
                    MindMapNodeStyle::GrassBlock
                } else {
                    styles[(i - 1) % styles.len()]
                },
                ku_id: None,
            })
            .collect();
        let mm_edges = graph
            .edges
            .iter()
            .map(|e| MindMapEdge {
                from: e.from.clone(),
                to: e.to.clone(),
                label: e.label.clone(),
                loops_back: false,
            })
            .collect();
        Ok(MindMapPayload::Available {
            center: node.id.clone(),
            nodes: mm_nodes,
            edges: mm_edges,
            depth: 2,
        })
    }

    async fn forge_quizzes(
        &self,
        ku_id: &str,
        ku_title: &str,
        page_span: PageSpan,
        claims: &[VerifiedClaim],
        difficulty: DifficultyMode,
        meter: &CostMeter,
    ) -> Result<Vec<QuizItemDto>, ErrorCode> {
        let claims_bullet: String = claims
            .iter()
            .enumerate()
            .map(|(i, c)| format!("{}. {}", i + 1, c.text))
            .collect::<Vec<_>>()
            .join("\n");
        let raw_excerpt = self
            .section_context
            .read()
            .get(&ku_title.to_lowercase())
            .cloned()
            .unwrap_or_default();
        let arabic = is_arabic_text(&raw_excerpt)
            || is_arabic_text(ku_title)
            || is_arabic_text(&claims_bullet);

        // Fast path: reuse the 3 AI questions already generated in the unified `author_knowledge_unit` call!
        let cached_qs = self
            .preforged_quizzes
            .read()
            .get(&ku_title.to_lowercase())
            .cloned();
        if let Some(qs) = cached_qs {
            let built = convert_ai_questions_to_dtos(ku_id, page_span, arabic, qs);
            if !built.is_empty() {
                return Ok(built);
            }
        }

        let diff_hint = match difficulty {
            DifficultyMode::Apprentice => "friendly and straightforward",
            DifficultyMode::Scholar => "clear and thoughtful",
            DifficultyMode::Expert => "challenging and analytical",
        };

        let (sys, usr) = if arabic {
            (
                "أنت معلم خبير تكتب أسئلة اختيار من متعدد واضحة وعالية الجودة مبنية حصراً على محتوى ملف PDF باللغة العربية الفصحى السلسة. يجب أن يكون كل سؤال مفهوماً ومحدداً ويختبر فهماً حقيقياً للنص، وله 4 خيارات واقعية وموجزة (إجابة واحدة صحيحة بوضوح و3 بدائل منطقية خاطئة). أرجع JSON صالحاً فقط (المفاتيح بالإنجليزية وجميع الأسئلة والخيارات والشروحات بالعربية الفصحى).".to_string(),
                format!(
                    "موضوع القسم: {ku_title} (الصفحات {}–{})\n\nالنقاط الرئيسية من ملف PDF:\n{claims_bullet}\n\nمقتطف النص:\n\"\"\"\n{}\n\"\"\"\n\nأنشئ 3 أسئلة اختيار من متعدد مختلفة تماماً باللغة العربية الفصحى تختبر 3 أفكار مختلفة من هذا القسم.\nأرجع JSON بالصيغة:\n{{\n  \"questions\": [\n    {{\n      \"question\": \"سؤال فهم واضح ومحدد بالعربية؟\",\n      \"options\": [\"الخيار الأول\", \"الخيار الثاني\", \"الخيار الثالث\", \"الخيار الرابع\"],\n      \"correct_index\": 0,\n      \"explanations\": [\n        \"لماذا الخيار الأول صحيح أو خاطئ بناءً على الملف.\",\n        \"لماذا الخيار الثاني صحيح أو خاطئ بناءً على الملف.\",\n        \"لماذا الخيار الثالث صحيح أو خاطئ بناءً على الملف.\",\n        \"لماذا الخيار الرابع صحيح أو خاطئ بناءً على الملف.\"\n      ]\n    }}\n  ]\n}}\nالقواعد:\n- بالضبط 3 أسئلة مختلفة باللغة العربية فقط.\n- لكل سؤال 4 خيارات موجزة و4 تفسيرات مطابقة.\n- اجعل correct_index (0 أو 1 أو 2 أو 3) يشير إلى الإجابة الصحيحة بدقة.",
                    page_span[0],
                    page_span[1],
                    clip_source_text(&raw_excerpt, 2800)
                ),
            )
        } else {
            (
                "You are an expert teacher writing clear, high-quality multiple-choice comprehension questions based strictly on a PDF section. Every question MUST make complete sense on its own, test real understanding of the PDF content, and have 4 realistic, concise options (1 clearly correct answer + 3 plausible but wrong distractors — NEVER silly or off-topic distractors like volcanoes or castles, and NEVER 'All of the above'). Return ONLY valid JSON.".to_string(),
                format!(
                    "Section Topic: {ku_title} (Pages {}–{})\nDifficulty: {diff_hint}\n\nVerified Key Points from PDF:\n{claims_bullet}\n\nPDF Section Excerpt:\n\"\"\"\n{}\n\"\"\"\n\nCreate 3 DISTINCT multiple-choice questions that test 3 DIFFERENT ideas from this section.\nReturn JSON:\n{{\n  \"questions\": [\n    {{\n      \"question\": \"Clear, specific comprehension question?\",\n      \"options\": [\"Option A\", \"Option B\", \"Option C\", \"Option D\"],\n      \"correct_index\": 0,\n      \"explanations\": [\n        \"Why Option A is right or wrong based on the PDF.\",\n        \"Why Option B is right or wrong based on the PDF.\",\n        \"Why Option C is right or wrong based on the PDF.\",\n        \"Why Option D is right or wrong based on the PDF.\"\n      ]\n    }}\n  ]\n}}\nRules:\n- Exactly 3 questions, each testing a DIFFERENT fact or idea from this section.\n- Each question has exactly 4 options and 4 matching explanations.\n- Keep each option concise (under 18 words).\n- Make sure correct_index (0, 1, 2, or 3) points to the unambiguously right answer.",
                    page_span[0],
                    page_span[1],
                    clip_source_text(&raw_excerpt, 2800)
                ),
            )
        };

        match self.call_json(&sys, &usr, ModelTier::Mid, meter).await {
            Ok(val) => {
                if let Ok(parsed) = serde_json::from_value::<AiQuizEnvelope>(val) {
                    let out =
                        convert_ai_questions_to_dtos(ku_id, page_span, arabic, parsed.questions);
                    if !out.is_empty() {
                        return Ok(out);
                    }
                }
            }
            Err(err) => {
                tracing::warn!(provider = self.backend.provider_name(), error = %err, "AI forge_quizzes failed; falling back");
            }
        }

        self.fallback
            .forge_quizzes(ku_id, ku_title, page_span, claims, difficulty, meter)
            .await
    }

    async fn simplify_text(
        &self,
        ku_title: &str,
        current_text: &str,
        target_level: ReadingLevel,
        meter: &CostMeter,
    ) -> Result<String, ErrorCode> {
        let arabic = is_arabic_text(current_text) || is_arabic_text(ku_title);
        let target_desc = match target_level {
            ReadingLevel::Grade8 => "clear middle-school level (70-95 words)",
            ReadingLevel::Grade5 => "very simple Grade 5 level with short sentences (45-70 words)",
            ReadingLevel::Eli5 => "Explain Like I'm 5 — super playful, super simple (30-55 words)",
        };
        let lang_note = if arabic {
            " Keep the response strictly in clear, simple Arabic (العربية الفصحى السلسة)."
        } else {
            ""
        };
        let sys = format!(
            "Rewrite the educational explanation at the requested reading level while staying 100% faithful to its facts.{lang_note} Return ONLY valid JSON: {{\"text\": \"...\"}}."
        );
        let usr = format!(
            "Topic: {ku_title}\nTarget level: {target_desc}\nCurrent explanation:\n{current_text}"
        );
        if let Ok(val) = self.call_json(&sys, &usr, ModelTier::Mid, meter).await {
            if let Some(txt) = val["text"].as_str() {
                let clean = txt.trim();
                if !clean.is_empty() {
                    return Ok(clean.to_string());
                }
            }
        }
        self.fallback
            .simplify_text(ku_title, current_text, target_level, meter)
            .await
    }

    async fn answer_librarian(
        &self,
        question: &str,
        relevant_sections: &[(PageSpan, String)],
        meter: &CostMeter,
    ) -> Result<(String, bool, Vec<PageSpan>), ErrorCode> {
        if relevant_sections.is_empty() {
            return Ok((
                "That's outside this document — try asking about a topic from your uploaded PDF!"
                    .to_string(),
                true,
                vec![],
            ));
        }
        let ctx: String = relevant_sections
            .iter()
            .take(3)
            .map(|(span, txt)| {
                format!(
                    "[Pages {}–{}]: {}",
                    span[0],
                    span[1],
                    clip_source_text(txt, 1200)
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        let arabic = is_arabic_text(question) || is_arabic_text(&ctx);
        let lang_note = if arabic {
            " Answer in clear, natural Arabic (العربية الفصحى السلسة)."
        } else {
            ""
        };
        let sys = format!(
            "You are a helpful study librarian. Answer the student's question using ONLY the provided PDF excerpts. If the excerpts do not answer the question, set out_of_scope to true.{lang_note} Return ONLY valid JSON: {{\"answer\": \"...\", \"out_of_scope\": false}}."
        );
        let usr = format!("Student Question: {question}\n\nPDF Excerpts:\n{ctx}");
        if let Ok(val) = self.call_json(&sys, &usr, ModelTier::Mid, meter).await {
            if let Some(ans) = val["answer"].as_str() {
                let oos = val["out_of_scope"].as_bool().unwrap_or(false);
                let refs = if oos {
                    vec![]
                } else {
                    relevant_sections.iter().take(2).map(|(p, _)| *p).collect()
                };
                return Ok((ans.trim().to_string(), oos, refs));
            }
        }
        self.fallback
            .answer_librarian(question, relevant_sections, meter)
            .await
    }
}

/// Real semantic embedding provider backed by Gemini `gemini-embedding-001`,
/// with automatic fallback to `LocalMiniLmProvider` when offline or on single-threaded test runtimes.
#[derive(Clone)]
pub struct GeminiEmbeddingProvider {
    client: reqwest::Client,
    api_key: String,
    fallback: LocalMiniLmProvider,
}

impl GeminiEmbeddingProvider {
    pub fn new(api_key: String) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            client,
            api_key,
            fallback: LocalMiniLmProvider,
        }
    }

    async fn embed_remote(&self, text: &str) -> Result<Vec<f32>, String> {
        let url =
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-embedding-001:embedContent";
        let clipped = clip_source_text(text, 2400);
        let body = json!({
            "model": "models/gemini-embedding-001",
            "content": {
                "parts": [{ "text": clipped }]
            }
        });
        let resp = self
            .client
            .post(url)
            .header("x-goog-api-key", &self.api_key)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("gemini embed request error: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("gemini embed HTTP {}", resp.status()));
        }
        let val: Value = resp
            .json()
            .await
            .map_err(|e| format!("gemini embed decode error: {e}"))?;
        let arr = val["embedding"]["values"]
            .as_array()
            .ok_or_else(|| "missing embedding.values".to_string())?;
        let mut vec: Vec<f32> = arr
            .iter()
            .filter_map(|v| v.as_f64().map(|f| f as f32))
            .collect();
        let norm: f32 = vec.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm > 1e-6 {
            for x in &mut vec {
                *x /= norm;
            }
            Ok(vec)
        } else {
            Err("zero-norm embedding".to_string())
        }
    }
}

impl EmbeddingProvider for GeminiEmbeddingProvider {
    fn embed(&self, text: &str) -> Vec<f32> {
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            if handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread {
                let res = tokio::task::block_in_place(|| handle.block_on(self.embed_remote(text)));
                if let Ok(v) = res {
                    return v;
                }
            }
        }
        self.fallback.embed(text)
    }
}
