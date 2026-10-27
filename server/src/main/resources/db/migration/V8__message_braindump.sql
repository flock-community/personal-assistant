-- The user switched braindump mode on for this user message (PER-70).
ALTER TABLE messages ADD COLUMN braindump INTEGER NOT NULL DEFAULT 0;
