# ADR-003: Meaning-Gate Embeddings and Gate Execution Order

- **Status:** Accepted
- **Date:** 2026-11-17
- **Related:** PRD §7.4, FR-202..205, NFR-05, NFR-11

## Context

Every KU level and Simpler variant must pass four gates: Lexical (≤6-word common run, 0 shared 8-grams), Meaning (cosine ≥0.72), Faithfulness (LLM entailment judge + labeled analogy), and Style (FK grade ≤8 or ≤5, ≤120 words, second person). A 50-page build means about 180 teaching texts plus regenerations, and remote embedding calls would add tail latency and new ways to fail.

## Decision

1. **Local embeddings by default:** `candle-core/nn/transformers` + `tokenizers` running `all-MiniLM-L6-v2` (384-d, L2-normalized, ~22 MB weights cached at worker start). Estimated ~1.5 ms/text on 4 vCPU, $0 cost.
2. **Trait + remote fallback:** `EmbeddingProvider` with `CandleMiniLmProvider` and `RemoteEmbeddingProvider` (`text-embedding-3-small` truncated to 384 dims), selected via `EMC_EMBEDDING_PROVIDER=candle|remote`. The `vector(384)` schema doesn't change.
3. **Fail-fast order:** Lexical → Style → Meaning (all CPU, <5 ms total) → Faithfulness (network judge, about 0.4–0.8 s). The judge runs only on drafts that already passed the cheap gates.
4. **Whitelist (INC-17):** Before the run and 8-gram checks, Concept Graph labels, proper nouns, and formula spans are collapsed to atomic `__WL_k__` tokens.
5. **Thresholds:** The Style gate stores the exact FK grade. Grade-8 accepts `fk <= 8.4` and Grade-5/eli5 accepts `fk <= 5.4`, so values that round to the target pass (matching the §20.2 value 7.6 reported as Grade 8). These tolerances are configurable (`EMC_STYLE_GRADE_TOLERANCE=0.4`).
6. **Fallback:** On failure, regenerate twice with the failure reason injected. If that still fails, use the deterministic verified-claims template, then set `used_template_fallback=true` and `qa_flagged=true`. Unverified LLM text is never published.

## Consequences

Meaning checks are free and deterministic, which keeps NFR-05 (<4 s Simpler) achievable. The trade-off is that worker images carry the model weights.
