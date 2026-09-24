CREATE TABLE IF NOT EXISTS facts (
    id TEXT PRIMARY KEY,
    statement TEXT NOT NULL,
    subject_type TEXT NOT NULL,
    subject_id TEXT,
    provenance TEXT NOT NULL,
    valid_from INTEGER NOT NULL,
    valid_to INTEGER,
    embedding BLOB NOT NULL,
    CHECK ((subject_type = 'USER') = (subject_id IS NULL)),
    -- Threat model requirement 12: no inferred fact about anyone but the user.
    CHECK (provenance <> 'INFERRED' OR subject_type = 'USER')
);

CREATE VIRTUAL TABLE IF NOT EXISTS facts_fts USING fts5(id UNINDEXED, statement);

INSERT INTO facts_fts(facts_fts, rank) VALUES('secure-delete', 1);
