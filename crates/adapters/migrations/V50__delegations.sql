-- Delegations (ADR 0103): the work the user hands to an external agent, with its Brief and what came of it. Personal
-- Data. No foreign key to the Session: one that is gone only means that the result is posted nowhere.
CREATE TABLE delegations (
    id         TEXT PRIMARY KEY,
    session_id TEXT,
    source     TEXT,
    agent      TEXT CHECK (agent IN ('pi', 'claude')),
    folder     TEXT,
    brief      TEXT NOT NULL,
    state      TEXT NOT NULL
        CHECK (state IN ('draft', 'waiting', 'working', 'finished', 'failed', 'stopped', 'interrupted')),
    branch     TEXT,
    changes    TEXT,
    result     TEXT,
    created_at INTEGER NOT NULL,
    started_at INTEGER,
    ended_at   INTEGER
);
