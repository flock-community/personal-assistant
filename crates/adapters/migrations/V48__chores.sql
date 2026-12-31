-- Chores (ADR 0100): each question the user asked to look into, and its steps. Personal Data. accounts holds the ids of
-- the mail accounts the user ticked, separated by spaces. A step is saved before it starts and again when it ends.
-- place, target, title, sender and day say what a search or a read is about; outcome is what came out of it, as JSON.
CREATE TABLE chores (
    id          TEXT PRIMARY KEY,
    session_id  TEXT NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
    reply_id    TEXT NOT NULL,
    approval_id TEXT NOT NULL,
    question    TEXT NOT NULL,
    notes       INTEGER NOT NULL CHECK (notes IN (0, 1)),
    accounts    TEXT NOT NULL,
    state       TEXT NOT NULL
        CHECK (state IN ('waiting', 'working', 'finished', 'stopped', 'limit', 'failed')),
    worked_ms   INTEGER NOT NULL,
    created_at  INTEGER NOT NULL,
    ended_at    INTEGER
);

CREATE TABLE chore_steps (
    chore_id TEXT NOT NULL REFERENCES chores (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    kind     TEXT NOT NULL
        CHECK (kind IN ('choose', 'search', 'read', 'look_again', 'points', 'summary')),
    place    TEXT,
    target   TEXT,
    title    TEXT,
    sender   TEXT,
    day      TEXT,
    state    TEXT NOT NULL CHECK (state IN ('open', 'done', 'failed', 'left')),
    tries    INTEGER NOT NULL,
    outcome  TEXT NOT NULL,
    PRIMARY KEY (chore_id, position)
);
