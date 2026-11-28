-- 202611170002_users_and_auth.sql
CREATE TABLE users (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    auth_kind           TEXT NOT NULL CHECK (auth_kind IN ('guest', 'email', 'oauth_google', 'oauth_apple', 'oauth_microsoft')),
    device_fingerprint  TEXT,
    email               TEXT UNIQUE,
    password_argon2     TEXT,
    oauth_subject       TEXT UNIQUE,
    plan                TEXT NOT NULL DEFAULT 'free' CHECK (plan IN ('free', 'scholar', 'teacher')),
    age_bracket         TEXT CHECK (age_bracket IN ('under_13', '13_to_17', 'adult')),
    guardian_consent_at TIMESTAMPTZ,
    settings            JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at          TIMESTAMPTZ,
    purge_after         TIMESTAMPTZ
);
