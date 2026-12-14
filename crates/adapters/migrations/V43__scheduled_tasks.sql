-- Scheduled Tasks (ADR 0080): the tasks the user wrote and their runs. Personal Data. query is the Gmail query of a
-- mail trigger; scope holds the Connectors outside the Custody Boundary the task may read, separated by spaces.
CREATE TABLE scheduled_tasks (
    id            TEXT PRIMARY KEY,
    prompt        TEXT NOT NULL,
    trigger       TEXT NOT NULL
        CHECK (trigger IN ('once', 'hourly', 'daily', 'weekly', 'mail', 'developments')),
    query         TEXT,
    wait_for_idle INTEGER NOT NULL CHECK (wait_for_idle IN (0, 1)),
    scope         TEXT NOT NULL,
    enabled       INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    next_at       INTEGER,
    mark          TEXT,
    attempts      INTEGER NOT NULL,
    created_at    INTEGER NOT NULL
);

CREATE TABLE task_runs (
    id          TEXT PRIMARY KEY,
    task_id     TEXT NOT NULL REFERENCES scheduled_tasks (id) ON DELETE CASCADE,
    started_at  INTEGER NOT NULL,
    ended_at    INTEGER NOT NULL,
    outcome     TEXT NOT NULL
        CHECK (outcome IN ('briefed', 'nothing', 'unchanged', 'yielded', 'expired', 'failed')),
    session_id  TEXT,
    model       TEXT
);
CREATE INDEX task_runs_by_start ON task_runs (started_at);
