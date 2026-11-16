-- The Mode the user sent a user message in (ADR 0042). A message stored with braindump on becomes BRAINDUMP.
ALTER TABLE messages ADD COLUMN mode TEXT NOT NULL DEFAULT 'SPARRING';
UPDATE messages SET mode = 'BRAINDUMP' WHERE braindump = 1;
ALTER TABLE messages DROP COLUMN braindump;
