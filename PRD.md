# E-Minecraft — Product Requirements Document (PRD)

> **E-Minecraft** — *"E" stands for Education.*
> **Tagline:** *Mine knowledge. Craft understanding.*
> **One-liner:** Upload any PDF → an AI reads all of it → it builds a playable Minecraft-style voxel world (100×100 or bigger) → every new block you break and every advancement you earn teaches you the PDF in a friendly, original way — with interactive mind maps, quizzes, and Minecraft-style popups.

---

## Document Control

| Field | Value |
|---|---|
| Document version | 1.0.0 |
| Status | Complete — ready for engineering & design kickoff |
| Date | 2026-11-15 |
| Product name | **E-Minecraft** (E = Education) |
| Owners | Product Lead, Game Design Lead, AI Lead, Frontend Lead |
| Intended readers | Engineering, Design, AI/ML, QA, Legal, Marketing |
| Related docs (to be created) | `ARCHITECTURE.md`, `AI-PIPELINE.md`, `ART-BIBLE.md`, `TEST-PLAN.md` |

**Changelog**

| Version | Date | Notes |
|---|---|---|
| 1.0.0 | 2026-11-15 | First complete PRD: full pipeline, world spec, popup spec, mind-map rules, advancements, architecture, release plan |

**Table of Contents**

1. Executive Summary
2. Problem, Opportunity & Requirement Traceability
3. Vision, Goals & Non-Goals
4. Personas & User Stories
5. Core Concept & Gameplay Loop
6. Functional Requirements (FR)
7. AI Pipeline Specification
8. World Design Specification
9. Progression, Rewards & Advancements
10. UX / UI Specification (Minecraft-authentic)
11. Technical Architecture
12. Non-Functional Requirements (NFR)
13. Edge Cases & Error Handling
14. Content Safety, Legal & IP
15. Analytics & Success Metrics
16. Release Plan & Milestones
17. Acceptance Criteria / Definition of Done
18. Risks & Mitigations
19. Open Questions
20. Appendices (schemas, prompts, examples, glossary)

---

## 1. Executive Summary

Students are handed PDFs — textbooks, lecture slides, research summaries, manuals — and expected to absorb them by scrolling. Reading is passive, feedback is zero, and motivation collapses. Meanwhile, Minecraft proved that exploration, collecting, and building are among the most compelling learning-shaped loops ever designed.

**E-Minecraft merges the two.** A learner uploads a PDF. Our AI pipeline reads **100% of the document**, extracts a concept graph, rewrites every concept into friendly, original teaching text (never copy-pasted), and generates a **voxel world of at least 100×100 blocks** where chapters become biomes, key concepts become mineable Knowledge Ores, and mastery unlocks new regions. Breaking a new block or earning an advancement opens a **Minecraft-styled knowledge popup** containing a plain-language explanation, an analogy, an optional **interactive mind map**, and a quick quiz. The world *is* the syllabus; mining *is* studying.

The result: a study session that feels like play, produces measurable mastery, and ends with the learner having physically explored the entire structure of their document.

---

## 2. Problem, Opportunity & Requirement Traceability

### 2.1 Problem Statement

- **Passive format:** PDFs offer no interaction, no feedback, no reward. Learners re-read without knowing what they actually retained.
- **Motivation gap:** Gamified study apps exist, but they are flashcard skins. None give the learner a *world* whose geography is the document's structure — spatial memory is a powerful, unused encoding channel.
- **Comprehension gap:** Raw source text is often dense. Learners need the same facts re-taught at a friendlier reading level, with analogies — not highlighted quotes.
- **Structure blindness:** Learners miss how concepts connect. Mind maps fix this, but making them by hand is work most students skip.

### 2.2 Opportunity

Minecraft's interaction grammar (break, collect, craft, advance) maps 1:1 onto learning verbs (extract, retain, connect, master). A generated world gives every PDF a memorable spatial identity, and AI makes the transformation automatic for *any* document.

### 2.3 Hypotheses to Validate (not asserted facts)

- H1: Learners spend ≥2× longer studying a PDF-as-world than the same PDF in a viewer.
- H2: Quiz accuracy after a world session exceeds accuracy after equal-time reading.
- H3: The "new block → knowledge" reveal creates a curiosity loop strong enough to drive D7 return.

### 2.4 Requirement Traceability — every original ask, mapped

| Original requirement | Where it is fully specified |
|---|---|
| Game name **E-Minecraft**, E = Education | §1, §10.1 (branding) |
| Upload **any PDF**; AI reads **all of it carefully** | FR-101–FR-105, FR-201, §7.2 Coverage Gate |
| World is **100×100 minimum, larger when possible** | FR-301, §8.1 scaling table |
| **AI creates the world** for the player | FR-302–FR-306, §7.3 World Architect |
| **Break a new block → friendly PDF information** | FR-402, FR-501–FR-505 |
| **Earn an advancement → friendly PDF information** | FR-701–FR-703, §9.3 |
| **Never copy-paste PDF text**; teach the easier way | FR-202–FR-204, §7.4 Paraphrase & Grounding Gate |
| Information shown as a **mind map**; **skip when a map can't be made** | FR-601–FR-604, §7.5 |
| Popup design **like Minecraft** | §10.4 (pixel-exact UI spec) |

---

## 3. Vision, Goals & Non-Goals

### 3.1 Vision

> *Every document becomes a place. Every place you explore becomes knowledge you keep.*

### 3.2 Product Goals

| ID | Goal | Measured by |
|---|---|---|
| G1 | Any valid PDF becomes a playable, fully-covered world without human editing | ≥95% of uploads succeed end-to-end |
| G2 | Learning happens through play, not interruption | ≥70% of opened knowledge popups reach "Mark as learned" or quiz attempt |
| G3 | Teaching text is always original, friendly, and faithful | 0 verbatim-copy incidents; ≥90% faithfulness pass on QA sampling |
| G4 | Learners master measurably more than by reading | Quiz accuracy lift vs. reading control group (beta study) |
| G5 | The experience feels authentically Minecraft-like without using any Mojang assets | Art audit pass; playtest sentiment ≥4.2/5 on "feels like Minecraft" |
| G6 | Worlds are revisitable study spaces | ≥35% of worlds reopened within 7 days |

### 3.3 Non-Goals (explicitly out of scope)

- ❌ A full Minecraft clone — no survival hunger, no hostile mobs, no PvP, no redstone engineering at launch.
- ❌ A PDF viewer/annotator — we transform PDFs, we don't display them page-by-page.
- ❌ Verbatim reproduction of source text anywhere in the product (also a copyright safeguard).
- ❌ Using Mojang/Microsoft textures, sounds, fonts, code, or the Minecraft logo (see §14).
- ❌ Multiplayer at launch (architected for later "study parties").
- ❌ Native mobile apps at launch (responsive web + touch controls first).
- ❌ Training our own foundation models — we orchestrate existing LLMs with strict gates.

---

## 4. Personas & User Stories

### 4.1 Personas

| Persona | Profile | Core need | Failure mode we prevent |
|---|---|---|---|
| **Layla, 16** — exam student | Studies biology/history from school PDFs, loves Minecraft, short attention sessions | Turn a boring chapter into something she *wants* to finish | Abandoning after page 3 |
| **Omar, 21** — university student | Dense 120-page lecture packs, exams in 2 weeks, self-taught gamer | Structure + retention + a way to check what he actually knows | Illusion of competence from re-reading |
| **Ms. Hana, 38** — teacher | Assigns readings, wants proof of engagement | Assign a PDF-world to a class, see who mastered what (P2) | "Did they even read it?" |

### 4.2 User Stories

| ID | Story | Priority |
|---|---|---|
| US-01 | As Layla, I drag a PDF onto the site and watch my world being built so I feel excited before I even study. | P0 |
| US-02 | As Layla, when I break a glowing ore for the first time, a Minecraft-style popup teaches me that concept in simple words with an analogy. | P0 |
| US-03 | As Omar, I see a mind map of how the concept connects to others, so the chapter's structure clicks. | P0 |
| US-04 | As Omar, if a concept can't be mind-mapped, the popup simply teaches me without a broken/empty map. | P0 |
| US-05 | As Layla, earning an advancement shows me a bigger-picture insight from the PDF, not just a badge. | P0 |
| US-06 | As Omar, I press "Explain Simpler" and the AI re-teaches the same concept at an easier level. | P0 |
| US-07 | As Layla, a quick quiz inside the popup confirms I understood, and XP proves it. | P0 |
| US-08 | As Omar, my Codex collects everything I've learned with mastery bars, so I can review before the exam. | P0 |
| US-09 | As Layla, chapters are different biomes and locked regions open as I learn, so progress feels like adventure. | P0 |
| US-10 | As Omar, I close the tab and my world, inventory, and progress are exactly where I left them. | P0 |
| US-11 | As Layla, I can ask the Librarian villager a question about the PDF and get a grounded, friendly answer. | P1 |
| US-12 | As Ms. Hana, I share a world link with my class and see a mastery dashboard. | P2 |
| US-13 | As Omar, I export my learned notes and mind maps as a study sheet. | P1 |
| US-14 | As Layla, the game reads text aloud and offers a readable (non-pixel) font when I need it. | P1 |

