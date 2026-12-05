<div align="center">

<img src="docs/assets/hero-banner.png" alt="E-Minecraft — Education, block by block." width="100%" />

<br />

<img src="docs/assets/logo.png" alt="E-Minecraft Logo" width="104" height="104" />

# E-Minecraft

**Education, block by block.** Upload any English or Arabic PDF, explore a deterministic 3D voxel study world (with full 2D Expedition Map fallback), mine Knowledge Ores, answer grounded quizzes, and master every page of your document.

[![Live App](https://img.shields.io/badge/Live%20Demo-e--minecraft.vercel.app-6FCF4A?style=for-the-badge&logo=vercel&logoColor=white)](https://e-minecraft.vercel.app)
[![CI](https://img.shields.io/github/actions/workflow/status/joeMenzo/E-Mincraft-Education-Minecraft-/ci.yml?branch=main&label=CI&style=for-the-badge&logo=githubactions&logoColor=white)](https://github.com/joeMenzo/E-Mincraft-Education-Minecraft-/actions/workflows/ci.yml)
[![Deploy Frontend](https://img.shields.io/github/actions/workflow/status/joeMenzo/E-Mincraft-Education-Minecraft-/deploy-frontend.yml?branch=main&label=Deploy&style=for-the-badge&logo=vercel&logoColor=white)](https://github.com/joeMenzo/E-Mincraft-Education-Minecraft-/actions/workflows/deploy-frontend.yml)
[![Rust](https://img.shields.io/badge/100%25%20Rust-Axum%20%2B%20Leptos%20%2B%20wgpu-E07A3C?style=for-the-badge&logo=rust&logoColor=white)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/License-MIT-4AEDD9?style=for-the-badge)](LICENSE)

</div>

---

## Highlights

- **100% Full-Document Coverage:** Every substantive section of your PDF (up to 50 MB / 300 pages) is mapped into deterministic regions and Knowledge Units—nothing is silently skipped.
- **Playable 3D Voxel World + 2D Fallback:** Built in pure Rust with `wgpu` / WebGL2 in WebAssembly (`crates/client-engine` & `crates/client-app`), complete with PC & Mobile touch controls, 5 biome themes, XP progression, tool tiers, advancements, and a full 2D Expedition Map fallback.
- **Grounded AI Explanations, Flash Cards & Smart Quizzes:** Powered by **Gemini 4 Hydrogen (`MEDIUM` thinking)** (or OpenAI / deterministic `mock` mode), generating fresh explanations at multiple reading levels (`Grade 8`, `Grade 5`, `ELI5`), interactive **Flash Cards**, analogies, page citations, and 4-option comprehension quizzes in **English and Arabic** (with full RTL cursive letter shaping).
- **User Accounts & Stripe Subscriptions:** Email/password Sign-Up, Sign-In, Sign-Out, and Password Reset (`/account`), paired with **Stripe Hosted Checkout** and HMAC-SHA256 verified webhooks so paid plans activate only after server-verified payment.
- **Two Flexible Runtime Modes:** Runs either as a full-stack Axum server (`emc-server`) or as a zero-server in-browser WASM standalone experience with Vercel Serverless AI (`api/ai/summarize.js`).

---

## Product Screenshots

> Real desktop captures from the live E-Minecraft application (`https://e-minecraft.vercel.app`) running on a 50-page biology PDF.

| Upload & World Forge | Playable 3D Voxel World & HUD |
| :---: | :---: |
| ![E-Minecraft Landing and PDF Upload](docs/assets/screenshot-landing.png) | ![E-Minecraft 3D Voxel World Viewport](docs/assets/screenshot-world.png) |
| **Knowledge Unit Popup (Learn, Flash Cards & Quiz)** | **Monthly Plans & PDF Limits (`/pricing`)** |
| ![E-Minecraft Knowledge Popup](docs/assets/screenshot-popup.png) | ![E-Minecraft Monthly Plans Page](docs/assets/screenshot-pricing.png) |
| **World Library Shelf** | |
| ![E-Minecraft World Library Shelf](docs/assets/screenshot-library.png) | |

---

## Monthly Plans & PDF Upload Limits

All subscription prices are billed **monthly**, and displayed plan limits match the limits enforced by both the backend (`emc-server`) and standalone WASM mode (`emc-core::plans` single source of truth). Manage or switch plans in-app at `/pricing`.

| Plan | Monthly Price | Monthly PDF Limit | Notes |
|---|---:|---:|---|
| **Free** | **$0/month** | Up to **5 PDF uploads** | Starter tier for trying E-Minecraft immediately |
| **Plus** | **$3/month** | Up to **20 PDF uploads** | Best value for students (replaces legacy $5 / 15-upload tier) |
| **Pro** | **$10/month** | Up to **50 PDF files** | Eligible for explicit **admin-managed custom exceptions** |
| **Ultra** | **$20/month** | Up to **100 PDF files** | Highest published monthly PDF upload capacity |

### Stripe Hosted Checkout & Webhook Verification

Paid plans (**Plus**, **Pro**, **Ultra**) **never activate on button click or return-URL redirects alone**. Users must complete **Stripe Hosted Checkout** (`POST /api/billing/checkout-session` or `/api/billing/checkout`), and subscriptions activate strictly on server-verified Stripe webhooks (`POST /api/billing/webhooks/stripe` with HMAC-SHA256 `Stripe-Signature` verification + 5-minute replay protection + idempotency).

Required Stripe environment variables (use Stripe **Test Mode** `sk_test_...` / `whsec_...` for development; never commit secrets):

- `STRIPE_SECRET_KEY` — Stripe secret key (`sk_test_...` or `sk_live_...`)
- `STRIPE_WEBHOOK_SECRET` — Stripe webhook signing secret (`whsec_...`)
- `EMC_PUBLIC_APP_URL` — Public frontend origin (e.g. `https://e-minecraft.vercel.app`)
- Optional pre-created recurring monthly Price IDs: `STRIPE_PRICE_PLUS`, `STRIPE_PRICE_PRO`, `STRIPE_PRICE_ULTRA` (if omitted in test mode, checkout uses inline monthly `price_data` for \$3/\$10/\$20 USD)

### Controlled Custom Exceptions for Selected Pro Customers

Published **Pro** limits stay at **50 PDF files/month** for all standard Pro subscribers. For selected Pro accounts (such as educators, research labs, or pilot teams), administrators can grant an explicit, audited override without altering the published Pro limit for anyone else:

- **Security:** Admin endpoints fail closed (`403 Forbidden`) unless `EMC_ADMIN_API_KEY` is configured on the server and sent via the `X-Admin-Key` header.
- **Scope:** Overrides only apply while the target customer is on the **Pro** plan and before any optional `expires_at` timestamp. Switching off Pro or revoking the exception immediately restores published plan limits.
- **Endpoints:**
  - `GET /api/plans` — Public monthly plan catalog
  - `GET /api/billing/me` — Current user's plan, subscription status, monthly usage, and any active custom exception
  - `POST /api/billing/checkout-session` — Create Stripe Hosted Checkout session for Plus/Pro/Ultra
  - `POST /api/billing/portal-session` — Open Stripe Customer Billing Portal for renewals/cancellations
  - `POST /api/billing/webhooks/stripe` — Verified Stripe webhook receiver (`checkout.session.completed`, `invoice.paid`, `invoice.payment_failed`, `customer.subscription.updated`, `customer.subscription.deleted`)
  - `GET /api/admin/pro-exceptions` — Admin list of active Pro custom exceptions (`X-Admin-Key`)
  - `PUT /api/admin/users/:id/pro-exception` — Grant/update an audited custom limit (`custom_monthly_pdf_limit > 50`, required `reason`, optional `expires_at`)
  - `DELETE /api/admin/users/:id/pro-exception` — Revoke an override and restore the 50-PDF Pro limit

---

## Architecture Overview

| Layer | Technology | Hosting Target |
|---|---|---|
| **Static WASM Frontend** | Rust → `wasm32-unknown-unknown` via `trunk` (`crates/client-app/dist/`) | **Vercel** (static CDN + SPA rewrites; built in GitHub Actions) |
| **Serverless AI Bridge** | Node 20 zero-dependency function (`api/ai/summarize.js`) | **Vercel Functions** (Gemini 4 Hydrogen Medium / OpenAI) |
| **API & Pipeline Backend** | Axum HTTP + SSE + Tokio workers (`crates/server`, `crates/pipeline`, `crates/pdf`, `crates/worldgen`) | **Container Host** (Fly.io / Render / Railway / Hetzner) |
| **Data & Blobs (Production)** | Managed Postgres (Neon/Supabase) + Redis (Upstash) + S3/R2 | Configured via host secrets (never committed) |

Runtime API discovery uses `/config.json` (`{"api_base_url": ""}`) loaded at startup so a **single WASM artifact** works identically in local dev, Vercel Preview, and Vercel Production.

---

## AI Provider Setup (Gemini 4 Hydrogen Medium)

E-Minecraft defaults to **Gemini 4 Hydrogen** (`gemini-4-hydrogen`) with **`MEDIUM` thinking** (`thinkingConfig.thinkingLevel = "MEDIUM"`), authenticating via the `x-goog-api-key` header (never placed in URLs or logs).

Configure secrets only through environment variables or your host's secret store (never commit `.env`):

```bash
# .env (local development — gitignored)
EMC_LLM_PROVIDER=gemini
EMC_LLM_LARGE_MODEL=gemini-4-hydrogen
EMC_GEMINI_MODEL=gemini-4-hydrogen
EMC_GEMINI_THINKING_LEVEL=MEDIUM
GEMINI_API_KEY=<your-google-ai-studio-key>
```

Leave `EMC_LLM_PROVIDER=mock` for zero-key deterministic local development and tests.

---

## Quick Start (Local Development)

### Prerequisites
- Rust stable toolchain (`rustup target add wasm32-unknown-unknown`)
- [`trunk`](https://trunkrs.dev/) for building/serving the WASM frontend
- `poppler-utils` (`pdftotext`) recommended for high-fidelity Arabic / complex Unicode PDF text extraction

### 1. Configure Environment
```bash
cp .env.example .env
# Set GEMINI_API_KEY (and EMC_LLM_PROVIDER=gemini) for live Gemini 4 Hydrogen Medium AI,
# or leave EMC_LLM_PROVIDER=mock for zero-key deterministic development.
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
1. Provision managed Postgres (apply `migrations/`), Redis, and S3/R2 object storage.
2. Build and run the multi-stage container:
   ```bash
   docker build -t emc-server:latest .
   ```
3. Set secrets in your host's secret store (never commit `.env`):
   - `EMC_ENV=production`
   - `EMC_JWT_SECRET` (CSPRNG ≥32 bytes)
   - `EMC_MASTER_KEK_HEX` (64 hex chars / 32 bytes)
   - `EMC_ADMIN_API_KEY` (CSPRNG secret to enable Pro custom exception admin endpoints)
   - `EMC_CORS_ORIGINS=https://e-minecraft.vercel.app,https://*.vercel.app`
   - `EMC_PUBLIC_BASE_URL=https://api.your-domain.com`
   - `EMC_LLM_PROVIDER=gemini` + `EMC_LLM_LARGE_MODEL=gemini-4-hydrogen` + `EMC_GEMINI_THINKING_LEVEL=MEDIUM` + `GEMINI_API_KEY`
4. Deploy using `fly.toml` (`fly deploy`) or your container platform. Verify `GET /healthz` and `GET /readyz` return `200 OK`.

### Frontend (Vercel via GitHub Actions)
- **Do not compile Rust/WASM on Vercel.** GitHub Actions builds `crates/client-app/dist/` via `.github/workflows/deploy-frontend.yml`, injects `dist/config.json` with `PUBLIC_API_BASE_URL`, and deploys via `vercel deploy --prebuilt`.
- Required GitHub Actions secrets: `VERCEL_TOKEN`, `VERCEL_ORG_ID`, `VERCEL_PROJECT_ID`, and repository variable `PUBLIC_API_BASE_URL`.
- Required Vercel Environment Variables for `/api/ai/summarize`: `GEMINI_API_KEY`, `EMC_GEMINI_MODEL=gemini-4-hydrogen`, `EMC_GEMINI_THINKING_LEVEL=MEDIUM`.
- See [docs/ROLLBACK.md](docs/ROLLBACK.md) for rollback procedures and [ASSETS-LICENSES.md](ASSETS-LICENSES.md) for asset/font licenses.

---

## Project Branding & Visual Assets

All repository visuals and app screenshots are organized under [`docs/assets/`](docs/assets/):
- `docs/assets/logo.png` & `docs/assets/logo.svg` — Official E-Minecraft isometric voxel emblem
- `docs/assets/hero-banner.png` — README hero banner
- `docs/assets/social-preview.png` — 1280×640 GitHub Social Preview graphic (upload under **Repository Settings → General → Social preview**)
- `docs/assets/screenshot-landing.png`, `screenshot-world.png`, `screenshot-popup.png`, `screenshot-pricing.png`, `screenshot-library.png` — Real app captures
- `crates/client-app/public/logo.svg` & `crates/client-app/public/favicon.svg` — Pixel grass-block `E` app logo and browser favicon

---

## Key Docs
- [PRD.md](PRD.md) — Product requirements, monthly plans, NFRs (§12), legal (§14), Definition of Done (§17)
- [Design.md](Design.md) — Visual design system, tokens, accessibility, and release checklist (§16)
- [docs/openapi.yaml](docs/openapi.yaml) — OpenAPI 3.1 contract (including `/api/plans`, `/api/billing/*`, and `/api/admin/pro-exceptions`)
- [docs/TEST-PLAN.md](docs/TEST-PLAN.md) · [docs/REVIEW.md](docs/REVIEW.md) · [docs/RELEASE-GATE.md](docs/RELEASE-GATE.md) · [docs/ROLLBACK.md](docs/ROLLBACK.md)
