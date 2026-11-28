# ADR-001: 100% Rust Backend Stack

- **Status:** Accepted
- **Date:** 2026-11-17
- **Related:** PRD §11.1, §11.3, §11.5, §13; ADR-002..006; `docs/BACKEND-PLAN.md` Step 1

## Context

PRD §11.1 gives a FastAPI + Celery + PyMuPDF stack as an example. Our constraint is stricter: the backend must be all first-party Rust, and `crates/core` must compile for both native and `wasm32-unknown-unknown`, so the Leptos/wgpu client shares the same §20 types, XP math, tier thresholds, and lexical/style gates.

## Decision

| Concern | Choice |
|---|---|
| HTTP + SSE | `axum 0.7`, `tokio 1`, `tower`, `tower-http` (compression, CORS, trace, timeout, 52 MiB body limit) |
| Database | `sqlx 0.8`, PostgreSQL 16, `pgvector 0.7`, embedded migrations |
| Object storage | `object_store 0.11` (S3/R2/MinIO/local/memory) + `aws-sdk-s3` presigner (300 s URLs) |
| Auth | `jsonwebtoken 9` + `argon2 0.5` (Argon2id m=19456 t=2 p=1) |
| Outbound HTTP | `reqwest 0.12` with `rustls-tls` |
| Job queue | `apalis 0.6` + `apalis-redis` (ADR-004) |
| Observability | `tracing`, `opentelemetry-otlp`, with a redaction layer: document text, prompts, and passwords are never logged |
| Errors | `thiserror` in libraries, mapped to the sign-styled envelope in `emc-server` (CONTRACTS §4) |
| Encryption at rest | `aes-gcm` (AES-256-GCM, random 96-bit nonce) |
| Secrets | `secrecy` + `zeroize` |

Dependency direction: `emc-server → emc-pipeline → {emc-worldgen, emc-pdf} → emc-core`.

`emc-core` may only depend on: `serde`, `serde_json`, `uuid`, `chrono`, `blake3`, `rand_core`, `rand_chacha`, `thiserror`, `strum`. CI runs `cargo check --target wasm32-unknown-unknown -p emc-core` plus `cargo deny` bans on `tokio`, `sqlx`, and `reqwest`.

## Consequences

- One language and one type system for client and server, so the contracts can't drift.
- The PDF ecosystem is less mature than PyMuPDF (covered by ADR-002). LLM clients are written in-house over `reqwest` behind the `LlmGateway` trait.
