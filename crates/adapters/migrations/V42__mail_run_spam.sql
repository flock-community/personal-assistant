-- ADR 0078: the user can report a mail of a Mail Inbox Run as spam, and the row stays in the report as closed as 'spam'.
-- SQLite cannot change a CHECK, so the table is rebuilt with every column V40 left it with, in the same order, and the
-- rows and their order are kept, 'applied' rows and `waiting_for` included.
-- mail_inbox_run_acts has a foreign key to this table, and migrations run with foreign keys on, so dropping the table
-- while that table holds rows is a violation. Its rows are moved aside, and put back with their ids once the new
-- table has the name.
CREATE TEMP TABLE mail_inbox_run_acts_aside AS SELECT * FROM mail_inbox_run_acts;
DELETE FROM mail_inbox_run_acts;

CREATE TABLE mail_inbox_run_mails_v41 (
    mail_id     TEXT PRIMARY KEY,
    run_id      INTEGER NOT NULL REFERENCES mail_inbox_runs (id),
    thread_id   TEXT NOT NULL,
    position    INTEGER NOT NULL,
    state       TEXT NOT NULL CHECK (state IN ('proposed', 'instructing', 'no_verdict', 'no_proposal')),
    closed_as   TEXT CHECK (closed_as IN ('archived', 'kept', 'skipped', 'applied', 'spam', 'gone')),
    closed_at   INTEGER,
    waiting_for INTEGER NOT NULL DEFAULT 0
);
INSERT INTO mail_inbox_run_mails_v41 (mail_id, run_id, thread_id, position, state, closed_as, closed_at, waiting_for)
    SELECT mail_id, run_id, thread_id, position, state, closed_as, closed_at, waiting_for
    FROM mail_inbox_run_mails ORDER BY rowid;
DROP TABLE mail_inbox_run_mails;
ALTER TABLE mail_inbox_run_mails_v41 RENAME TO mail_inbox_run_mails;

INSERT INTO mail_inbox_run_acts (id, mail_id, act, task_id, applied_at)
    SELECT id, mail_id, act, task_id, applied_at FROM mail_inbox_run_acts_aside ORDER BY id;
DROP TABLE mail_inbox_run_acts_aside;
