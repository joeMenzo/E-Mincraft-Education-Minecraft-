-- 202611170006_gameplay_progress_and_mastery.sql
CREATE TABLE player_progress (
    user_id                     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    world_id                    TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
    revision                    BIGINT NOT NULL DEFAULT 1,
    position                    REAL[3] NOT NULL DEFAULT '{64.0, 34.0, 64.0}',
    yaw_pitch                   REAL[2] NOT NULL DEFAULT '{0.0, 0.0}',
    hotbar                      JSONB NOT NULL DEFAULT '["wooden_pickaxe",null,null,null,null,null,"codex_book","compass",null]'::jsonb,
    placed_blocks               JSONB NOT NULL DEFAULT '[]'::jsonb,
    tool_tier                   TEXT NOT NULL DEFAULT 'wooden' CHECK (tool_tier IN ('wooden', 'stone', 'iron', 'diamond')),
    total_xp                    INTEGER NOT NULL DEFAULT 0 CHECK (total_xp >= 0),
    level                       INTEGER NOT NULL DEFAULT 1 CHECK (level >= 1),
    xp_in_level                 INTEGER NOT NULL DEFAULT 0 CHECK (xp_in_level >= 0),
    simpler_used_count          INTEGER NOT NULL DEFAULT 0,
    mindmaps_viewed_count       INTEGER NOT NULL DEFAULT 0,
    consecutive_quiz_correct    INTEGER NOT NULL DEFAULT 0,
    total_blocks_broken         INTEGER NOT NULL DEFAULT 0,
    insight_crystals_broken     INTEGER NOT NULL DEFAULT 0,
    beacons_placed              INTEGER NOT NULL DEFAULT 0,
    guardian_passed             BOOLEAN NOT NULL DEFAULT FALSE,
    free_roam                   BOOLEAN NOT NULL DEFAULT FALSE,
    unlocked_regions            JSONB NOT NULL DEFAULT '["r1"]'::jsonb,
    visited_regions             JSONB NOT NULL DEFAULT '["r1"]'::jsonb,
    taught_block_types          JSONB NOT NULL DEFAULT '{}'::jsonb,
    processed_event_ids         JSONB NOT NULL DEFAULT '[]'::jsonb,
    settings                    JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at                  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, world_id)
);

CREATE TABLE learned_kus (
    user_id             UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    world_id            TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
    ku_id               TEXT NOT NULL REFERENCES knowledge_units(id) ON DELETE CASCADE,
    state               TEXT NOT NULL CHECK (state IN ('discovered', 'learned', 'mastered')),
    ku_xp_awarded       SMALLINT NOT NULL DEFAULT 0 CHECK (ku_xp_awarded BETWEEN 0 AND 25),
    rebreak_count       SMALLINT NOT NULL DEFAULT 0,
    had_missed_quiz     BOOLEAN NOT NULL DEFAULT FALSE,
    last_active_tab     TEXT NOT NULL DEFAULT 'learn' CHECK (last_active_tab IN ('learn', 'mindmap', 'quiz')),
    discovered_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    learned_at          TIMESTAMPTZ,
    mastered_at         TIMESTAMPTZ,
    mastery_schedule    JSONB NOT NULL DEFAULT '{"correct_streak":0,"easiness_factor":2.5,"interval_days":0.0,"last_correct_at":null,"next_review_due_at":null}'::jsonb,
    PRIMARY KEY (user_id, world_id, ku_id)
);

CREATE TABLE advancements_earned (
    user_id             UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    world_id            TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
    advancement_id      SMALLINT NOT NULL CHECK (advancement_id BETWEEN 1 AND 22),
    earned_at           TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    insight_ku_ref      TEXT REFERENCES knowledge_units(id) ON DELETE SET NULL,
    insight_text        TEXT NOT NULL,
    PRIMARY KEY (user_id, world_id, advancement_id)
);

CREATE TABLE quiz_items (
    id                  TEXT PRIMARY KEY,
    ku_id               TEXT NOT NULL REFERENCES knowledge_units(id) ON DELETE CASCADE,
    difficulty_mode     TEXT NOT NULL DEFAULT 'scholar' CHECK (difficulty_mode IN ('apprentice', 'scholar', 'expert')),
    payload             JSONB NOT NULL
);

CREATE TABLE quiz_attempts (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id             UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    world_id            TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
    quiz_id             TEXT NOT NULL,
    ku_id               TEXT REFERENCES knowledge_units(id) ON DELETE CASCADE,
    attempt_nonce       UUID NOT NULL UNIQUE,
    answers             JSONB NOT NULL,
    score_pct           SMALLINT NOT NULL CHECK (score_pct BETWEEN 0 AND 100),
    xp_awarded          SMALLINT NOT NULL DEFAULT 0,
    feedback            JSONB NOT NULL,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
