-- Linked Tasks (ADR 0045). connector and external_id name the counterpart at a Connector; both NULL for a Project, a
-- Task or a Subtask that stays on this machine. repeats is the Connector's rule as text (ADR 0048), NULL when it does
-- not repeat. One external_id is in tasks or in subtasks, never in both: the store keeps that.
ALTER TABLE projects ADD COLUMN connector TEXT;
ALTER TABLE projects ADD COLUMN external_id TEXT;
CREATE UNIQUE INDEX projects_link ON projects (connector, external_id) WHERE connector IS NOT NULL;

ALTER TABLE tasks ADD COLUMN connector TEXT;
ALTER TABLE tasks ADD COLUMN external_id TEXT;
ALTER TABLE tasks ADD COLUMN repeats TEXT;
CREATE UNIQUE INDEX tasks_link ON tasks (connector, external_id) WHERE connector IS NOT NULL;

ALTER TABLE subtasks ADD COLUMN connector TEXT;
ALTER TABLE subtasks ADD COLUMN external_id TEXT;
ALTER TABLE subtasks ADD COLUMN repeats TEXT;
-- The id, at the Connector, of the task this one is a sub-task of. A deeper task is a Subtask of its top-level Task
-- here, so this is the only place that keeps who its parent is: a Subtask that moves takes the ones below it along.
ALTER TABLE subtasks ADD COLUMN parent_external_id TEXT;
CREATE UNIQUE INDEX subtasks_link ON subtasks (connector, external_id) WHERE connector IS NOT NULL;
-- The Sync looks the Subtasks of a task up by this after every task it writes.
CREATE INDEX subtasks_parent_link ON subtasks (connector, parent_external_id) WHERE connector IS NOT NULL;

-- For each Connector, the point in its change history up to which the Sync has read. Personal Data.
CREATE TABLE sync_points (
    connector TEXT PRIMARY KEY,
    point     TEXT NOT NULL
);

-- Every project a Connector holds, by name, so the settings page can list them before any is kept. Personal Data:
-- the next Sync reads them again.
CREATE TABLE connector_projects (
    connector   TEXT NOT NULL,
    external_id TEXT NOT NULL,
    name        TEXT NOT NULL,
    PRIMARY KEY (connector, external_id)
);

-- What the user set up for an Extension (ADR 0045, ADR 0047). Erase Everything leaves it. No row means not connected.
-- connected_at: when the user confirmed what the Extension reads and changes; that answer is the standing Approval.
-- NULL after a disconnect. chosen is a JSON array of the Connector's project ids, read when keep_all is 0.
CREATE TABLE extension_settings (
    connector        TEXT PRIMARY KEY,
    connected_at     INTEGER,
    keep_all         INTEGER NOT NULL DEFAULT 0 CHECK (keep_all IN (0, 1)),
    chosen           TEXT NOT NULL DEFAULT '[]',
    interval_minutes INTEGER NOT NULL DEFAULT 5 CHECK (interval_minutes BETWEEN 1 AND 1440)
);
