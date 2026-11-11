-- The name the user gave the assistant (ADR 0035): one row at most, none while the configured name holds.
CREATE TABLE assistant_name (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    name TEXT NOT NULL
);
