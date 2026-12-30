-- A Mail Inbox Run takes a batch of inbox mail and ends in a report (ADR 0074). It only reads and proposes.
-- The Proposal of a mail stays in mail_assist (kind triage); sender and subject are read from Gmail when the report is
-- shown.
CREATE TABLE mail_inbox_runs (
    id             INTEGER PRIMARY KEY,
    origin         TEXT NOT NULL CHECK (origin IN ('schedule', 'user')),
    started_at     INTEGER NOT NULL,
    ended_at       INTEGER,
    outcome        TEXT CHECK (outcome IN ('done', 'stopped', 'refused', 'mailbox_error', 'failed')),
    summary        TEXT,
    -- The inbox held more mails than the listing reaches, so older mail was not read.
    older_not_read INTEGER NOT NULL DEFAULT 0
);

-- One row per mail a run took. mail_id is the primary key: a mail is taken once.
CREATE TABLE mail_inbox_run_mails (
    mail_id   TEXT PRIMARY KEY,
    run_id    INTEGER NOT NULL REFERENCES mail_inbox_runs (id),
    thread_id TEXT NOT NULL,
    position  INTEGER NOT NULL,
    state     TEXT NOT NULL CHECK (state IN ('proposed', 'instructing', 'no_verdict', 'no_proposal')),
    closed_as TEXT CHECK (closed_as IN ('archived', 'kept', 'skipped', 'gone')),
    closed_at INTEGER
);
