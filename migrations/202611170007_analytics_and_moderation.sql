-- 202611170007_analytics_and_moderation.sql
CREATE TABLE analytics_events (
    id                  BIGSERIAL PRIMARY KEY,
    event_name          TEXT NOT NULL,
    user_id             UUID REFERENCES users(id) ON DELETE SET NULL,
    world_id            TEXT,
    document_id         TEXT,
    properties          JSONB NOT NULL DEFAULT '{}'::jsonb,
    occurred_at         TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_analytics_name_time ON analytics_events(event_name, occurred_at);
