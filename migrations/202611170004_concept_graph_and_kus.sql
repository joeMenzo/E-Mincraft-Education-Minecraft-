-- 202611170004_concept_graph_and_kus.sql
CREATE TABLE concept_nodes (
    id                  TEXT PRIMARY KEY,
    document_id         TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    section_id          TEXT NOT NULL REFERENCES document_sections(id) ON DELETE CASCADE,
    label               TEXT NOT NULL,
    node_type           TEXT NOT NULL CHECK (node_type IN ('concept', 'term', 'process', 'formula', 'figure', 'example')),
    page_span           INT4RANGE NOT NULL,
    confidence          REAL NOT NULL CHECK (confidence BETWEEN 0.0 AND 1.0)
);

CREATE TABLE concept_edges (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    document_id         TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    from_node_id        TEXT NOT NULL REFERENCES concept_nodes(id) ON DELETE CASCADE,
    to_node_id          TEXT NOT NULL REFERENCES concept_nodes(id) ON DELETE CASCADE,
    edge_type           TEXT NOT NULL CHECK (edge_type IN ('is_a', 'part_of', 'causes', 'depends_on', 'contrasts', 'sequence')),
    label               TEXT NOT NULL,
    confidence          REAL NOT NULL DEFAULT 1.0
);

CREATE TABLE knowledge_units (
    id                      TEXT PRIMARY KEY,
    document_id             TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    node_id                 TEXT NOT NULL REFERENCES concept_nodes(id) ON DELETE CASCADE,
    region_id               TEXT NOT NULL,
    title                   TEXT NOT NULL,
    page_start              INTEGER NOT NULL,
    page_end                INTEGER NOT NULL,
    is_advanced             BOOLEAN NOT NULL DEFAULT FALSE,
    body_levels             JSONB NOT NULL,
    analogy                 TEXT NOT NULL,
    example                 TEXT NOT NULL,
    connection_hook         TEXT NOT NULL,
    connection_target_ku_id TEXT,
    claims                  JSONB NOT NULL,
    confidence              REAL NOT NULL CHECK (confidence BETWEEN 0.0 AND 1.0),
    gate_results            JSONB NOT NULL,
    mindmap_available       BOOLEAN NOT NULL DEFAULT FALSE,
    created_at              TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_kus_doc_region ON knowledge_units(document_id, region_id);

CREATE TABLE gate_results (
    id                      UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ku_id                   TEXT NOT NULL REFERENCES knowledge_units(id) ON DELETE CASCADE,
    reading_level           TEXT NOT NULL CHECK (reading_level IN ('8', '5', 'eli5')),
    attempt_number          SMALLINT NOT NULL,
    lexical_verdict         TEXT NOT NULL CHECK (lexical_verdict IN ('pass', 'fail')),
    longest_common_run      SMALLINT NOT NULL,
    shared_8grams           SMALLINT NOT NULL,
    meaning_sim             REAL NOT NULL,
    faithfulness_verdict    TEXT NOT NULL CHECK (faithfulness_verdict IN ('pass', 'fail')),
    unsupported_claims      JSONB NOT NULL DEFAULT '[]'::jsonb,
    reading_grade           REAL NOT NULL,
    word_count              SMALLINT NOT NULL,
    used_template_fallback  BOOLEAN NOT NULL DEFAULT FALSE,
    qa_flagged              BOOLEAN NOT NULL DEFAULT FALSE,
    evaluated_at            TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE mindmaps (
    ku_id               TEXT PRIMARY KEY REFERENCES knowledge_units(id) ON DELETE CASCADE,
    available           BOOLEAN NOT NULL,
    skip_reason         TEXT CHECK (skip_reason IN ('fewer_than_3_related_concepts', 'purely_linear_content', 'single_isolated_fact', 'low_extraction_confidence')),
    graph_json          JSONB
);
