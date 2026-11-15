-- The user's Projects and the Tasks in them. position is the place in the order of priority, 0 first: among all
-- Projects, or among all Tasks of every Project (one global rank). A move rewrites every position of that list in one
-- transaction, so position is not unique while it runs.
CREATE TABLE projects (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    position INTEGER NOT NULL
);

CREATE TABLE tasks (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects (id),
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    position INTEGER NOT NULL
);

CREATE INDEX tasks_position ON tasks (position);
