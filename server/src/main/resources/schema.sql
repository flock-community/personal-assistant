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
    -- The durable part of the model of the user that Context Assembly selects by part: PREFERENCE, or NULL.
    part TEXT,
    CHECK ((subject_type = 'USER') = (subject_id IS NULL)),
    -- Threat model requirement 10: no inferred fact about anyone but the user.
    CHECK (provenance <> 'INFERRED' OR subject_type = 'USER')
);

CREATE INDEX IF NOT EXISTS facts_thread ON facts (thread_id, valid_to);
CREATE INDEX IF NOT EXISTS facts_message ON facts (message_id);

CREATE VIRTUAL TABLE IF NOT EXISTS facts_fts USING fts5(id UNINDEXED, statement);

INSERT INTO facts_fts(facts_fts, rank) VALUES('secure-delete', 1);

CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY,
    opened_at INTEGER NOT NULL,
    client_group_ref TEXT UNIQUE,
    thread_id TEXT REFERENCES threads (id),
    -- What the user wants now, as the last extraction pass stated it (ADR 0012 session state).
    intent TEXT,
    closed_at INTEGER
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
    -- Space-separated ids of the Facts an assistant message was given. NULL for a user message.
    recalled TEXT,
    CHECK ((role = 'ASSISTANT') = (recalled IS NOT NULL)),
    CHECK ((role = 'ASSISTANT') = (answers IS NOT NULL))
);

CREATE INDEX IF NOT EXISTS messages_session_id ON messages (session_id);

-- Replies whose Extraction has not run (ADR 0015, Restart). Written with the reply, deleted with the Extraction's writes.
CREATE TABLE IF NOT EXISTS pending_extractions (
    reply_id TEXT PRIMARY KEY REFERENCES messages (id)
);
