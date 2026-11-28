# E-Minecraft

> **Education, block by block.** Upload any PDF, explore a deterministic 3D voxel world (with full 2D Expedition Map fallback), mine Knowledge Ores, answer grounded quizzes, and master your document.

100% Rust full-stack workspace: **Axum** backend + **Leptos / wgpu** WebAssembly frontend (`crates/client-app`).

---

## Architecture Overview

| Layer | Technology | Hosting Target |
|---|---|---|
| **Static WASM Frontend** | Rust → `wasm32-unknown-unknown` via `trunk` (`crates/client-app/dist/`) | **Vercel** (static CDN + SPA rewrites; built in GitHub Actions) |
| **API & Pipeline Backend** | Axum HTTP + SSE + Tokio workers (`crates/server`, `crates/pipeline`, `crates/pdf`, `crates/worldgen`) | **Container Host** (Fly.io / Render / Railway / Hetzner) — *cannot run on Vercel* due to long-lived SSE & pipeline workers |
| **Data & Blobs (Production)** | Managed Postgres (Neon/Supabase) + Redis (Upstash) + S3/R2 | Configured via host secrets (never committed) |

Runtime API discovery uses `/config.json` (`{"api_base_url": ""}`) loaded at startup so a **single WASM artifact** works identically in local dev, Vercel Preview, and Vercel Production.

---

## Quick Start (Local Development)

### Prerequisites
- Rust stable toolchain (`rustup target add wasm32-unknown-unknown`)
- [`trunk`](https://trunkrs.dev/) for building/serving the WASM frontend
- `poppler-utils` (`pdftotext`) recommended for high-fidelity Arabic / complex Unicode PDF text extraction

### 1. Configure Environment
```bash
cp .env.example .env
# Optional: set GEMINI_API_KEY or OPENAI_API_KEY and EMC_LLM_PROVIDER=auto for live AI summaries & quizzes.
# Leave EMC_LLM_PROVIDER=mock for zero-key deterministic development.
```

### 2. Run Backend & Frontend
```bash
# Terminal 1 — start Axum API server (http://127.0.0.1:8080)
make dev

# Terminal 2 — build & serve WASM frontend with API proxy (http://127.0.0.1:3000)
make client-serve
```

Or build the static bundle once and let `emc-server` serve both the API and `crates/client-app/dist/` on port `8080`:
```bash
make client-build
make dev
```

### 3. Run the End-to-End Deterministic Demo
```bash
make demo
```

---

## Testing & Quality Gates

```bash
# Format + Clippy + full workspace test suite (deterministic, key-free)
make test

# Check WASM compilation + clippy
make clippy

# Build release WASM bundle
make client-build

# Strict release gate suite (all checks + ignored bug tests + demo)
make test-release
```

Install the local pre-commit hook (runs `cargo fmt --check`, `cargo clippy`, and fast unit tests):
```bash
cp scripts/pre-commit .git/hooks/pre-commit && chmod +x .git/hooks/pre-commit
```

---

## Deployment

### Backend (Container Host — Fly.io / Docker)
1. Provision managed Postgres, Redis, and S3/R2 object storage.
2. Build and run the multi-stage container:
   ```bash
   docker build -t emc-server:latest .
   ```
3. Set secrets in your host's secret store (never commit `.env`):
   - `EMC_ENV=production`
   - `EMC_JWT_SECRET` (CSPRNG ≥32 bytes)
   - `EMC_MASTER_KEK_HEX` (64 hex chars / 32 bytes)
   - `EMC_CORS_ORIGINS=https://your-app.vercel.app,https://*.vercel.app`
   - `EMC_PUBLIC_BASE_URL=https://api.your-domain.com`
   - `EMC_LLM_PROVIDER=auto` + `GEMINI_API_KEY` / `OPENAI_API_KEY`
4. Deploy using `fly.toml` (`fly deploy`) or your container platform. Verify `GET /healthz` returns `200 OK` and `GET /readyz` returns `200 OK`.

### Frontend (Vercel via GitHub Actions)
- **Do not compile Rust/WASM on Vercel.** GitHub Actions builds `crates/client-app/dist/` via `.github/workflows/deploy-frontend.yml`, injects `dist/config.json` with `PUBLIC_API_BASE_URL`, and deploys via `vercel deploy --prebuilt`.
- Required GitHub Actions secrets: `VERCEL_TOKEN`, `VERCEL_ORG_ID`, `VERCEL_PROJECT_ID`, and repository variable `PUBLIC_API_BASE_URL` (pointing directly to your backend URL so SSE streams never buffer through a proxy).
- See [docs/ROLLBACK.md](docs/ROLLBACK.md) for rollback procedures and [ASSETS-LICENSES.md](ASSETS-LICENSES.md) for asset/font licenses.

---

## Key Docs
- [PRD.md](PRD.md) — Product requirements, NFRs (§12), legal (§14), Definition of Done (§17)
- [DESIGN.md](DESIGN.md) — Visual design system, tokens, accessibility, and release checklist (§16)
- [docs/TEST-PLAN.md](docs/TEST-PLAN.md) · [docs/REVIEW.md](docs/REVIEW.md) · [docs/RELEASE-GATE.md](docs/RELEASE-GATE.md) · [docs/ROLLBACK.md](docs/ROLLBACK.md)
