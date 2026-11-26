-- Who asked for each mail_assist row (PER-152): the prefetch or the user. NULL for a row stored before this column.
ALTER TABLE mail_assist ADD COLUMN origin TEXT CHECK (origin IN ('prefetch', 'user'));

-- One row per run of the sweeper or the prefetch: counts and times only, no mail id, subject or sender. Trimmed to
-- the newest 500 on each write. Personal Data. mail_assist_runs stays the gate for when a task is due.
CREATE TABLE mail_assist_run_log (
    id         INTEGER PRIMARY KEY,
    task       TEXT NOT NULL CHECK (task IN ('sweep', 'prefetch')),
    started_at INTEGER NOT NULL,
    ended_at   INTEGER NOT NULL,
    outcome    TEXT NOT NULL CHECK (outcome IN ('done', 'stopped', 'refused', 'mailbox_error', 'failed')),
    handled    INTEGER NOT NULL,
    skipped    INTEGER NOT NULL,
    deleted    INTEGER NOT NULL,
    blanked    INTEGER NOT NULL
);
CREATE INDEX mail_assist_run_log_by_start ON mail_assist_run_log (started_at);
