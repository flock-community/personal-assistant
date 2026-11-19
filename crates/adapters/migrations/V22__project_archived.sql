-- An archived Project and its Tasks are kept; the Tasks keep their position in the global rank. Projects stored before are
-- not archived.
ALTER TABLE projects ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;
