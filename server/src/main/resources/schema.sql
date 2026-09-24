CREATE TABLE IF NOT EXISTS threads (
    id TEXT PRIMARY KEY,
    -- Unique so that two batches that name the same new Thread at once share it.
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);

CREATE TABLE IF NOT EXISTS facts (
    id TEXT PRIMARY KEY,
    statement TEXT NOT NULL,
    subject_type TEXT NOT NULL,
    subject_id TEXT,
    provenance TEXT NOT NULL,
    valid_from INTEGER NOT NULL,
    valid_to INTEGER,
    thread_id TEXT REFERENCES threads (id),
    message_id TEXT NOT NULL,
    embedding BLOB,
    CHECK ((subject_type = 'USER') = (subject_id IS NULL)),
    -- Threat model requirement 10: no inferred fact about anyone but the user.
    CHECK (provenance <> 'INFERRED' OR subject_type = 'USER')
);

CREATE INDEX IF NOT EXISTS facts_thread ON facts (thread_id, valid_to);
CREATE INDEX IF NOT EXISTS facts_message ON facts (message_id);

CREATE VIRTUAL TABLE IF NOT EXISTS facts_fts USING fts5(id UNINDEXED, statement);

INSERT INTO facts_fts(facts_fts, rank) VALUES('secure-delete', 1);