---

## 5. Core Concept & Gameplay Loop

### 5.1 The Learning ↔ Mining Isomorphism

| Game verb | Learning verb | Artifact |
|---|---|---|
| Explore a biome | Survey a chapter | Region map |
| Break a Knowledge Ore | Extract a concept | Knowledge popup |
| Collect to inventory | Retain to memory | Codex card |
| Read a mind map | Connect concepts | Concept graph view |
| Open a Quiz Chest | Self-test | Quiz + feedback |
| Earn an advancement | Reach a milestone | Insight payload |
| Upgrade your pickaxe | Increase reading depth | Access to advanced concepts |
| Defeat the Guardian (quiz) | Prove whole-document mastery | "World Mastered" certificate |

### 5.2 End-to-End Loop

```
UPLOAD PDF
   │
   ▼
AI READS 100% OF DOCUMENT ──► Concept Graph ──► Knowledge Units (paraphrased, verified)
   │                                                   │
   ▼                                                   ▼
WORLD ARCHITECT builds ≥100×100 world  ◄──── Mind Maps + Quizzes forged per KU
   │
   ▼
PLAYER SPAWNS at The Library (title monument, signposts, tutorial)
   │
   ▼
EXPLORE ─► BREAK NEW BLOCK ─► KNOWLEDGE POPUP (Learn / Mind Map / Quiz)
   │              │                        │
   │              └── repeat breaks: tiny XP, no popup spam
   ▼
XP + ADVANCEMENTS (each carries an insight) ─► REGION GATES OPEN ─► TOOL UPGRADES
   │
   ▼
CODEX fills ─► SPACED REVIEW beacons ─► KNOWLEDGE GUARDIAN (final quiz)
   │
   ▼
WORLD MASTERED ─► fireworks, certificate export, replay/review anytime
```

### 5.3 Session Anatomy

- Target loop length: **10–20 minutes** = 1 region ≈ 4–8 concepts.
- Popups **pause the world** (single-player safe) and never auto-dismiss.
- Saving is continuous; quitting mid-popup loses nothing.
- A gentle in-game clock nudges breaks after 30 minutes ("Marathon Miner" advancement + rest tip).

---

## 6. Functional Requirements

Priority key: **P0** = MVP must-have · **P1** = Beta · **P2** = Post-launch.
Every FR below is testable; acceptance criteria (AC) are written for QA.

### 6.1 PDF Upload & Ingestion

| ID | Requirement | Pri |
|---|---|---|
| FR-101 | Drag-and-drop + file-picker upload of PDF files. Limits: ≤50 MB, ≤300 pages (MVP). Friendly validation errors styled as Minecraft signs. | P0 |
| FR-102 | Upload progress bar ("Uploading parchment…") with cancel. Duplicate detection via file hash → offer "Reopen existing world" or "Rebuild". | P0 |
| FR-103 | Text extraction from all pages (PyMuPDF). Scanned/image-only PDFs → OCR path (Tesseract/cloud OCR). If OCR unavailable/failed, explain clearly and stop — never build a half-empty world silently. | P0 (OCR: P1) |
| FR-104 | Password-protected PDFs → password prompt (password never stored). Corrupt files → friendly error + retry. | P0 |
| FR-105 | **Full-document guarantee:** every page is processed; a Coverage Report is produced ("Covered 42/42 sections · pages 1–96") and shown on the loading screen and in-world Library. No silent truncation, ever. | P0 |
| FR-106 | Language detection; MVP teaches in English; source language preserved for provenance. Arabic UI + Arabic teaching output. | P1 |
| FR-107 | User can delete the source PDF after build while keeping the world ("Keep source for rebuilds" toggle, default on). | P0 |

**AC (FR-105):** Given a 96-page PDF with 42 headings, when the build completes, then every substantive section maps to ≥1 Knowledge Unit, and the Coverage Report lists any intentionally excluded matter (title pages, blank pages, pure reference lists) with reasons.

### 6.2 AI Understanding Pipeline

| ID | Requirement | Pri |
|---|---|---|
| FR-201 | Build a **Concept Graph** of the whole document: typed nodes (concept, term, process, formula, figure, example) and typed edges (is-a, part-of, causes, depends-on, contrasts, sequence). Every node carries page provenance. | P0 |
| FR-202 | **Paraphrase policy:** all learner-facing teaching text is generated fresh. Zero verbatim runs >6 consecutive words (domain terms whitelisted); zero shared 8-grams with source. Automated gate (§7.4) blocks violations; regenerate up to 2×, then simplify-template fallback. | P0 |
| FR-203 | **Grounding policy:** every claim must be entailed by the source. No invented facts, numbers, or examples presented as source content. Analogies are labeled as analogies. Uncertain source → say so plainly ("Your PDF is vague here — here's the safest reading"). | P0 |
| FR-204 | **Friendly teaching style:** default grade-8 reading level, second person, ≤120 words per popup body, exactly one analogy and one concrete example where the source supports it, ending with a connection hook to a related concept. | P0 |
| FR-205 | **"Explain Simpler"** re-generates at grade-5 level (shorter sentences, everyday words) on demand, cached per KU. Third level "Like I'm 5" via repeat press. | P0 |
| FR-206 | Difficulty modes: **Apprentice / Scholar / Expert** (affects vocabulary depth and quiz difficulty, never factual coverage). | P1 |
| FR-207 | Provenance chip on every popup: "Based on pages 12–14 of your PDF" (page numbers only — never source sentences). | P0 |
| FR-208 | Per-KU confidence score; low-confidence KUs are flagged internally, phrased cautiously, and excluded from Guardian quiz scoring. | P0 |

**AC (FR-202):** For 100 sampled KUs across 10 diverse PDFs, automated gate reports 0 violations; human QA confirms meaning preserved in ≥90%.

### 6.3 World Generation

| ID | Requirement | Pri |
|---|---|---|
| FR-301 | **World size:** minimum **100×100** columns (10,000) for every world, regardless of document length. Auto-scales up with content richness: 128×128 default, up to **256×256** at MVP (table §8.1). World height 64. Bedrock border wall + distance fog. | P0 |
| FR-302 | **Structure mapping:** document title → spawn monument; chapters → biome regions; headings → landmarks/structures; key terms → Knowledge Ores; figures/tables → in-world paintings & map boards (redrawn schematically, never pasted images of text); formulas → formula plinths; summaries → Beacon plazas; references → Library shelves (metadata only). Full table §8.2. | P0 |
| FR-303 | **Deterministic seed** = hash(PDF bytes + pipeline version). Same PDF rebuilds the same world layout. "Regenerate layout" button re-rolls decoration seed only (knowledge placement stays complete). | P0 |
| FR-304 | **Coverage placement guarantee:** every KU is placed as a cluster of 3–5 Knowledge Ores; every cluster is reachable on foot (automated path validation over the heightmap); no KU behind unbreakable terrain. | P0 |
| FR-305 | **Streaming build:** playable spawn region within 60 s (p50) of upload for a 50-page PDF; remaining regions materialize with Minecraft-style "chunk loading" scaffolds and a progress banner. Full build ≤5 min (p95). | P0 |
| FR-306 | Region gating: chapter regions unlock in document order after learning N KUs (default: 60% of previous region), with a **Free Roam** toggle in settings for non-linear learners. Gates are Rune Doors that visibly dissolve. | P0 |
| FR-307 | Subject-aware theming: science → crystal caves/labs; history → ruins & desert temples; literature → enchanted forest; math → floating islands; default → classic overworld. Theme chosen by AI, overridable by user before build. | P1 |
| FR-308 | The Library hub: world-title monument, Coverage Report board, signpost per region, tutorial signs, the Librarian villager (P1), and the exit/save totem. | P0 |

**AC (FR-301):** A 1-page, 150-word PDF still produces a ≥100×100 world (a "Mini World" with fewer, well-spaced ores and a friendly notice), never a shrunken map.

### 6.4 Gameplay & Controls

| ID | Requirement | Pri |
|---|---|---|
| FR-401 | First-person controls: WASD move, mouse look (pointer lock), Space jump, Shift sneak, Ctrl sprint, LMB hold-to-break (crack animation), RMB place, 1–9 hotbar, E Codex, M world map, Tab advancements, Esc pause. Fully remappable. | P0 |
| FR-402 | **New-block reveal rule:** breaking a block *type* for the first time in a region, or breaking **any Knowledge Ore**, opens its Knowledge Popup. Re-breaking already-learned ore yields +2 XP and particles only — **no popup spam**. Per-type "already taught" state persists. | P0 |
| FR-403 | **Cozy mode (default, only mode at MVP):** no death penalty, no hostile mobs, no item loss. Falling off islands respawns you at the last Beacon with inventory intact. Learning is never punished. | P0 |
| FR-404 | Touch controls: virtual joystick + look area + break/place buttons; auto-detected on tablets. "Explorer Lite" low-graphics preset for weak devices. | P1 |
| FR-405 | Block breaking feels Minecraft-authentic: hold-to-break with 10-stage crack overlay, material-specific particles and sound, item pop-out that flies to the hotbar. Break speed scales with pickaxe tier. | P0 |
| FR-406 | Placement: decorative blocks placeable; Knowledge Ores are **not** placeable (they are curriculum, not inventory). Beacons of Recall are placeable to create review points. | P0 |
| FR-407 | Day/night cycle (cosmetic, 10-min day). Weather off by default for readability. | P1 |

