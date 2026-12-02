-- PER-151: the failed tries of the summary or the verdict of a mail. cause is a code, never text from the mail or the
-- model. tries counts model and no-room failures; a mailbox failure sets cause and last_failed_at only. After 3 tries
-- the prefetch skips the mail; the sweeper deletes a row with the TTL of its kind. Personal Data.
CREATE TABLE mail_assist_failures (
    mail_id        TEXT NOT NULL,
    kind           TEXT NOT NULL CHECK (kind IN ('summary', 'verdict')),
    tries          INTEGER NOT NULL,
    last_failed_at INTEGER NOT NULL,
    cause          TEXT NOT NULL CHECK (cause IN ('mailbox', 'model', 'no_room')),
    PRIMARY KEY (mail_id, kind)
);
