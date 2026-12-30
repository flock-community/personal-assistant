-- The Inform a user applied from a Mail Inbox Run Report, so Undo all knows what to take out of the Vault note (ADR 0081).
-- `written` is mail text: the exact text put into the note, which Erase Everything deletes with the rest.
-- One row for each mail. `created` is 1 when Inform made the note.
CREATE TABLE mail_inbox_run_informs (
    mail_id    TEXT PRIMARY KEY REFERENCES mail_inbox_run_mails (mail_id),
    note       TEXT NOT NULL,
    written    TEXT NOT NULL,
    created    INTEGER NOT NULL,
    applied_at INTEGER NOT NULL
);
