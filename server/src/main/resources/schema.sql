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
    -- Threat model requirement 10: no inferred fact about anyone but the user.
    CHECK (provenance <> 'INFERRED' OR subject_type = 'USER')
);

CREATE VIRTUAL TABLE IF NOT EXISTS facts_fts USING fts5(id UNINDEXED, statement);

INSERT INTO facts_fts(facts_fts, rank) VALUES('secure-delete', 1);

CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY,
    opened_at INTEGER NOT NULL,
    client_group_ref TEXT UNIQUE
);

-- The rowid keeps the order in which messages were appended.
CREATE TABLE IF NOT EXISTS messages (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions (id),
    role TEXT NOT NULL CHECK (role IN ('USER', 'ASSISTANT')),
    authored_at INTEGER NOT NULL,
    text TEXT NOT NULL,
    -- Space-separated ids of the user messages an assistant message answers. NULL for a user message.
    answers TEXT,
    CHECK ((role = 'ASSISTANT') = (answers IS NOT NULL))
);

CREATE INDEX IF NOT EXISTS messages_session_id ON messages (session_id);
