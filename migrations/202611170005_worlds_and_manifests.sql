-- 202611170005_worlds_and_manifests.sql
CREATE TABLE worlds (
    id                  TEXT PRIMARY KEY,
    document_id         TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    user_id             UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title               TEXT NOT NULL,
    seed_hex            CHAR(8) NOT NULL,
    decoration_nonce    INTEGER NOT NULL DEFAULT 0,
    size_x              INTEGER NOT NULL CHECK (size_x BETWEEN 100 AND 256),
    size_z              INTEGER NOT NULL CHECK (size_z BETWEEN 100 AND 256),
    size_y              INTEGER NOT NULL DEFAULT 64 CHECK (size_y = 64),
    theme               TEXT NOT NULL,
    manifest_key        TEXT NOT NULL,
    manifest_json       JSONB NOT NULL,
    pipeline_version    TEXT NOT NULL DEFAULT '1.0.0',
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_played_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at          TIMESTAMPTZ,
    purge_after         TIMESTAMPTZ
);

CREATE TABLE pipeline_stage_cache (
    pdf_sha256          CHAR(64) NOT NULL,
    pipeline_version    TEXT NOT NULL,
    stage_name          TEXT NOT NULL,
    partition_key       TEXT NOT NULL,
    payload_json        JSONB NOT NULL,
    cost_microdollars   BIGINT NOT NULL DEFAULT 0,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (pdf_sha256, pipeline_version, stage_name, partition_key)
);