**AC (FR-402):** Break 5 ores of the same learned concept → exactly 1 popup total; break a new concept's ore → popup within 150 ms.

### 6.5 Knowledge Popup (the star feature)

| ID | Requirement | Pri |
|---|---|---|
| FR-501 | Triggers: (a) first break of a new block type / any Knowledge Ore, (b) opening a Quiz Chest, (c) clicking an earned advancement's insight, (d) reopening a Codex card. One popup at a time; world pauses; movement keys released cleanly on close. | P0 |
| FR-502 | **Minecraft-style chrome** (full spec §10.4): dirt-texture header with 32×32 block icon, inventory-gray beveled panel, pixel title, black 2px outlines, MC-style buttons, item-tooltip purple accents. Original assets only. | P0 |
| FR-503 | Tabs: **📖 Learn** (friendly paraphrase + analogy box + provenance chip) · **🗺 Mind Map** (only if available, FR-602) · **❓ Quiz** (1–3 questions). Tab state remembered per KU. | P0 |
| FR-504 | Actions: **"Got it! +XP"** (marks learned-pending-quiz or learned if quiz passed), **"Explain Simpler"**, **"Ask the Librarian"** (P1), **Close (E/Esc)**. Popup never times out; never blocks Esc. | P0 |
| FR-505 | Connection hook footer: "This connects to *Calvin Cycle* — you'll find its ore deeper in this forest." Clicking sets a compass waypoint. | P0 |
| FR-506 | Text-to-speech button reads the Learn tab aloud (browser TTS at MVP). | P1 |
| FR-507 | Popup open latency <150 ms for pre-fetched KUs; skeleton shimmer styled as enchanting-table glyphs while loading. | P0 |

### 6.6 Mind Maps

| ID | Requirement | Pri |
|---|---|---|
| FR-601 | Each mind map is a subgraph of the Concept Graph centered on the popup's concept: **5–12 nodes, depth ≤3**, node labels ≤4 words, edge labels ≤3 words. Rendered Minecraft-style: center = grass block, branches = themed blocks, labels on wooden signs, edges = chain/rope lines. Pan, zoom, click-node → mini card, "Open full map" → Codex atlas. | P0 |
| FR-602 | **Skip rule (explicit product behavior):** if a meaningful map cannot be built — fewer than 3 related concepts, purely linear content with no branching relationships, single isolated fact, or extraction confidence <0.6 — the AI **omits the mind map entirely**. The Mind Map tab is hidden (not empty, not broken, not forced). The Learn tab remains fully functional. Skip reason is logged for QA. | P0 |
| FR-603 | Mind Map API returns `{available: false, reason}` for skipped maps; client must hide the tab and never render placeholder graphs. | P0 |
| FR-604 | Full Atlas view (M): all learned concepts as one growing world-map of knowledge; unlearned nodes shown as fogged silhouettes. Export current map as PNG. | P1 |

**AC (FR-602):** Upload a PDF of pure narrative prose with no conceptual structure → popups appear with Learn + Quiz only; zero empty map canvases anywhere in the session.

### 6.7 Advancements & Progression

