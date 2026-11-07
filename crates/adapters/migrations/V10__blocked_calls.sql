-- What tried to reach outside the machine and was stopped before anything was sent (ADR 0031). Personal Data: target is
-- a tool name the model wrote or an origin, arguments what the model gave the tool. session_id has no reference: a
-- blocked host belongs to no Session.
CREATE TABLE blocked_calls (
    kind TEXT NOT NULL CHECK (kind IN ('TOOL', 'HOST')),
    target TEXT NOT NULL,
    arguments TEXT NOT NULL,
    session_id TEXT,
    blocked_at INTEGER NOT NULL
);
