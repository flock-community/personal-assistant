-- chunks_done counts the chunks of a long input whose Extraction ran, so a restart continues after them.
ALTER TABLE pending_extractions ADD COLUMN chunks_done INTEGER NOT NULL DEFAULT 0;

-- Part 6 of Context Assembly, as the last Extraction of the Session wrote it (ADR 0012, ADR 0015). Lists are JSON arrays.
CREATE TABLE session_states (
    session_id TEXT PRIMARY KEY REFERENCES sessions (id),
    intent TEXT,
    language TEXT,
    constraints TEXT NOT NULL,
    removed_constraints TEXT NOT NULL,
    decisions TEXT NOT NULL,
    open_questions TEXT NOT NULL
);

-- The intent is part of the session state.
INSERT INTO session_states (session_id, intent, language, constraints, removed_constraints, decisions, open_questions)
SELECT id, intent, NULL, '[]', '[]', '[]', '[]' FROM sessions WHERE intent IS NOT NULL;

ALTER TABLE sessions DROP COLUMN intent;
