-- A Disclosure can belong to no Session and no reply (ADR 0049): a Sync sends outside both. SQLite cannot drop NOT NULL,
-- so the table is rebuilt; the rows and their order are kept.
CREATE TABLE disclosures_new (
    id TEXT PRIMARY KEY,
    session_id TEXT REFERENCES sessions (id),
    reply_id TEXT,
    connector TEXT NOT NULL,
    tool TEXT NOT NULL,
    arguments TEXT NOT NULL,
    approval_id TEXT NOT NULL,
    choice TEXT NOT NULL CHECK (choice IN ('ONCE', 'SESSION', 'ALWAYS')),
    disclosed_at INTEGER NOT NULL
);
INSERT INTO disclosures_new (id, session_id, reply_id, connector, tool, arguments, approval_id, choice, disclosed_at)
    SELECT id, session_id, reply_id, connector, tool, arguments, approval_id, choice, disclosed_at
    FROM disclosures ORDER BY rowid;
DROP TABLE disclosures;
ALTER TABLE disclosures_new RENAME TO disclosures;
CREATE INDEX disclosures_approval ON disclosures (approval_id);
