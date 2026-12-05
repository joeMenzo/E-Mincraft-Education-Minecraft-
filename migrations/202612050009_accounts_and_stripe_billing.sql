-- 202612050009_accounts_and_stripe_billing.sql
-- Adds account display names, session invalidation versioning, hashed password reset tokens,
-- and Stripe subscription lifecycle tracking.

ALTER TABLE users
    ADD COLUMN IF NOT EXISTS display_name TEXT,
    ADD COLUMN IF NOT EXISTS session_version BIGINT NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS password_reset_tokens (
    token_sha256 TEXT PRIMARY KEY,
    user_id      UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    email        TEXT NOT NULL,
    expires_at   TIMESTAMPTZ NOT NULL,
    used_at      TIMESTAMPTZ,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_password_reset_tokens_user_id
    ON password_reset_tokens (user_id, expires_at DESC);

CREATE TABLE IF NOT EXISTS user_subscriptions (
    user_id                UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    provider               TEXT NOT NULL DEFAULT 'stripe',
    status                 TEXT NOT NULL DEFAULT 'free'
                           CHECK (status IN ('free', 'pending_checkout', 'active', 'past_due', 'canceling', 'canceled', 'incomplete')),
    stripe_customer_id     TEXT UNIQUE,
    stripe_subscription_id TEXT UNIQUE,
    last_checkout_session  TEXT,
    pending_checkout_plan  TEXT CHECK (pending_checkout_plan IN ('plus', 'pro', 'ultra')),
    cancel_at_period_end   BOOLEAN NOT NULL DEFAULT FALSE,
    current_period_end     TIMESTAMPTZ,
    last_payment_error     TEXT,
    updated_at             TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS processed_stripe_events (
    event_id     TEXT PRIMARY KEY,
    event_type   TEXT NOT NULL,
    processed_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
