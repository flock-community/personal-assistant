-- The files the user sends with a Message (ADR 0044), with their bytes. Personal Data. message_id is NULL from the
-- upload until the Message that names it arrives; position is the order within that Message. text is what the
-- assistant read from a document.
CREATE TABLE attachments (
    id TEXT PRIMARY KEY,
    message_id TEXT REFERENCES messages (id),
    position INTEGER NOT NULL DEFAULT 0,
    name TEXT NOT NULL,
    media_type TEXT NOT NULL,
    size INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('IMAGE', 'VIDEO', 'DOCUMENT', 'FILE')),
    text TEXT,
    bytes BLOB NOT NULL,
    stored_at INTEGER NOT NULL
);

CREATE INDEX attachments_by_message ON attachments (message_id, position);
