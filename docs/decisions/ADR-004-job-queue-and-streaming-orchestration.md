# ADR-004: Job Queue and Spawn-First Streaming Orchestration

- **Status:** Accepted
- **Date:** 2026-11-17
- **Related:** FR-305, NFR-01, NFR-02, NFR-13, §7.1, §7.7, INC-01, INC-02

## Context

NFR-13 requires 100 concurrent builds with no p95 breach of NFR-01 (spawn ≤60 s p50 / ≤150 s p95) or NFR-02 (full build ≤5 min p95). The §7.1 stage budgets add up to 190 s if run serially (INC-01), and streaming spawn conflicts with "publish only on full PASS" (INC-02).

## Decision

1. **Queue:** `apalis 0.6` + `apalis-redis` for durable jobs, heartbeats, retries, and dead-lettering. Each worker pod has:
   - `cpu_heavy_semaphore` (permits = `num_cpus`) for PDF extraction, OCR, embeddings, and A*, run via `spawn_blocking`;
   - `llm_io_semaphore` (250 permits) for async LLM I/O.
   - Sizing: about 8–15 MB of state per build; 4 pods × 4 vCPU / 4 GB at 25 builds per pod.
2. **Two-phase spawn-first streaming:**
   - Stages 1→6 run chapter-parallel. Stage 10a (deterministic geometry) depends only on the Concept Graph and KU counts, so it runs right after Stage 6.
   - **Wave 1:** r1 KUs (4–8) go through Stages 7–9 + 10b. Only when every r1 KU passes all four gates does SSE emit `spawn_ready`. This resolves INC-02: no unverified text is ever served.
   - **Wave 2:** r2..rN run in parallel (`buffer_unordered(8)`), and each emits `region_ready` once fully verified. Until then, locked Rune Doors / scaffolds stand in for those regions.
   - **Stage 11** validates the full world and emits `build_complete`.
3. **Cache/resume:** Every artifact is keyed by `(pdf_sha256, pipeline_version, stage_name, partition_key)` in Redis (24 h) and Postgres `pipeline_stage_cache`. Retry resumes from the uncached remainder.

## Consequences

Target spawn is ≤45 s p50 and a 50-page build finishes in ~95–140 s. Orchestration is more complex (per-region state), but it is fully covered by `test_sse_spawn_ready_before_full_build` and the 100-build load test.
