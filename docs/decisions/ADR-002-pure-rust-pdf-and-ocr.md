# ADR-002: Pure-Rust PDF Extraction, Decryption, and OCR

- **Status:** Accepted
- **Date:** 2026-11-17
- **Related:** FR-101..107, §13 rows 1–9; `docs/BACKEND-PLAN.md` Step 2

## Context

We must extract every page of PDFs up to 50 MiB / 300 pages, handle password-protected files without storing the password, detect image-only or non-text documents honestly, and add OCR in P1. No Python or C/C++ subprocesses.

## Decision

1. **Extractor (P0):** `lopdf 0.34` handles the object tree, page count, encryption detection, in-memory decryption, and image XObject counts. `pdf-extract 0.7` handles CMap-resolved, positioned text. Two-column pages are re-ordered by bounding-box clustering.
2. **Passwords (FR-104):** The multipart `password` field goes straight into `secrecy::SecretString`, is used only by `lopdf::Document::decrypt`, and is zeroized on drop. It is never persisted in Postgres, Redis, logs, or traces. If `keep_source=true`, the stored blob is encrypted with the server AES-256-GCM key.
3. **Text-yield classifier (before any LLM call):**

| Rule (in order) | Outcome | Contract |
|---|---|---|
| >70% of pages have <15 words AND image XObjects ≥ 0.5 × pages | Image-only: OCR if feature `ocr`, else stop | 422 `SCANNED_PDF_OCR_UNAVAILABLE` |
| <30 printable words AND image XObjects < 0.5 × pages | Non-text (sheet music, blueprints) | 422 `NON_TEXT_DOCUMENT` |
| replacement-char ratio >0.15 on a page | Rasterize (`hayro`) + OCR (P1), else fail | 422 `ENCODING_CORRUPT` |
| 30 ≤ words < 200 | Mini World | `mini_world=true` |
| otherwise | Normal | — |

4. **OCR (P1):** `ocrs` + `rten` on 150 DPI rasters, run in `spawn_blocking` under `cpu_heavy_semaphore`. Enabled by Cargo feature `ocr` + `EMC_ENABLE_OCR=true`.
5. **Language (FR-106):** `whatlang`. A non-English result (Arabic is accepted in P1) with confidence ≥0.75 pauses the build at `awaiting_lang_confirm` unless `force_english_teach=true`.

## Stage-0 spike acceptance

| Corpus item | Pass criterion |
|---|---|
| 50p multi-column paper | ≥98% body words in reading order, replacement ratio <0.005, <2.5 s on 1 vCPU |
| 96p textbook, 42 headings | all 42 headings found; coverage 42/42 |
| Encrypted PDF | correct password decrypts; wrong or missing password errors in <50 ms |
| Image-only + blueprint | classified correctly |
| 150-word PDF | Mini World, never rejected |

## Consequences

Fully native, no runtime binaries to manage. Exotic Type3/CID fonts are the main risk (Risk #1); the per-page OCR fallback limits the impact.
