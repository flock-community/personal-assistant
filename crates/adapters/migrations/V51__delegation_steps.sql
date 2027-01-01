-- What an agent did during a Delegation (ADR 0103), in order: what it said and which tools it used. Personal Data.
CREATE TABLE delegation_steps (
    delegation_id TEXT NOT NULL,
    at            INTEGER NOT NULL,
    kind          TEXT NOT NULL CHECK (kind IN ('said', 'did')),
    text          TEXT NOT NULL
);
CREATE INDEX delegation_steps_by_delegation ON delegation_steps (delegation_id);
