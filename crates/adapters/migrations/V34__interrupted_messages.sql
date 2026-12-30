-- The user stopped the reply to this user message before it was stored (PER-192). It stays unanswered.
ALTER TABLE messages ADD COLUMN interrupted INTEGER NOT NULL DEFAULT 0;
