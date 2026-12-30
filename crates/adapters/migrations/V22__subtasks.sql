-- A Subtask belongs to one Task and is ordered among that Task's Subtasks: position is 0, 1, 2 and so on per task_id. It
-- has no place in the global rank of tasks.
CREATE TABLE subtasks (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES tasks (id),
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    done INTEGER NOT NULL DEFAULT 0,
    due TEXT,
    position INTEGER NOT NULL
);

CREATE INDEX subtasks_task ON subtasks (task_id, position);
