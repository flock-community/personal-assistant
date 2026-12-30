-- What a Sync tells the user about a Linked Task or linked Subtask they deleted here (ADR 0049): 'delete-failed' when the
-- Connector did not carry the delete out in three sends, 'changed-at-connector' when the Connector's copy changed since
-- the last Sync so the delete was not sent. NULL when there is nothing to tell. The item is visible again either way.
ALTER TABLE tasks ADD COLUMN notice TEXT CHECK (notice IN ('delete-failed', 'changed-at-connector'));
ALTER TABLE subtasks ADD COLUMN notice TEXT CHECK (notice IN ('delete-failed', 'changed-at-connector'));
