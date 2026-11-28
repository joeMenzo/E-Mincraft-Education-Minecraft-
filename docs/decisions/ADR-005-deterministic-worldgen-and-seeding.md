# ADR-005: Deterministic World Seed, 8-Hex Format, and Decoration Re-Roll

- **Status:** Accepted
- **Date:** 2026-11-17
- **Related:** FR-303, PRD §20.3, ERP.html seed chip, Design.md §1

## Context

FR-303 defines the seed as a hash of the PDF bytes plus the pipeline version. The same PDF gives an identical layout, and "Regenerate layout" changes decoration only. The UI shows `9F27C0DE`; the manifest uses `9f27c0de`.

## Decision

1. `full = blake3(pdf_bytes || "::emc-pipeline::" || pipeline_version)`.
2. `seed_u32 = u32::from_be_bytes(full[0..4])`.
   - Manifest `seed`: lowercase `{:08x}`.
   - Manifest `seed_display` and UI: uppercase `{:08X}`. Both forms are the same value.
3. ChaCha20Rng streams (portable across x86_64, aarch64, and wasm32):
   - Curriculum/terrain key: `derive_key("emc-curriculum-v1", seed)`. Drives polygons, heightmap, landmarks, ores, crystals, chests, beacons, doors, and the Guardian. Never re-rolled.
   - Decoration key: `derive_key("emc-decoration-v1", seed || decoration_nonce)`. Drives trees, flowers, and lanterns outside curriculum footprints. `PATCH /api/worlds/{id}` with `reroll_decoration: true` increments the nonce.
4. Placement uses integer/fixed-point noise only, so the result is the same on every platform.

## Note on the example seed

`9f27c0de` is illustrative. Tests assert the format, that both casings agree, and byte-identical manifests across runs. The real seed of each fixture is recorded in `fixtures/pdfs/SEEDS.txt`.

## Consequences

Worlds are reproducible and shareable by seed. Re-rolls never move curriculum blocks, so player progress coordinates stay valid.
