-- Matters (ADR 0102): what is stuck on a decision of the user, with the answer. Personal Data. sources, options and
-- answer are JSON.
CREATE TABLE matters (
    id          TEXT PRIMARY KEY,
    title       TEXT NOT NULL,
    context     TEXT NOT NULL,
    sources     TEXT NOT NULL,
    waiting_for TEXT,
    options     TEXT NOT NULL,
    recommended INTEGER,
    reason      TEXT NOT NULL,
    due         TEXT,
    ends        INTEGER,
    state       TEXT NOT NULL CHECK (state IN ('open', 'answered', 'dismissed', 'settled')),
    opened_at   INTEGER NOT NULL,
    closed_at   INTEGER,
    answer      TEXT,
    outcome     TEXT
);

-- What the sweeps saw of each item: since when its content is the same, and as what the model was last shown it.
CREATE TABLE matter_items (
    key     TEXT PRIMARY KEY,
    content TEXT NOT NULL,
    since   INTEGER NOT NULL,
    asked   TEXT,
    muted   INTEGER NOT NULL CHECK (muted IN (0, 1))
);

-- The last sweep only.
CREATE TABLE matter_sweep (
    id      INTEGER PRIMARY KEY CHECK (id = 1),
    at      INTEGER NOT NULL,
    outcome TEXT NOT NULL,
    read    INTEGER NOT NULL,
    raised  INTEGER NOT NULL
);
