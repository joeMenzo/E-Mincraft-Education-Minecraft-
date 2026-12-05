-- 202612050008_monthly_plans_and_pro_exceptions.sql
-- Migrates subscription plans to monthly tiers (free, plus, pro, ultra)
-- and adds explicit admin-managed custom PDF upload overrides for selected Pro customers.

UPDATE users
SET plan = CASE
    WHEN plan = 'scholar' THEN 'plus'
    WHEN plan = 'teacher' THEN 'pro'
    WHEN plan IN ('free', 'plus', 'pro', 'ultra') THEN plan
    ELSE 'free'
END;

ALTER TABLE users DROP CONSTRAINT IF EXISTS users_plan_check;
ALTER TABLE users
    ADD CONSTRAINT users_plan_check CHECK (plan IN ('free', 'plus', 'pro', 'ultra'));

CREATE TABLE IF NOT EXISTS pro_plan_exceptions (
    user_id                  UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    custom_monthly_pdf_limit INTEGER NOT NULL CHECK (custom_monthly_pdf_limit > 50 AND custom_monthly_pdf_limit <= 10000),
    reason                   TEXT NOT NULL CHECK (length(trim(reason)) >= 4),
    granted_by               TEXT NOT NULL CHECK (length(trim(granted_by)) >= 1),
    granted_at               TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at               TIMESTAMPTZ,
    revoked_at               TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_documents_user_created_at
    ON documents (user_id, created_at DESC);