| ID | Requirement | Pri |
|---|---|---|
| FR-701 | Minecraft-style toast, top-right: gold "Advancement made!" + name + 32×32 icon, slide-in with original chime, 5 s dwell, click to expand. Queue max 3 visible; the rest queue politely. | P0 |
| FR-702 | **Every advancement carries an Insight Payload** — a friendly, paraphrased bigger-picture teaching moment (chapter summary, cross-chapter connection, or study strategy tied to the learner's actual progress). Clicking the toast opens the Knowledge Popup pre-filled with that insight. Major advancements auto-open it. | P0 |
| FR-703 | Advancements screen (Tab): Minecraft-style tree with roots per chapter, tiers (Task → Goal → Challenge), locked/earned states, progress counters. Catalog of 22 launch advancements in §9.3. | P0 |
| FR-704 | XP economy: ore break +10, KU mastered +25, advancement +20–100, Guardian +250. Level curve: level *n* requires 100×*n* XP. XP bar above hotbar, green, with level number. | P0 |
| FR-705 | Tool tiers gate concept depth: Wooden Pickaxe (start) → Stone (5 KUs) → Iron (15 KUs, required for Insight Crystals/advanced KUs) → **Diamond Scholar's Pickaxe** (30 KUs, required to challenge the Guardian). Upgrades are earned by learning, never purchased. | P0 |
| FR-706 | Daily streak + gentle goals ("Learn 3 concepts today"). Streaks reward consistency, never punish absence (no streak-loss shame). | P1 |
| FR-707 | Cosmetic unlocks (particle trails, pickaxe skins, capes) from milestones. No pay-to-win, no loot boxes. | P2 |

### 6.8 Quizzes & Mastery

| ID | Requirement | Pri |
|---|---|---|
| FR-801 | Quiz Forge generates 1–3 questions per KU (MCQ 4-option, True/False; short-answer P1), grounded strictly in source, with explanation text for every option (why right/wrong), all paraphrased. | P0 |
| FR-802 | Instant feedback: correct → orb chime + green flash + XP; wrong → soft thud, gentle hint, retry allowed. Wrong answers never remove XP. | P0 |
| FR-803 | Mastery model: KU states = *discovered → learned → mastered*. Mastered = 2 correct answers separated by ≥1 day (spaced). Mastery drives region gates, tool tiers, and the Coverage Board. | P0 |
| FR-804 | Quiz Chests: placed ~1 per 3 KUs; opening one starts a mixed 5-question chest quiz for that region with bonus XP. | P0 |
| FR-805 | **Knowledge Guardian:** friendly golem at the world's final shrine. 10-question comprehensive quiz spanning all regions (weighted to weak spots). Pass ≥80% → "World Mastered": fireworks, certificate export, world border turns gold. Retry unlimited; between attempts the Guardian *teaches* your 2 weakest concepts. | P0 |
| FR-806 | Anti-gaming: question order and option order shuffled per attempt; parallel question variants per KU. | P1 |

### 6.9 Codex, Review & the Librarian

| ID | Requirement | Pri |
|---|---|---|
| FR-901 | **Codex (E):** inventory-style book of all discovered KUs as cards; search, filter by region/state, mastery bars, reopen any popup. Chapter mastery % header per region. | P0 |
| FR-902 | **Beacons of Recall:** reviewing at a beacon serves due cards (SM-2-lite spaced repetition). Placing a beacon creates a personal review spot; beam color = due-count urgency. | P1 |
| FR-903 | Review queue surfaces "3 cards due" on the HUD quest tracker; reviewing grants full XP (review is rewarded, not chore-coded). | P1 |
| FR-904 | **Ask the Librarian (P1):** a villager NPC in the Library; typed questions answered strictly from the Concept Graph + source chunks, paraphrased, with page provenance; refuses out-of-document questions politely ("That's outside this book, traveler"). Rate-limited, logged for quality. | P1 |

### 6.10 Accounts, Saving & Library

| ID | Requirement | Pri |
|---|---|---|
| FR-1001 | Guest mode: full experience without signup; progress in local save + anonymous cloud token. One-click upgrade to account (email/OAuth) merges progress. | P0 |
| FR-1002 | Continuous autosave (position, inventory, learned states, advancements, quiz history) every 10 s and on every mutation; resume exactly where left. | P0 |
| FR-1003 | **World Library:** shelf UI of all built worlds (book-spine cards with title, coverage %, mastery %, last played). Reopen, rebuild, rename, delete (with undo toast). | P0 |
| FR-1004 | Share world (P2, teacher): read-only assignment link; recipients build their own progress from the same manifest. | P2 |

### 6.11 Settings & Accessibility

| ID | Requirement | Pri |
|---|---|---|
| FR-1101 | Settings pause menu: sound (master mute + sliders), graphics presets (Fast/Fancy/Fabulous-style), view distance, FOV, mouse sensitivity, key remaps, Free Roam toggle, difficulty mode. | P0 |
| FR-1102 | Accessibility: readable-font toggle (pixel ↔ Atkinson Hyperlegible), UI scale 100–150%, colorblind-safe ore patterns (shape/pattern coding in addition to color), reduced-motion mode, full keyboard navigation of popups, TTS, captions for all audio cues. WCAG 2.1 AA for all 2D UI. | P0 (TTS: P1) |
| FR-1103 | Popups and toasts never rely on color alone; every ore type has a distinct silhouette/pattern. | P0 |

### 6.12 Export & Sharing

| ID | Requirement | Pri |
|---|---|---|
| FR-1201 | Export **Study Sheet**: all learned KUs as friendly paraphrased notes + mini mind maps, as Markdown and styled PDF. Clearly labeled "AI-generated study aid — verify against your source." | P1 |
| FR-1202 | Export any mind map as PNG (Minecraft-styled) and as JSON. | P1 |
| FR-1203 | "World Mastered" certificate PNG with world name, date, mastery score. | P1 |

### 6.13 Teacher & Classroom (P2)

| ID | Requirement | Pri |
|---|---|---|
| FR-1301 | Teacher dashboard: assign a world to a class via link/code; per-student coverage %, mastery %, time-in-world; class concept-weakness heatmap. | P2 |
| FR-1302 | FERPA/GDPR-aligned class rosters; student data minimal and deletable. | P2 |

---

## 7. AI Pipeline Specification

### 7.1 Stage Overview

```
[1 Ingest] → [2 Extract+OCR] → [3 Clean+Segment] → [4 Global Read]
     → [5 Concept Graph] → [6 Knowledge Units] → [7 Paraphrase+Verify Gate]
     → [8 Mind Map Builder] → [9 Quiz Forge] → [10 World Architect] → [11 Manifest+QA]
```

| Stage | Input → Output | Engine | Budget (50-page doc) | Failure fallback |
|---|---|---|---|---|
| 1–2 | PDF → raw text + page map + figures | PyMuPDF; Tesseract OCR | ≤10 s | Friendly stop with reason (FR-103/104) |
| 3 | Raw → cleaned sections (heading tree, tables normalized, headers/footers stripped) | Rules + small model | ≤5 s | Flat segmentation by page windows |
| 4 | Sections → global summary + document type + theme suggestion ("reads the whole book first") | Large LLM, map-reduce over chunks with overlap | ≤20 s | Retry; then section-only mode with warning |
| 5 | Sections + global summary → Concept Graph (typed nodes/edges, provenance, confidence) | Large LLM, structured output | ≤30 s | Smaller-model extraction; low-confidence flags |
| 6 | Graph → Knowledge Units (one per teachable concept) | Large LLM | ≤30 s | Merge tiny nodes; split giant ones (≤1 KU per ~250 source words) |
| 7 | KU drafts → verified friendly text (+simpler variants) | Large LLM + gate (§7.4) | ≤40 s | 2 regenerations → template-simplify → flag |
| 8 | KU neighborhoods → mind maps or explicit skip | Mid LLM + rules (§7.5) | ≤15 s | Skip map (never block the KU) |
| 9 | KUs → quiz items + explanations + variants | Mid LLM + grounding check | ≤20 s | Fallback TF questions from verified claims |
| 10 | Graph + counts → region layout, biome assignment, ore placement, gates, landmarks | Rules engine + LLM flavor pass | ≤15 s | Deterministic template layout (still ≥100×100, full coverage) |
| 11 | All artifacts → World Manifest + Coverage Report + QA sampling | Validators | ≤5 s | Block publish on any P0 gate failure; user sees honest retry UI |

Total target: **≤3 min p95**, with spawn playable at **≤60 s p50** via streaming (FR-305).

### 7.2 Coverage Gate (the "reads all of it carefully" guarantee)

- Every substantive section (≥40 words of body text) must map to ≥1 KU.
- Exclusions allowed only for: cover/title pages, blank pages, pure bibliographies, tables of contents — each listed with reason in the Coverage Report.
- Gate: `covered_sections / substantive_sections == 1.0` or the build fails QA and retries the missing sections.
- The report is user-visible (loading screen + Library board): *"I read all 96 pages and carved 58 concepts into your world."*

### 7.3 World Architect (AI builds the world)

- Inputs: Concept Graph, KU count, chapter tree, theme, seed.
- Outputs: region polygons on the grid, biome per chapter, landmark positions, ore cluster placements (3–5 per KU, min 12 blocks between clusters of different KUs), gate positions, beacon plazas, Quiz Chest distribution, Guardian shrine, decoration pass (trees, ruins, lamps — flavor only).
- Hard validators: size ≥100×100; every cluster path-reachable (A* over heightmap, max slope rules); gates consistent with FR-306; spawn safe; no floating curriculum.

### 7.4 Paraphrase & Grounding Gate (never copy-paste)

```text
verify(teaching_text, source_chunks):
  1. Lexical gate:
     - longest common word-run with source ≤ 6 (whitelist: domain terms, names, formulas)
     - zero shared 8-grams
     → FAIL("verbatim") if violated
  2. Meaning gate:
     - cosine(embed(teaching_text), embed(source_chunk)) ≥ 0.72
     → FAIL("meaning_drift") if below
  3. Faithfulness gate:
     - LLM judge: every factual claim entailed by cited source span
     - analogies must be marked as analogies, not source facts
     → FAIL("hallucination") if any unsupported claim
  4. Style gate:
     - reading level ≤ grade 8 (≤ grade 5 for Simpler)
     - ≤ 120 words body; friendly second-person tone
  On FAIL: regenerate (≤2) with the failure reason injected.
  Still failing: deterministic simplify-template from verified claims; flag for QA.
  Publish only on full PASS. Log all gate results.
```

### 7.5 Mind Map Builder — generate vs. skip (explicit)

**Generate when ALL are true:**
- The KU's neighborhood has ≥3 concept nodes and ≥2 meaningful typed edges.
- Relationships are hierarchical/relational (part-of, causes, types, contrasts), not a bare list.
- Extraction confidence ≥0.6.

**Skip (leave it out) when ANY is true:**
- Fewer than 3 related concepts, or a single isolated fact.
- Purely linear/chronological content with no branching structure.
- Low confidence or failed relationship extraction.

On skip: return `{available:false, reason}`; UI hides the tab (FR-602/603); the Learn tab is unaffected; reason logged. **Never** render an empty, forced, or broken map.

Map constraints: 5–12 nodes, depth ≤3, short labels, no cycles rendered (graph cycles collapsed to nearest tree + a "loops back" edge badge).

### 7.6 Prompt Templates (production starting points)

**A. Global Reader**
```text
You are the Reader for E-Minecraft. Read the ENTIRE document summary chain below.
Return JSON: {document_type, subject_theme, chapter_tree[], global_summary(≤200 words,
your own words), tone_notes}. Never quote source sentences. Identify every substantive
section so none can be skipped downstream.
```

**B. Concept Cartographer**
```text
You are the Cartographer. From the section text and global summary, extract a concept
graph. Nodes: {id, label(≤4 words), type, page_span, confidence}. Edges: {from, to,
type ∈ [is_a, part_of, causes, depends_on, contrasts, sequence], confidence}.
Only extract what the text supports. Do not invent concepts. Cover EVERY substantive
idea in this section. Output strict JSON.
```

**C. Friendly Teacher (Paraphraser)**
```text
You are the Teacher in a Minecraft-style learning game. Teach ONE concept to a curious
student using ONLY the provided source span. Rules:
- Your own words always. Never reuse a source phrase longer than 6 words.
- Grade-8 reading level, warm and playful, second person, ≤120 words.
- Exactly one everyday analogy (label it as an analogy) and one concrete example
  supported by the source.
- End with one sentence connecting to: {related_concept}.
- If the source is unclear, say so honestly.
Return JSON: {title, body, analogy, example, connection_hook, claims:[{text, page_span}]}.
```

**D. Mind Mapper**
```text
You are the Map Maker. Given the concept neighborhood below, decide FIRST whether a
meaningful mind map is possible (≥3 related concepts, real relationships, confidence
≥0.6). If not, return {"available": false, "reason": "..."}.
If yes, return {"available": true, "center": id, "nodes":[...≤12], "edges":[...],
"depth": ≤3} with labels ≤4 words. Only use provided nodes/edges. Strict JSON.
```

**E. World Architect (flavor pass)**
```text
You are the World Architect. The layout engine already placed regions and ores.
Given chapter titles and theme, name each region (≤3 words, e.g., "Forest of Cells"),
write 1 signpost line per region (≤12 words, your own words), and pick 1 landmark
style per chapter from the allowed catalog. Never state facts not in the summaries.
Strict JSON.
```

**F. Examiner (Quiz Forge)**
```text
You are the Examiner. Write {n} questions for this Knowledge Unit using only its
verified claims. MCQ: 4 options, 1 correct, plausible distractors from related
concepts (never trick wording). For EVERY option write a 1-sentence why-right/wrong
explanation in your own words. Difficulty: {mode}. Return strict JSON with
{question, options[], correct_index, explanations[], claim_refs[]}.
```

### 7.7 Cost & Caching

- Cache every artifact by `(pdf_hash, pipeline_version, stage)`; rebuilds are near-free.
- Tiered models: large for stages 4–7, mid for 8–9, rules for 10. Target ≤ **$0.35 per 50-page world** (validate in M1); Simpler/Librarian calls metered per plan.

---

## 8. World Design Specification

### 8.1 Dimensions & Scaling

| Knowledge Units | World size (columns) | Total columns | Notes |
|---|---|---|---|
| 1–25 | **100×100 (minimum, always)** | 10,000 | "Mini World" notice; sparse, cozy |
| 26–80 | 128×128 (default) | 16,384 | Typical chapter pack |
| 81–200 | 192×192 | 36,864 | Textbook territory |
| 201+ | 256×256 (MVP cap) | 65,536 | Larger via "Expeditions" post-launch |

Height: 64 blocks. Border: unbreakable bedrock wall + fog. Chunks: 16×16×64.

### 8.2 Document → World Mapping

| PDF element | World feature |
|---|---|
| Document title | Spawn monument at The Library (title on giant sign) |
| Chapter / major section | Biome region with Rune Door gate |
| Heading / subsection | Landmark structure (tower, grove, ruin, lab bench) |
| Key term / concept | **Knowledge Ore** cluster (3–5 blocks) |
| Advanced / deep concept | **Insight Crystal** (Iron pickaxe required) |
| Figure / diagram | Wall painting / map board — schematically redrawn, never a pasted text image |
| Table | Market-stall board with simplified interactive table |
| Formula / equation | Formula plinth (glowing symbols; popup explains each variable) |
| Chapter summary | Beacon plaza + chapter-summary advancement insight |
| Examples / case studies | "Story campfire" blocks with example popups |
| References / bibliography | Library shelves (metadata only, not teachable) |
| Whole-document mastery | Knowledge Guardian shrine |

### 8.3 Block Taxonomy

| Block | Look (original 16×16) | Meaning | Trigger | XP |
|---|---|---|---|---|
| Knowledge Ore | Stone with glowing rune veins, color+pattern per concept family | One KU | Break → popup | +10 |
| Insight Crystal | Deepslate with cyan crystal clusters | Advanced KU | Break (Iron+) → popup | +15 |
| Chapter Stone | Biome-tinted carved stone | Region intro | First break in region → region overview popup | +10 |
| Quiz Chest | Chest with question-mark latch | Region quiz | Open → 5-question quiz | +5/question |
| Beacon of Recall | Small beacon, beam color = due count | Spaced review | Interact → review session | +25/card |
| Rune Door | Carved gate, dissolves on unlock | Progress gate | Auto on gate condition | — |
| Lore Bookshelf | Shelf with tiny books | Codex shortcut | Interact → Codex | — |
| Story Campfire | Campfire with log seats | Worked example | Interact → example popup | +10 |
| Border Bedrock | Dark unbreakable | World edge | Unbreakable | — |

### 8.4 Density & Placement Math

- Knowledge blocks = `KUs × 4` (avg cluster 4). Example: 58 KUs → ~232 ore blocks across 16,384 columns (~1.4% curriculum density — enough to find, sparse enough to feel earned).
- Clusters sit near their chapter landmark; min 12-block spacing between different-KU clusters; every cluster within 40 blocks of a path.
- 1 Quiz Chest per 3 KUs; 1 Beacon plaza per region; 1 Guardian shrine per world.

### 8.5 The Knowledge Guardian

- A tall, friendly stone golem with glowing eyes at the final shrine — curious, never violent.
- Challenge requires Diamond Scholar's Pickaxe (30 KUs mastered) — the world visibly prepares you.
- 10 questions weighted toward weakest KUs; ≥80% passes. On failure, the Guardian *teaches* your 2 weakest concepts (popup) and invites a retry. On pass: fireworks, gold border, "World Mastered" advancement + certificate.

---

## 9. Progression, Rewards & Advancements

### 9.1 XP & Levels

`level(n) requires 100 × n XP` · Sources: ore +10, crystal +15, KU mastered +25, quiz correct +5, advancement +20–100, review +25/card, Guardian +250. Wrong answers: 0 loss, ever.

### 9.2 Tool Tiers (learning-gated)

| Tier | Unlock | Can break |
|---|---|---|
| Wooden Pickaxe | Start | Everything basic |
| Stone Pickaxe | 5 KUs learned | Faster breaks |
| Iron Pickaxe | 15 KUs learned | Insight Crystals (advanced concepts) |
| Diamond Scholar's Pickaxe | 30 KUs mastered | Guardian gate rune |

### 9.3 Launch Advancement Catalog (22)

Every advancement's **Insight Payload** is paraphrased, grounded, and friendly (FR-702).

| # | Name | Trigger | XP | Insight payload |
|---|---|---|---|---|
| 1 | Getting an Education | Break your first block | 20 | World overview: what this PDF is about, in 3 sentences |
| 2 | Knowledge Is Power | First Knowledge Ore | 20 | The KU card (standard popup) |
| 3 | Curious Mind | Open your first mind map | 20 | How this document's ideas connect overall |
| 4 | Bookworm | Learn 5 KUs | 30 | Chapter-1 summary in plain words |
| 5 | Simplifier | Use "Explain Simpler" 3× | 20 | Study tip: asking for easier words is a skill, not a weakness |
| 6 | Quiz Whiz | 5 correct answers in a row | 40 | The concept you're strongest in + why it matters |
| 7 | Second Chance | Pass a quiz after a miss | 20 | Growth-mindset note + the missed concept re-taught |
| 8 | Map Maker | View 5 mind maps | 30 | Cross-chapter connection insight |
| 9 | Region Rover | Unlock a 2nd region | 30 | Bridge insight: how chapter 1 leads into chapter 2 |
| 10 | Crystal Clear | Break first Insight Crystal | 30 | The advanced KU card |
| 11 | Chapter Champion | 100% mastery of a region | 60 | That chapter's big picture + exam-style takeaway |
| 12 | Deep Slate Scholar | Learn 15 KUs | 50 | Mid-document synthesis |
| 13 | Hotbar Historian | Collect 10 Codex cards | 30 | Your personal knowledge recap so far |
| 14 | Beacon Builder | Place a Beacon of Recall | 20 | Why spaced review beats re-reading |
| 15 | Full Stack of Facts | Learn 64 KUs (a full stack!) | 100 | Whole-document synthesis |
| 16 | Explorer | Visit every region | 40 | The document's complete structure as a journey |
| 17 | Comeback Kid | Return on a new day | 20 | Yesterday's weakest concept, refreshed |
| 18 | Efficient Miner | 3 KUs learned in 10 minutes | 30 | Focus tip tied to your pace |
| 19 | Night Owl | Study during in-game night | 20 | Light-hearted note + due-review nudge |
| 20 | Marathon Miner | 30-minute session | 20 | Break reminder + session recap |
| 21 | The Guardian's Respect | Pass the Guardian quiz | 250 | Whole-book mastery narrative |
| 22 | World Mastered | 100% KU mastery | 100 | Certificate + "teach it back" challenge prompt |

---

## 10. UX / UI Specification (Minecraft-authentic, original assets)

### 10.1 Brand & Art Direction

- **Name lockup:** "E-MINECRAFT" in blocky pixel letters; the **E** rendered as an emerald-green grass block; subtitle "Education, block by block."
- **All textures original 16×16**, hand-authored in a Minecraft-*inspired* style. No Mojang assets, fonts, or sounds (see §14).
- **Palette (subject-locked, 8 hues + neutrals):**

| Role | Hex | Use |
|---|---|---|
| Grass Green | `#6FCF4A` | Dominant world fields, brand E |
| Dirt Brown | `#9B6A3C` | Popup headers, warm surfaces |
| Stone Gray | `#8A8A8A` | Buttons, neutral blocks |
| UI Silver | `#C6C6C6` | Inventory-style panel bodies |
| XP Green | `#7FEF3F` | XP bar, success, "Got it!" |
| Gold | `#FCDC5F` | Advancement titles, rewards, warnings |
| Diamond Cyan | `#4AEDD9` | Mind-map edges, info, crystals |
| Redstone Red | `#FF4B4B` | Danger, wrong-answer flash (gentle) |
| Deepslate | `#2B2B33` | Backgrounds, text on light |
| Obsidian Scrim | `rgba(16,12,24,0.72)` | Modal overlay |

- **Typography:** display = open pixel font (e.g., *Silkscreen* / *Jersey 10*, OFL); body = readable sans with toggle to *Atkinson Hyperlegible* (FR-1102). Pixel text always ≥16 px effective, dark drop-shadow offset 2px for contrast.
- **Chrome grammar:** 2px black outlines; 3-slice bevels (light top-left `#FFFFFF`, dark bottom-right `#3F3F3F`); zero border-radius; item tooltips use the classic dark panel with **purple `#2D0A63` border**; scrollbars restyled as thin stone tracks with dirt thumbs (never browser-default).

### 10.2 Screen Inventory

| Screen | Pri | Notes |
|---|---|---|
| Landing / Upload | P0 | Big dirt-panel dropzone, animated panorama of a demo world behind, 3-step "Upload → AI reads → Mine knowledge" strip |
| Building World | P0 | Minecraft-style progress bar + Coverage ticker ("Reading page 41/96…") + rotating tips |
| World HUD | P0 | §10.3 |
| Knowledge Popup | P0 | §10.4 |
| Advancement toast + tree | P0 | §10.5 |
| Codex | P0 | Inventory-book grid |
| Pause / Settings | P0 | MC-style stacked buttons |
| World Library | P0 | Bookshelf of worlds |
| Atlas (full mind map) | P1 | §10.6 |
| Guardian shrine UI | P0 | Quiz in popup chrome + golem portrait |
| Teacher dashboard | P2 | Clean web UI, same palette |

### 10.3 HUD Layout

```
┌──────────────────────────────────────────────────────────────┐
│ [Minimap: chapter-colored]                 [🔊 Mute] [⚙]      │
│                                            [Advancement toast]│
│ Quest tracker:                                                │
│  "Forest of Cells: learn 3/8"                                 │
│                                                               │
│                        ＋ (crosshair)                         │
│                                                               │
│              [XP bar ███████░░░  Lv 4]                        │
│              [Hotbar: 9 beveled slots]                        │
└──────────────────────────────────────────────────────────────┘
```

- Hotbar shows pickaxe tier, collected decorative blocks, beacon, codex book, compass.
- Mute is one always-visible control, top-right; sound **on by default at 60%**; every sound is tied to a visible event (§10.8).

### 10.4 Knowledge Popup — pixel-level spec

- **Size:** 640×480 logical, integer-scaled to viewport (max 90vw/85vh); centered; scrim behind; world paused.
- **Header (48px):** dirt texture; left: 32×32 icon of the broken block (animated bob); title = concept name in pixel font, white with 2px shadow; right: ✕ close (beveled 24px button).
- **Tab row:** 3 inventory-style tabs — Learn 📖 / Mind Map 🗺 (hidden if skipped) / Quiz ❓; active tab connects seamlessly to body (classic inventory look).
- **Learn body:** silver panel; friendly text ≤120 words at 16–18px; **Analogy box** styled as a wooden sign ("💡 Think of it like…"); provenance chip bottom-left: "📄 Based on pages 12–14"; connection hook footer with compass link.
- **Button row (MC buttons):** `Got it!  +25 XP` (XP-green tint on hover) · `Explain Simpler` · `Take Quiz`. Hover = classic light-blue tint + white text; press = inverted bevel + click sound.
- **Behavior:** entrance scale 0.92→1.0 over 120 ms + "pop"; E/Esc closes; focus trapped for keyboard users; reopening from Codex restores last tab; never auto-closes.
- **Quiz tab:** question on a parchment panel; 4 beveled option buttons; correct → green flash + orb chime + XP fly-to-bar; wrong → gentle red shake (2px, reduced-motion aware) + hint sign; explanation appears under each answered option.
- **Mind Map tab:** §10.6 rendering inside the panel with pan/zoom; "Open in Atlas" button.

### 10.5 Advancement Toast & Tree

- Toast: 320×64, top-right, slides in 200 ms, gold pixel title "Advancement made!", name below in white, 32×32 icon left, original chime. Click → insight popup (FR-702). Dwell 5 s; hover pauses dwell; max 3 stacked.
- Tree screen: dark deepslate background, connecting lines, node frames (task=square, goal=rounded-bevel, challenge=spiked frame — all original), earned = lit + colored icon, locked = grayscale + hint tooltip. Progress counters ("Knowledge Ores 12/58").

### 10.6 Mind Map Rendering

- Center node = grass block; branch nodes = theme blocks (ore/crystal/book/plinth by type); labels on hanging wooden signs; edges = pixel chain/rope with tiny arrowheads; edge labels on mini plaques.
- Interactions: drag-pan, wheel/pinch-zoom (0.5×–2×), click node → mini card with "Open popup"; layout = radial tree, deterministic; fogged silhouettes for unlearned neighbors (Atlas only).
- Export PNG keeps the Minecraft styling; JSON export uses §20 schema.

### 10.7 Loading Screen & Tips

Blurred slowly-panning world panorama; dirt progress bar; stage label ("The Cartographer is mapping concepts…"); Coverage ticker; rotating tips:
1. "Breaking a glowing ore reveals a concept from your PDF!"
2. "Advancements aren't just badges — click them for big-picture insights."
3. "Stuck on hard words? Hit Explain Simpler. No judgment here."
4. "Beacons of Recall bring back concepts right before you'd forget them."
5. "Your pickaxe upgrades when you learn — not when you pay."
6. "The Guardian only asks what your PDF actually taught."

### 10.8 Audio (original or CC0 only)

| Event | Sound | Default |
|---|---|---|
| Ambience | Soft wind / cave hum per biome, −18 LUFS | On, 60% |
| Block break | Material crunch, pitch varies | On |
| Ore reveal | Pop + warm chime | On |
| Advancement | Original 3-note ding (NOT Minecraft's) | On |
| Quiz correct / wrong | Orb ding / soft thud | On |
| Guardian pass | Firework cracks | On |

Single master mute, top-right, always visible, state icon 🔊/🔇; captions mode replaces cues with visual pulses (FR-1102).

### 10.9 Motion & Feedback

Block cracks (10 stages), particles on break, item fly-to-hotbar, XP fly-to-bar, toast slide, popup pop, gate dissolve, beacon beam pulse. All respect `prefers-reduced-motion` (instant states, no shake/pan).

### 10.10 Responsive

Desktop-first (keyboard+mouse). ≥1024px full HUD; 768–1023px compact HUD + touch controls; <768px "Explorer Lite" (P1): simplified render distance, larger touch targets, popup goes near-fullscreen with same chrome.

---

## 11. Technical Architecture

### 11.1 Stack (proven, minimal)

```
┌────────────── Client (Web) ──────────────┐
│ React + TypeScript + Vite                │
│ Three.js voxel engine (custom, chunked)  │
│ Zustand (game state) · TanStack Query    │
│ Mind map: SVG renderer (custom radial)   │
└──────────────┬───────────────────────────┘
               │ REST + SSE (build progress)
┌──────────────▼───────────────────────────┐
│ API: FastAPI (Python) · JWT auth         │
│ Workers: Celery/RQ (pipeline stages)     │
│ LLM Gateway: vendor-agnostic, structured │
│   outputs, retries, gate enforcement     │
│ PDF: PyMuPDF · OCR: Tesseract            │
└──────┬──────────────┬──────────────┬─────┘
       │              │              │
  Postgres+pgvector  S3-compatible  Redis
  (entities, saves)  (PDFs, manifests, (queue,
                      textures)        cache)
```

### 11.2 Client Rendering Requirements

- Chunked voxels (16×16×64), **greedy meshing** in Web Workers; single texture atlas; face culling; frustum culling; view distance 6 chunks default (3 on Lite).
- One `requestAnimationFrame` loop; damped pointer-lock camera; `devicePixelRatio` capped at 2 (1.25 on Lite).
- Lighting baked per-chunk (vertex AO + static sun); no per-frame shadow-map recompute; entities instanced; geometry/materials pooled and reused.
- Target **60 fps** on integrated GPU at 1080p; ≥30 fps floor on Lite; no quality drop while dragging/looking.
- Graceful fallback: no WebGL2 → styled 2D "Expedition Map" mode (top-down world, same popups/curriculum) so learning never breaks.

### 11.3 API Surface

| Method | Path | Purpose |
|---|---|---|
| POST | `/api/documents` | Upload PDF → `{document_id}` |
| GET | `/api/documents/{id}/events` | SSE: stage progress, coverage ticker, errors |
| GET | `/api/worlds/{id}/manifest` | Full world manifest (§20.3) |
| GET | `/api/worlds/{id}/regions/{rid}` | Region detail + chunk payloads |
| GET | `/api/kus/{id}?level=8|5|eli5` | Teaching card (cached) |
| POST | `/api/kus/{id}/simplify` | Next simpler variant |
| GET | `/api/kus/{id}/mindmap` | Map JSON or `{available:false, reason}` |
| POST | `/api/kus/{id}/ask` | Librarian Q&A (P1, grounded) |
| GET | `/api/quizzes/{id}` / POST `/attempts` | Fetch quiz / submit answers → feedback+mastery |
| GET/PUT | `/api/worlds/{id}/progress` | Save slot sync (debounced, conflict-safe) |
| GET | `/api/worlds/{id}/advancements` | Catalog + earned + insight payloads |
| POST | `/api/worlds/{id}/guardian` | Guardian attempt |
| POST | `/api/worlds/{id}/export` | Study sheet / certificate |
| DELETE | `/api/documents/{id}` | Delete source (+optional world) with undo window |

### 11.4 Data Model (core entities)

| Entity | Key fields |
|---|---|
| `users` | id, auth, plan, settings, created_at |
| `documents` | id, user_id, hash, page_count, language, status, storage_key, keep_source |
| `concept_nodes` / `concept_edges` | document_id, label, type, page_span, confidence / from, to, type |
| `knowledge_units` | id, document_id, node_id, title, body_levels{8,5,eli5}, analogy, example, hook, claims[], confidence, gate_results |
| `mindmaps` | ku_id, available, reason, graph_json |
| `worlds` | id, document_id, seed, size, theme, manifest_key, pipeline_version |
| `player_progress` | user_id, world_id, position, inventory, tool_tier, xp, level, settings |
| `learned_kus` | state(discovered/learned/mastered), timestamps, mastery_schedule |
| `advancements_earned` | id, earned_at, insight_ku_ref |
| `quiz_items` / `quiz_attempts` | ku_id, payload / answers, score, feedback |
| `coverage_reports` | sections_total, covered, exclusions[{span, reason}] |

### 11.5 Security & Privacy Requirements

- TLS everywhere; PDFs encrypted at rest (AES-256), private buckets, short-lived signed URLs.
- **Never train models on user documents**; LLM calls under zero-retention terms where available.
- Delete-my-data: one action removes PDF, world, progress (30-day soft-delete undo, then hard purge).
- Guest tokens scoped per device; account merge explicit.
- Upload moderation scan before generation; educational-context policy for sensitive topics.
- Minors: age gate + guardian consent flow where required (GDPR-K/COPPA); school mode FERPA-aligned (P2).
- AI disclosure on every teaching surface: "AI-generated study aid — verify with your source."

---

## 12. Non-Functional Requirements

| ID | Requirement | Target |
|---|---|---|
| NFR-01 | Upload → playable spawn (50-page PDF) | p50 ≤60 s, p95 ≤150 s |
| NFR-02 | Full world build | p95 ≤5 min |
| NFR-03 | Render performance | 60 fps target / ≥30 fps floor (Lite), integrated GPU, 1080p |
| NFR-04 | Popup open (cached KU) | <150 ms |
| NFR-05 | Explain Simpler generation | <4 s p95 (cached thereafter) |
| NFR-06 | Landing TTI | <2 s on 4G |
| NFR-07 | Availability | 99.5% monthly (MVP) |
| NFR-08 | Browser support | Latest Chrome/Edge/Firefox/Safari; WebGL2; 2D fallback |
| NFR-09 | Accessibility | WCAG 2.1 AA on all 2D UI; full keyboard path through primary loop |
| NFR-10 | Autosave durability | ≤10 s of progress lost on crash |
| NFR-11 | Cost per 50-page world | ≤$0.35 generation (validated M1) |
| NFR-12 | Localization | EN at MVP; AR (RTL UI) P1; string-externalized from day 1 |
| NFR-13 | Concurrent builds | 100 simultaneous pipelines without p95 breach (autoscaled workers) |

---

## 13. Edge Cases & Error Handling

| Case | Behavior |
|---|---|
| Scanned/image-only PDF | OCR path; if OCR fails → honest sign-styled error, no partial world |
| <200 words total | "Mini World" ≥100×100 with few ores + friendly notice ("Small parchment, small quarry!") |
| >300 pages / >50 MB | Friendly limit message + suggest splitting; never silent truncation |
| Corrupt / non-PDF | Sign-styled validation error + retry |
| Password-protected | Password prompt (never stored); wrong password → gentle retry |
| Non-text content (sheet music, blueprints) | Detect low text yield → explain we teach text-based documents; offer cancel |
| Table/figure-heavy | Tables normalized to text; figures schematically redrawn; captions teach |
| Math-heavy | Formulas preserved as formulas (whitelisted in lexical gate); plinths explain variables |
| Unsupported language (MVP) | Detect → "I can read this, but I currently teach in English — build anyway?" |
| Pure narrative, no concept structure | Mind maps skipped per FR-602; Learn+Quiz still work |
| Duplicate upload | Hash match → reopen or rebuild choice |
| LLM timeout/failure mid-build | Stage retry ×2 → honest error card with "Retry build" (progress kept); spawn stays playable if already streamed |
| Gate failure (verbatim/hallucination) | Regenerate ×2 → verified-claims template → flag; never publish unverified text |
| Offline mid-session | Local save continues; banner "Offline — progress saved locally"; sync on reconnect |
| Low-end device | Auto-suggest Lite preset; 2D Expedition Map fallback if no WebGL2 |
| Popup during movement | Pointer lock released cleanly; keys never stick after close (QA-tested) |

---

## 14. Content Safety, Legal & IP

1. **No Mojang/Microsoft assets.** All textures, sounds, fonts, and UI are original works *inspired by* the voxel genre. Art audit required before any public build.
2. **Name risk:** "E-Minecraft" contains a third-party trademark. Keep it as the internal/project name; **Legal must review the public-facing name before launch** (fallback candidates ready). This PRD uses the requested name throughout.
3. **No verbatim reproduction** of uploaded works anywhere (FR-202) — a deliberate copyright safeguard as well as a pedagogy rule. Figures are schematically redrawn, never pasted.
4. **User content rights:** uploader attests they have the right to use the document; DMCA/takedown process; private-by-default worlds.
5. **Minors & schools:** consent flows, minimal data, FERPA/GDPR alignment (§11.5).
6. **Moderation:** pre-generation scan; disallowed content → friendly refusal; sensitive-but-educational content handled per policy with cautious tone.
7. **AI disclosure** on popups, exports, and Librarian answers.

---

## 15. Analytics & Success Metrics

**North Star:** *Knowledge Units mastered per weekly active learner.*

| Funnel / metric | Target (beta) |
|---|---|
| Upload → successful world | ≥95% |
| World built → first ore broken | ≥85% within first session |
| Popup opened → learned or quiz attempted | ≥70% |
| KUs learned per session | ≥4 median |
| D7 world reopen rate | ≥35% |
| Quiz accuracy lift vs. reading control | +15% relative (study) |
| Guardian pass rate among reachers | ≥60% |

**Guardrails:** verbatim incidents = **0**; hallucination flags <2% of KUs; popup re-open-spam rate <1%; popup dismissal-without-read <30%; build p95 within NFR-02.

**Instrumented events:** `document_uploaded`, `build_stage_completed/failed`, `coverage_report_shown`, `world_entered`, `block_broken_new`, `popup_opened`, `simpler_used`, `mindmap_viewed/skipped`, `quiz_answered`, `ku_state_changed`, `advancement_earned`, `insight_opened`, `gate_unlocked`, `tool_upgraded`, `review_completed`, `guardian_attempted/passed`, `export_used`, `session_end`.

---

## 16. Release Plan & Milestones

| Milestone | Duration | Scope | Exit criteria |
|---|---|---|---|
| **M0 — Spike** | 2 wks | Voxel engine proof (128×128, 60 fps), one hardcoded PDF → manifest → popup | Golden path playable internally; perf floor met |
| **M1 — MVP** | 6 wks | All P0 FRs: upload→pipeline→gates→world→popup→quiz→advancements→Codex→saves; EN only; guest mode | §17 Definition of Done passes on 10 diverse PDFs; 0 gate violations |
| **M2 — Beta** | 4 wks | P1: mind-map Atlas, OCR, Librarian, TTS, touch/Lite, exports, streaks, AR UI; efficacy study | H1/H2 study run; NFRs at p95; crash-free sessions ≥99% |
| **M3 — Launch** | 4 wks | Hardening, legal name clearance, pricing/plans, onboarding polish, marketing site | Store-free web launch; support runbook; analytics dashboards live |
| **Post-launch** | — | P2: teacher dashboards, study parties (multiplayer), more file types (DOCX/PPTX/EPUB), Expedition worlds >256×256 | Per separate PRDs |

**Team assumption:** 2 frontend (1 engine-focused), 2 backend/AI, 1 technical artist (16×16 textures/UI), 1 designer, 1 QA, fractional PM/Legal.

---

## 17. Acceptance Criteria / Definition of Done (MVP)

Golden path, executed on desktop + tablet-width, with zero console errors:

- [ ] Upload a 50-page text PDF → Coverage Report shows 100% substantive sections → spawn playable ≤150 s (p95 test rig).
- [ ] World is ≥100×100; a 150-word PDF still yields ≥100×100 Mini World.
- [ ] Same PDF re-uploaded → identical layout (deterministic seed).
- [ ] Break a new Knowledge Ore → Minecraft-styled popup <150 ms with friendly text, analogy, provenance chip; automated gate shows PASS.
- [ ] Re-break 5 ores of the same learned KU → no additional popups.
- [ ] A concept with <3 relations → popup shows Learn+Quiz only; **no empty map anywhere**.
- [ ] A concept with rich relations → interactive mind map pans/zooms; node click opens its card.
- [ ] "Explain Simpler" produces measurably easier text (grade ≤5) with meaning preserved.
- [ ] Earn an advancement → toast appears → clicking it opens a grounded insight popup.
- [ ] Quiz: correct and wrong paths give feedback, explanations, XP; wrong never deducts.
- [ ] Learn 60% of region 1 → Rune Door dissolves → region 2 enters; Free Roam toggle bypasses gates.
- [ ] 15 KUs → Iron pickaxe auto-upgrade → Insight Crystal breakable → advanced popup.
- [ ] Codex lists all discovered KUs with correct states; search/filter work; reopen restores tab.
- [ ] Refresh mid-session → position, inventory, XP, learned states restored (≤10 s loss).
- [ ] Reach Guardian with Diamond pickaxe → fail path teaches 2 weak KUs → retry → pass path fires fireworks + certificate.
- [ ] Mute toggle silences everything instantly; captions mode shows visual cues.
- [ ] Reduced-motion + readable-font + colorblind patterns verified.
- [ ] No WebGL2 device → 2D Expedition Map completes the same learning loop.
- [ ] 30-minute soak: no leaked listeners/loops, memory stable, autosaves intact.
- [ ] Art audit: zero Mojang assets/sounds/fonts detected.

---

## 18. Risks & Mitigations

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| LLM hallucinates facts | M | H | Grounding gate + claim refs + confidence flags + Guardian excludes low-confidence |
| Verbatim leakage | M | H (legal+product) | Lexical gate, regeneration, template fallback, QA sampling, 0-incident guardrail |
| Trademark conflict on name | H | H | Original assets now; legal name review before launch; fallback names ready |
| Generation cost/latency on huge PDFs | M | M | Stage caching, tiered models, streaming spawn, page caps, cost dashboard |
| Novelty wears off | M | H | Spaced-review beacons, streaks, Guardian goal, world library, cosmetics |
| Mind maps feel forced/ugly | M | M | Strict skip rule, node budgets, radial templates, Atlas polish in M2 |
| Low-end device performance | M | M | Lite preset, DPR cap, baked lighting, 2D fallback |
| Dense/technical PDFs teach poorly | M | H | Simpler levels, Librarian, formula plinths, beta efficacy study feedback loop |
| User uploads infringing content | M | M | Attestation, private-by-default, takedown process, no verbatim output |
| Popup fatigue | L | M | New-type-only rule, dwell control, dismissal analytics guardrail |

---

## 19. Open Questions

1. Public-facing name: keep "E-Minecraft" pending legal, or pre-select a fallback?
2. LLM vendor(s) and zero-retention terms — final selection in M0?
3. Pricing (**Resolved**): Monthly tiers enforced in `emc-core::plans` + `/pricing`: **Free ($0/month, up to 5 PDF uploads)**, **Plus ($3/month, up to 20 PDF uploads — replacing the legacy $5 / 15-upload tier)**, **Pro ($10/month, up to 50 PDF files + explicit admin-managed custom exceptions for selected Pro customers)**, and **Ultra ($20/month, up to 100 PDF files)**. Cost target $0.35/world validated against Gemini 4 Hydrogen (`MEDIUM`).
4. Launch languages: EN-only MVP confirmed; is Arabic P1 a launch blocker for the initial audience?
5. Max pages: is 300 enough for the textbook persona, or do we need Expeditions earlier?
6. Accounts: which OAuth providers at MVP (Google/Apple/Microsoft for schools)?
7. Do teachers need the dashboard (P2) pulled into M3 for a school pilot?
8. Offline-first world caching (IndexedDB manifests) — M2 or post-launch?

---

## 20. Appendices

### 20.1 Glossary

| Term | Meaning |
|---|---|
| **KU (Knowledge Unit)** | One teachable concept: verified friendly text + analogy + quiz + optional mind map + provenance |
| **Concept Graph** | Typed node/edge map of the entire document |
| **World Manifest** | JSON describing regions, blocks, placements, gates — the build contract |
| **Knowledge Ore** | Mineable block bound to a KU |
| **Insight Payload** | The teaching content attached to an advancement |
| **Coverage Gate** | Proof that 100% of substantive sections became KUs |
| **Paraphrase Gate** | Lexical + meaning + faithfulness + style verification (§7.4) |
| **Cozy Mode** | No-punishment gameplay ruleset |
| **Guardian** | Final friendly quiz golem |
| **Codex / Atlas** | Learner's card collection / full mind-map view |

### 20.2 Knowledge Unit — JSON Schema (example instance)

```json
{
  "id": "ku_photosynthesis_light_reactions",
  "document_id": "doc_9f27",
  "node_id": "cn_112",
  "title": "The Light Reactions",
  "page_span": [12, 14],
  "confidence": 0.93,
  "levels": {
    "8": "Inside every leaf, tiny panels called thylakoids catch sunlight. That energy splits water molecules apart, which releases the oxygen you're breathing right now. The captured energy gets packed into two carrier molecules, ATP and NADPH — think of them as charged batteries. Those batteries then power the next stage, the Calvin cycle, where sugar actually gets built. So the light reactions don't make food directly; they make the energy that makes food.",
    "5": "Leaves catch sunlight like tiny solar panels. The sunlight splits water and lets out oxygen. It also charges two little energy batteries called ATP and NADPH. Later, the plant spends those batteries to build sugar.",
    "eli5": "Sunlight hits the leaf. The leaf goes 'zap!' Water splits, oxygen floats out, and two tiny batteries fill up. The plant saves the batteries to cook its sugar later."
  },
  "analogy": "Solar panels charging batteries for a kitchen that cooks later.",
  "example": "The oxygen from a pond plant's bubbles comes from this water-splitting step.",
  "connection_hook": "Follow the batteries: the Calvin Cycle ore is deeper in this forest.",
  "claims": [
    {"text": "Light reactions occur in thylakoid membranes", "page_span": [12, 12]},
    {"text": "Water splitting releases oxygen", "page_span": [13, 13]},
    {"text": "ATP and NADPH power the Calvin cycle", "page_span": [14, 14]}
  ],
  "gate_results": {"lexical": "pass", "meaning_sim": 0.84, "faithfulness": "pass", "reading_grade": 7.6},
  "quiz_ids": ["qz_301", "qz_302"],
  "mindmap_available": true
}
```

### 20.3 World Manifest — condensed example

```json
{
  "world_id": "w_4a11",
  "document_id": "doc_9f27",
  "seed": "9f27c0de",
  "pipeline_version": "1.0.0",
  "size": {"x": 128, "z": 128, "y": 64},
  "theme": "enchanted_forest_science",
  "spawn": {"x": 64, "y": 34, "z": 64, "structure": "library_hub"},
  "coverage": {"sections_total": 42, "covered": 42, "exclusions": []},
  "regions": [
    {
      "id": "r1",
      "name": "Forest of Cells",
      "chapter_ref": "ch_1",
      "biome": "crystal_forest",
      "polygon": [[8,8],[60,8],[60,72],[8,72]],
      "gate": {"type": "rune_door", "requires_learned_pct": 0, "at": [60,40]},
      "landmarks": [{"type": "grove", "heading_ref": "h_1_2", "at": [30,30]}],
      "beacon_plaza": [45, 55]
    }
  ],
  "placements": [
    {"ku_id": "ku_photosynthesis_light_reactions", "block": "knowledge_ore",
     "cluster": [[28,33,14],[29,33,15],[28,34,15],[30,33,14]]},
    {"type": "quiz_chest", "region": "r1", "at": [40, 22]},
    {"type": "guardian_shrine", "at": [118, 118]}
  ],
  "validation": {"min_size_ok": true, "all_kus_placed": true, "all_reachable": true}
}
```

### 20.4 Mind Map — example + skip payloads

```json
{
  "available": true,
  "center": "cn_photosynthesis",
  "nodes": [
    {"id": "cn_photosynthesis", "label": "Photosynthesis", "style": "grass_block"},
    {"id": "cn_light", "label": "Light Reactions", "style": "knowledge_ore"},
    {"id": "cn_calvin", "label": "Calvin Cycle", "style": "knowledge_ore"},
    {"id": "cn_thylakoid", "label": "Thylakoids", "style": "plinth"},
    {"id": "cn_atp", "label": "ATP + NADPH", "style": "crystal"},
    {"id": "cn_oxygen", "label": "Oxygen Out", "style": "sign"},
    {"id": "cn_sugar", "label": "Sugar Built", "style": "sign"}
  ],
  "edges": [
    {"from": "cn_photosynthesis", "to": "cn_light", "label": "stage 1"},
    {"from": "cn_photosynthesis", "to": "cn_calvin", "label": "stage 2"},
    {"from": "cn_light", "to": "cn_thylakoid", "label": "happens in"},
    {"from": "cn_light", "to": "cn_atp", "label": "charges"},
    {"from": "cn_light", "to": "cn_oxygen", "label": "releases"},
    {"from": "cn_atp", "to": "cn_calvin", "label": "powers"},
    {"from": "cn_calvin", "to": "cn_sugar", "label": "builds"}
  ],
  "depth": 3
}
```

```json
{ "available": false, "reason": "fewer_than_3_related_concepts" }
```

### 20.5 Popup Copy — good vs. bad (gate training examples)

**❌ BAD (verbatim violation):**
> "The light-dependent reactions occur in the thylakoid membranes of the chloroplast, where photon energy is converted into chemical energy." *(copied source sentence)*

**✅ GOOD (passes all gates):**
> "Inside every leaf, tiny panels called thylakoids catch sunlight. That energy splits water apart — releasing the oxygen you're breathing right now — and charges two carrier molecules, ATP and NADPH. 💡 Think of it like solar panels charging batteries for a kitchen that cooks later. Those batteries power the next stage, where sugar actually gets built. Follow the batteries: the Calvin Cycle ore is deeper in this forest."

### 20.6 Keyboard Map (default, remappable)

| Key | Action |
|---|---|
| W A S D | Move |
| Mouse | Look (pointer lock) |
| Space / Shift / Ctrl | Jump / Sneak / Sprint |
| LMB (hold) / RMB | Break / Place |
| 1–9 / Wheel | Hotbar select |
| E | Codex (also closes popup) |
| M | Atlas map |
| Tab | Advancements |
| Q | Quick quiz on targeted learned ore |
| Esc | Pause / close popup |

### 20.7 Sample Quiz Item

```json
{
  "id": "qz_301",
  "ku_id": "ku_photosynthesis_light_reactions",
  "question": "What do the light reactions hand over to the Calvin cycle?",
  "options": ["Charged energy carriers (ATP and NADPH)", "Finished sugar", "Carbon dioxide", "Chlorophyll"],
  "correct_index": 0,
  "explanations": [
    "Right — the light stage charges the 'batteries' the sugar-building stage spends.",
    "Sugar is built later, in the Calvin cycle — not here.",
    "CO2 enters the Calvin cycle; the light stage doesn't produce it.",
    "Chlorophyll captures light; it isn't passed on as a product."
  ],
  "claim_refs": [{"page_span": [14, 14]}]
}
```

---

*End of PRD v1.0.0 — E-Minecraft. Mine knowledge. Craft understanding.*