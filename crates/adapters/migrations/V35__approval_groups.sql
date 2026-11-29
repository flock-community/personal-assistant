-- ADR 0070: the task writes the model asks for in one turn wait as one group, named by the id of its first request.
-- NULL for a request stored before: it is its own group.
ALTER TABLE approvals ADD COLUMN group_id TEXT;
