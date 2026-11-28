-- 202611170003_documents_and_coverage.sql
CREATE TABLE documents (
    id                  TEXT PRIMARY KEY,
    user_id             UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title               TEXT NOT NULL,
    sha256_hex          CHAR(64) NOT NULL,
    blake3_seed_u32     BIGINT NOT NULL,
    byte_size           BIGINT NOT NULL CHECK (byte_size <= 52428800),
    page_count          INTEGER NOT NULL CHECK (page_count BETWEEN 1 AND 300),
    word_count          INTEGER NOT NULL DEFAULT 0,
    mini_world          BOOLEAN NOT NULL DEFAULT FALSE,
    language            TEXT NOT NULL DEFAULT 'en',
    status              TEXT NOT NULL CHECK (status IN ('uploaded', 'extracting', 'awaiting_lang_confirm', 'building_spawn', 'streaming_regions', 'ready', 'failed', 'deleted')),
    storage_key         TEXT,
    encryption_nonce    BYTEA,
    keep_source         BOOLEAN NOT NULL DEFAULT TRUE,
    rights_attested_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    moderation_verdict  TEXT NOT NULL DEFAULT 'pass' CHECK (moderation_verdict IN ('pass', 'cautious_educational', 'blocked')),
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at          TIMESTAMPTZ,
    purge_after         TIMESTAMPTZ
);
CREATE INDEX idx_documents_user_hash ON documents(user_id, sha256_hex) WHERE deleted_at IS NULL;

CREATE TABLE document_sections (
    id                  TEXT PRIMARY KEY,
    document_id         TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    chapter_ref         TEXT NOT NULL,
    heading_ref         TEXT NOT NULL,
    heading_title       TEXT,
    page_start          INTEGER NOT NULL,
    page_end            INTEGER NOT NULL,
    word_count          INTEGER NOT NULL,
    is_substantive      BOOLEAN NOT NULL,
    exclusion_reason    TEXT CHECK (exclusion_reason IN ('cover_or_title_page', 'blank_page', 'bibliography_or_references', 'table_of_contents')),
    cleaned_text        TEXT NOT NULL,
    embedding           vector(384)
);
CREATE INDEX idx_doc_sections_doc ON document_sections(document_id);
CREATE INDEX idx_doc_sections_vec ON document_sections USING hnsw (embedding vector_ip_ops);

CREATE TABLE coverage_reports (
    document_id         TEXT PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
    pages_total         INTEGER NOT NULL,
    sections_total      INTEGER NOT NULL,
    covered             INTEGER NOT NULL,
    exclusions          JSONB NOT NULL DEFAULT '[]'::jsonb,
    banner_text         TEXT NOT NULL,
    verified_at         TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT chk_full_coverage CHECK (covered = sections_total)
);
