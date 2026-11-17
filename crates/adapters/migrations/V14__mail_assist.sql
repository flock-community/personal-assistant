-- What the assistant stored about the user's mail (ADR 0038): one row per mail and kind. Personal Data.
CREATE TABLE mail_assist (
    mail_id    TEXT NOT NULL,
    thread_id  TEXT NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('summary', 'verdict', 'draft')),
    body       TEXT NOT NULL,
    model      TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (mail_id, kind)
);
CREATE INDEX mail_assist_by_age ON mail_assist (kind, updated_at);

-- When the sweeper and the prefetch last ran, so a restart inside the gate does not run them again.
CREATE TABLE mail_assist_runs (
    task   TEXT PRIMARY KEY CHECK (task IN ('sweep', 'prefetch')),
    ran_at INTEGER NOT NULL
);
