-- Rounds (ADR 0040): the background passes that ran, and what they suggested. Personal Data.
CREATE TABLE rounds (
    id          TEXT PRIMARY KEY,
    started_at  INTEGER NOT NULL,
    ended_at    INTEGER NOT NULL,
    outcome     TEXT NOT NULL
        CHECK (outcome IN ('suggested', 'nothing', 'unchanged', 'yielded', 'expired', 'failed')),
    notes       INTEGER NOT NULL,
    tasks       INTEGER NOT NULL,
    suggestions INTEGER NOT NULL,
    model       TEXT
);
CREATE INDEX rounds_by_start ON rounds (started_at);

-- refs is a JSON array of {kind, path, text}: what the Suggestion rests on.
CREATE TABLE suggestions (
    id           TEXT PRIMARY KEY,
    round_id     TEXT NOT NULL,
    created_at   INTEGER NOT NULL,
    kind         TEXT NOT NULL CHECK (kind IN ('next_step', 'reply', 'prepare', 'unblock', 'focus')),
    title        TEXT NOT NULL,
    body         TEXT NOT NULL,
    rationale    TEXT NOT NULL,
    refs         TEXT NOT NULL,
    status       TEXT NOT NULL CHECK (status IN ('open', 'accepted', 'dismissed', 'snoozed')),
    status_at    INTEGER,
    feedback     TEXT,
    snooze_until INTEGER
);
CREATE INDEX suggestions_by_status ON suggestions (status, created_at);

-- For each source, the point up to which a Round has read it.
CREATE TABLE round_watermarks (
    source     TEXT PRIMARY KEY,
    value      INTEGER NOT NULL
);
