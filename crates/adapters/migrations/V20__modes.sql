-- The Modes as the user set them up (ADR 0043): no rows while the built-in Modes hold. A Mode is never deleted,
-- only retired, because Messages name it.
CREATE TABLE modes (
    id TEXT PRIMARY KEY,
    position INTEGER NOT NULL,
    name TEXT NOT NULL,
    symbol TEXT NOT NULL,
    description TEXT NOT NULL,
    command TEXT NOT NULL,
    prompt TEXT NOT NULL,
    retired INTEGER NOT NULL DEFAULT 0
);

-- The Modes a new Session and a Voice note start in: one row at most, written with the Modes.
CREATE TABLE mode_defaults (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    session_mode TEXT NOT NULL,
    voice_note_mode TEXT NOT NULL
);
