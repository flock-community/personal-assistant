-- A done Task keeps its position in the global rank. Tasks stored before are not done.
ALTER TABLE tasks ADD COLUMN done INTEGER NOT NULL DEFAULT 0;
