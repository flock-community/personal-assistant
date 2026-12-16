-- The local draft an Apply of a Reply Proposal covered (ADR 0083), so Undo all can delete a draft the user did not
-- change. created is 0 when the mail had a draft already. The Reply text itself stays in the mail's triage row.
-- Runs after V42 (PER-185), which rebuilt mail_inbox_run_mails with the closed_as value spam.
CREATE TABLE mail_inbox_run_drafts (
    mail_id    TEXT PRIMARY KEY REFERENCES mail_inbox_run_mails (mail_id),
    body       TEXT NOT NULL,
    created    INTEGER NOT NULL,
    applied_at INTEGER NOT NULL
);
