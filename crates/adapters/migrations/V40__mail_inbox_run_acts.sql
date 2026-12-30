-- The Tasks a user applied from a Mail Inbox Run Report, so Undo all knows what to remove (ADR 0076). A row of a mail
-- can now be closed as 'applied', and a run records whether the user's own mail is the last of the thread. SQLite cannot
-- change a CHECK, so the table is rebuilt.
CREATE TABLE mail_inbox_run_mails_v40 (
    mail_id     TEXT PRIMARY KEY,
    run_id      INTEGER NOT NULL REFERENCES mail_inbox_runs (id),
    thread_id   TEXT NOT NULL,
    position    INTEGER NOT NULL,
    state       TEXT NOT NULL CHECK (state IN ('proposed', 'instructing', 'no_verdict', 'no_proposal')),
    closed_as   TEXT CHECK (closed_as IN ('archived', 'kept', 'skipped', 'applied', 'gone')),
    closed_at   INTEGER,
    waiting_for INTEGER NOT NULL DEFAULT 0
);
INSERT INTO mail_inbox_run_mails_v40 (mail_id, run_id, thread_id, position, state, closed_as, closed_at)
    SELECT mail_id, run_id, thread_id, position, state, closed_as, closed_at FROM mail_inbox_run_mails;
DROP TABLE mail_inbox_run_mails;
ALTER TABLE mail_inbox_run_mails_v40 RENAME TO mail_inbox_run_mails;

-- One row per Task an Apply made. task_id is not a foreign key: the user can delete the Task first.
CREATE TABLE mail_inbox_run_acts (
    id         INTEGER PRIMARY KEY,
    mail_id    TEXT NOT NULL REFERENCES mail_inbox_run_mails (mail_id),
    act        TEXT NOT NULL CHECK (act IN ('task', 'waiting_for')),
    task_id    TEXT NOT NULL,
    applied_at INTEGER NOT NULL
);
CREATE INDEX mail_inbox_run_acts_mail ON mail_inbox_run_acts (mail_id);
