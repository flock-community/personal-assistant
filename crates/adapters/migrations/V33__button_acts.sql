-- ADR 0066: a standing Approval is given to the model or to a button in the Mail tab, and one never covers the other.
-- Every grant made before this is a model grant. The unique index includes the origin.
ALTER TABLE standing_approvals ADD COLUMN origin TEXT NOT NULL DEFAULT 'model' CHECK (origin IN ('model', 'button'));
DROP INDEX standing_approvals_scope;
CREATE UNIQUE INDEX standing_approvals_scope ON standing_approvals (connector, tool, COALESCE(session_id, ''), origin);

-- The one-action proposal of a mail is stored as kind 'triage'. SQLite cannot change a CHECK, so the table is rebuilt
-- with every column V32 left it with, in the same order, and the rows and their order are kept.
CREATE TABLE mail_assist_new (
    mail_id    TEXT NOT NULL,
    thread_id  TEXT NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('summary', 'verdict', 'draft', 'triage')),
    body       TEXT NOT NULL,
    model      TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    origin     TEXT CHECK (origin IN ('prefetch', 'user')),
    PRIMARY KEY (mail_id, kind)
);
INSERT INTO mail_assist_new (mail_id, thread_id, kind, body, model, created_at, updated_at, origin)
    SELECT mail_id, thread_id, kind, body, model, created_at, updated_at, origin FROM mail_assist ORDER BY rowid;
DROP TABLE mail_assist;
ALTER TABLE mail_assist_new RENAME TO mail_assist;
CREATE INDEX mail_assist_by_age ON mail_assist (kind, updated_at);
