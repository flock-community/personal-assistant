-- A Scheduled Task may have a short name the user gave it (ADR 0079); without one it goes by the start of its prompt.
-- failure says why a failed run failed: 'model' for a model call that returned an error, 'gave_way' for a run a turn
-- interrupted too often. It names a cause and holds nothing the run read.
ALTER TABLE scheduled_tasks ADD COLUMN name TEXT;
ALTER TABLE task_runs ADD COLUMN failure TEXT CHECK (failure IN ('model', 'gave_way'));
