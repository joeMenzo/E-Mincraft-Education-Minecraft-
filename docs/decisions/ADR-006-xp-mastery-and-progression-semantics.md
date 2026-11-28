# ADR-006: XP Economy, Level Curve, Mastery Clock, and Progression

- **Status:** Accepted
- **Date:** 2026-11-17
- **Related:** PRD §6.8, §8.5, §9.1–9.3, §10.4, §17; FR-402, FR-704, FR-705, FR-803, FR-805; INC-03..06, INC-14..16

## Context

The PRD conflicts on: the "Got it! +25 XP" label vs §9.1 (INC-14), marginal vs cumulative level cost (INC-15), learned vs mastered thresholds (INC-03), Diamond's 30-mastered requirement on small worlds (INC-04, INC-16), single-session testing of the ≥1-day spacing rule (INC-05), and Guardian pass vs Advancement #22 (INC-06).

## Decision

1. **XP awards (server-authoritative, `emc_core::xp`):**

| Event | XP |
|---|---|
| First break, Knowledge Ore | +10 |
| First break, Insight Crystal (needs Iron) | +15 |
| Re-break of known ore (max 5 per KU per session, no popup) | +2 |
| First break of a non-ore block type in a region (micro-card) | +10 |
| "Got it!" on a Discovered KU → Learned | +25 (one-time KU pool) |
| Quiz correct answer | +5 per question |
| First quiz pass on a KU whose pool is unpaid → Learned | remaining pool (≤25) |
| Beacon of Recall review card | +25 |
| Wrong answer | 0 (never negative) |
| Advancements | per catalog (CONTRACTS §7) |

   Each KU has a 25 XP pool (`learned_kus.ku_xp_awarded`). The pool is never paid twice, so the button label is always truthful. Once learned, the button shows "✓ Learned".
2. **Level curve (INC-15):** Same as ERP.html: going from level `n` to `n+1` costs `100·n` XP. Reaching level `L` takes `50·L·(L−1)` total XP. APIs return `total_xp`, `level`, `xp_in_level`, and `xp_for_next_level = 100·level`.
3. **Thresholds (INC-03, INC-04, INC-16)** with `T = total_world_kus`:
   - Rune Door: `learned_or_mastered(prev region) / kus(prev region) ≥ 0.60`, or `free_roam`.
   - Stone: `learned_or_mastered ≥ min(5, ceil(0.2·T))`.
   - Iron: `learned_or_mastered ≥ min(15, ceil(0.5·T))`.
   - Diamond: `mastered ≥ min(30, T)`.
   - Quiz Chest serves `min(5, region items)` questions. The Guardian always serves 10, reusing parallel variants when there are fewer items.
4. **Clock (INC-05):** `trait Clock { fn now_utc(&self) -> DateTime<Utc>; }` in `emc_core::mastery`. Production uses `SystemClock`. Tests use `FixedClock`. When `EMC_ENV != production`, the header `X-Emc-Debug-Clock-Offset-Secs` shifts time. Mastery needs 2 correct answers ≥86,400 s apart.
5. **Guardian vs #22 (INC-06):** Passing (≥8/10) awards #21 "The Guardian's Respect" (+250) and the Certificate (promoted to P0, INC-07). #22 "World Mastered" (+100) fires when `guardian_passed && mastered == T`, checked on both events.

## Consequences

The UI copy, server state machine, and §17 DoD are mutually consistent, and every world (including Mini Worlds) can reach the Guardian.
