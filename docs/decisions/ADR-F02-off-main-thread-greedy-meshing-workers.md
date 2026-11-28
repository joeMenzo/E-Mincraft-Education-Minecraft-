# ADR-F02: Off-Main-Thread Greedy Meshing — Dedicated WASM Web Workers (`gloo-worker`) vs `wasm-bindgen-rayon`

- **Status:** Accepted
- **Date:** 2026-11-23
- **Related:** PRD §11.2, §12 (NFR-03, NFR-06, NFR-08); `crates/worldgen/src/chunks.rs`; `docs/FRONTEND-PLAN.md` §2

## Context

PRD §11.2 mandates: *"Chunked voxels (16×16×64), greedy meshing in Web Workers... Target 60 fps on integrated GPU at 1080p; ≥30 fps floor on Lite; no quality drop while dragging/looking."*

A 128×128×64 world has 64 chunks (up to 256 chunks for 256×256×64), each containing `16 × 16 × 64 = 16,384` voxels. At view distance 6 chunks (~113 visible chunks in circular radius), streaming in a region or breaking/placing a block must decode RLE (`[palette_idx: u8, run_len: u16 LE]`), resolve cross-chunk neighbor border slices for face culling & baked vertex AO, run greedy face merging, and emit packed vertex/index buffers **without stalling the main-thread `requestAnimationFrame` loop** (budget: `<4 ms` main-thread work per frame).

Two Rust/WASM threading models exist:
1. **`wasm-bindgen-rayon` (SharedArrayBuffer + Atomics):** True shared-memory thread pool across Web Workers.
2. **Dedicated WASM Web Workers (`gloo-worker` / `web_sys::Worker` pool + Transferable `ArrayBuffer`s):** Isolated worker instances communicating via structured clone / zero-copy `ArrayBuffer` transfers.

## Decision

Choose **Dedicated WASM Web Workers (`gloo-worker` reactor pool of `clamp(hardwareConcurrency - 1, 1, 4)` workers, transferring raw `Uint8Array` vertex/index `ArrayBuffer`s)** as the P0/M1 production architecture.

### Trade-off Comparison

| Criterion | Dedicated WASM Workers (`gloo-worker` + Transferables) — **CHOSEN** | `wasm-bindgen-rayon` (`SharedArrayBuffer`) — **REJECTED FOR P0** |
|---|---|---|
| **Toolchain** | **Stable Rust** (`rust-toolchain.toml` stays `channel = "stable"`). | Requires **nightly Rust** (`-Z build-std=panic_abort,std`, `+atomics,+bulk-memory,+mutable-globals`). Violates workspace stable-toolchain guarantee. |
| **HTTP Hosting Headers** | **No COOP/COEP required.** Works cleanly with OAuth login popups (`FR-1001`), S3 presigned export URLs, third-party embeds, and standard CDNs. | **Requires strict `Cross-Origin-Opener-Policy: same-origin` AND `Cross-Origin-Embedder-Policy: require-corp` (or `credentialless`)** on every document and cross-origin asset. Breaks OAuth `window.opener` flows and Safari COEP edge cases unless every origin adds `Cross-Origin-Resource-Policy: cross-origin`. |
| **Browser Support (NFR-08)** | Universal across Chrome, Edge, Firefox, Safari (desktop + iPadOS). | Safari `COEP: credentialless` support and SharedArrayBuffer memory caps remain fragile on mobile/tablet WebKit. |
| **Transfer Overhead** | Zero-copy ownership transfer of `ArrayBuffer` (`postMessage(msg, [buf])`) takes `<0.15 ms` per chunk (~20–60 KB packed vertices/indices). | Zero-copy shared memory, ~0 ms. |
| **Chunk Border Neighbor Access** | Main thread sends an `18 × 18 × 64` padded voxel slab (chunk + 1-block neighbor halo, 20,736 bytes) per mesh job so AO and cross-chunk face culling are exact without shared memory. | Direct read into shared world array. |
| **Failure Isolation** | Worker crash can be restarted cleanly without tearing down Leptos UI or `wgpu` context. | Shared-memory panic poisons the entire WASM linear memory. |

### Worker Protocol & Memory Discipline

- **Job Input (`MeshJob`):** `{ chunk_key: (i32, i32), generation: u32, padded_voxels: Vec<u8> (18×18×64), block_meta_lut_ver: u16, cb_pattern_enabled: bool }` — transferred as a single `ArrayBuffer`.
- **Job Output (`MeshResult`):** `{ chunk_key: (i32, i32), generation: u32, opaque_vertices: Uint8Array, opaque_indices: Uint32Array, cutout_vertices: Uint8Array, cutout_indices: Uint32Array, emissive_vertices: Uint8Array, emissive_indices: Uint32Array, aabb_min: [f32; 3], aabb_max: [f32; 3] }` — all typed arrays transferred back zero-copy and uploaded directly via `queue.write_buffer()` into pooled GPU arena buffers.
- **Stale Job Cancellation:** Monotonic `generation` counter per `(cx, cz)` drops outdated mesh results if the player breaks two blocks rapidly.
- **Priority Queue:** Block-edit remeshes (adjacent to crosshair) preempt streaming terrain chunks; streaming chunks are prioritized by distance to camera + view frustum cone.

### Backend Hosting Requirement (Recorded)

- **P0/M1 (Dedicated Workers):** Backend/CDN does **NOT** need COOP/COEP headers. Static host MUST serve `.wasm` with `Content-Type: application/wasm`, Brotli/Zstd compression, and immutable cache headers (`Cache-Control: public, max-age=31536000, immutable`) on content-hashed Trunk assets.
- **Optional Future P2 Upgrade Path:** If post-launch `>256×256` Expedition worlds ever require `wasm-bindgen-rayon`, the host will need `Cross-Origin-Opener-Policy: same-origin` + `Cross-Origin-Embedder-Policy: credentialless` plus `Cross-Origin-Resource-Policy: cross-origin` on S3/CDN assets.

## Consequences

- Keeps the entire repo on **stable Rust**, avoids OAuth/S3 COOP/COEP regressions, guarantees NFR-08 cross-browser support, and achieves `<3 ms` off-thread greedy mesh times per chunk with `<0.2 ms` main-thread GPU upload.
- Slight memory duplication of 1-block halo slabs during meshing (~20 KB transient per in-flight job, bounded to max 8 in-flight jobs = ~160 KB total).
