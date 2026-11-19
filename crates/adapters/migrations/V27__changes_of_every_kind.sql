-- A stored change of any kind (ADR 0049). kind: 'done' completes or reopens, 'edit' sends the title, description and due
-- day that differ from the values both sides last agreed on, 'create' adds the item at the Connector, 'delete' deletes
-- it, 'archive' archives or brings back a linked Project. flag: for 'done' 1 completes and 0 reopens; for 'archive' 1
-- archives; NULL for the others. tried_flag: the flag of the last send started (see V25). tried_edit: JSON of the values
-- the sends started for an edit carried, NULL when none; Personal Data. One row per item and kind.
-- SQLite cannot drop NOT NULL, so the table is rebuilt; the rows and their order are kept.
CREATE TABLE pending_changes_new (
    write_key   TEXT PRIMARY KEY,
    connector   TEXT NOT NULL,
    external_id TEXT NOT NULL,
    kind        TEXT NOT NULL CHECK (kind IN ('done', 'edit', 'create', 'delete', 'archive')),
    flag        INTEGER CHECK (flag IN (0, 1)),
    made_by     TEXT NOT NULL CHECK (made_by IN ('user', 'model')),
    made_at     INTEGER NOT NULL,
    attempts    INTEGER NOT NULL DEFAULT 0,
    tried_key   TEXT,
    tried_flag  INTEGER,
    tried_edit  TEXT,
    CHECK ((kind IN ('done', 'archive')) = (flag IS NOT NULL))
);
INSERT INTO pending_changes_new
        (write_key, connector, external_id, kind, flag, made_by, made_at, attempts, tried_key, tried_flag)
    SELECT write_key, connector, external_id, 'done', done, made_by, made_at, attempts, tried_key, tried_done
    FROM pending_changes ORDER BY rowid;
DROP TABLE pending_changes;
ALTER TABLE pending_changes_new RENAME TO pending_changes;
CREATE UNIQUE INDEX pending_changes_item ON pending_changes (connector, external_id, kind);

-- The values both sides last agreed on (ADR 0049): what the Connector had at the last read or answered to the last send.
-- agreed_title NULL: never agreed. replaced: JSON of the user's values a merge replaced with the Connector's, NULL when
-- none. Personal Data.
ALTER TABLE tasks ADD COLUMN agreed_title TEXT;
ALTER TABLE tasks ADD COLUMN agreed_description TEXT;
ALTER TABLE tasks ADD COLUMN agreed_due TEXT;
ALTER TABLE tasks ADD COLUMN replaced TEXT;
ALTER TABLE subtasks ADD COLUMN agreed_title TEXT;
ALTER TABLE subtasks ADD COLUMN agreed_description TEXT;
ALTER TABLE subtasks ADD COLUMN agreed_due TEXT;
ALTER TABLE subtasks ADD COLUMN replaced TEXT;
-- Until now no linked item could be edited here, so what is stored is what the Connector had at the last read.
UPDATE tasks SET agreed_title = title, agreed_description = description, agreed_due = due
    WHERE connector IS NOT NULL;
UPDATE subtasks SET agreed_title = title, agreed_description = description, agreed_due = due
    WHERE connector IS NOT NULL;
