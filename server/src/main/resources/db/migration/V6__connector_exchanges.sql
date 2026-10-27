-- The calls a turn made to Connectors and what came back, kept with the Session so the result stays in part 5 (ADR 0021).
-- reply_id has no reference: it names the reply the turn ended in, which is stored in the same transaction. position is the
-- order of the calls in the turn. connector_content is 1 while result holds text a Connector returned: Erase of the
-- Disclosure blanks result and arguments and sets it to 0, so the result no longer counts for the Outward Act rule (ADR 0020).
CREATE TABLE connector_exchanges (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions (id),
    reply_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    call_id TEXT NOT NULL,
    model_tool TEXT NOT NULL,
    arguments TEXT NOT NULL,
    result TEXT NOT NULL,
    connector_content INTEGER NOT NULL,
    authored_at INTEGER NOT NULL
);

CREATE INDEX connector_exchanges_reply ON connector_exchanges (session_id, reply_id);
