-- The day a Task is due as YYYY-MM-DD, no time; NULL for none.
ALTER TABLE tasks ADD COLUMN due TEXT;
