-- A completion or a reopening of a Linked Task or a linked Subtask that the user made here and the Sync has not sent
-- (ADR 0049), stored in the same transaction as the change to the item. One row per item: a later opposite change
-- replaces it. write_key is made once and sent on every retry. done: 1 completes at the Connector, 0 reopens.
-- made_by: who made it; the Sync sends only 'user'. Rows are sent oldest first (rowid). Personal Data.
-- attempts: sends started; at 3 the Sync leaves the change unsent. tried_key, tried_done: the key and done value of the
-- last send started for the item, carried to the row that replaces this one so a repeated value reuses the key.
CREATE TABLE pending_changes (
    write_key   TEXT PRIMARY KEY,
    connector   TEXT NOT NULL,
    external_id TEXT NOT NULL,
    done        INTEGER NOT NULL CHECK (done IN (0, 1)),
    made_by     TEXT NOT NULL CHECK (made_by IN ('user', 'model')),
    made_at     INTEGER NOT NULL,
    attempts    INTEGER NOT NULL DEFAULT 0,
    tried_key   TEXT,
    tried_done  INTEGER
);
CREATE UNIQUE INDEX pending_changes_item ON pending_changes (connector, external_id);

-- What the connect answer covered: the version of the dialog text, and the id of the answer, which a Disclosure names as
-- its Approval. NULL for an answer given before they were kept, which covers no send.
ALTER TABLE extension_settings ADD COLUMN consent_version INTEGER;
ALTER TABLE extension_settings ADD COLUMN approval_id TEXT;
