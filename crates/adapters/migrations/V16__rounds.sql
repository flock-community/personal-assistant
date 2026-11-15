-- Rounds (ADR 0040): the background passes that ran, and the Latest developments they wrote. Personal Data.
CREATE TABLE rounds (
    id          TEXT PRIMARY KEY,
    started_at  INTEGER NOT NULL,
    ended_at    INTEGER NOT NULL,
    outcome     TEXT NOT NULL
        CHECK (outcome IN ('briefed', 'nothing', 'unchanged', 'yielded', 'expired', 'failed')),
    notes       INTEGER NOT NULL,
    tasks       INTEGER NOT NULL,
    events      INTEGER NOT NULL,
    mails       INTEGER NOT NULL,
    model       TEXT
);
CREATE INDEX rounds_by_start ON rounds (started_at);

-- For each source, the point up to which a Round has read it.
CREATE TABLE round_watermarks (
    source     TEXT PRIMARY KEY,
    value      INTEGER NOT NULL
);

-- The newest row is the current Latest developments; older rows are kept, up to a cap, for the Audit Export.
-- fingerprint names what the brief was written from; from_mail is 1 when it was written from mail.
CREATE TABLE round_briefs (
    round_id    TEXT PRIMARY KEY,
    written_at  INTEGER NOT NULL,
    text        TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    from_mail   INTEGER NOT NULL CHECK (from_mail IN (0, 1)),
    model       TEXT
);
CREATE INDEX round_briefs_by_time ON round_briefs (written_at);
