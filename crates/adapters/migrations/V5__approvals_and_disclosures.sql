-- A request for an Approval (ADR 0020), kept from the model's call until the turn that follows the answer is over.
-- It survives a restart and does not expire. arguments is the canonical JSON the hash was made from.
CREATE TABLE approvals (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions (id),
    connector TEXT NOT NULL,
    tool TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('LOOKUP', 'OUTWARD_ACT')),
    -- Space-separated choices the tool offered.
    offered TEXT NOT NULL,
    call_id TEXT NOT NULL,
    model_tool TEXT NOT NULL,
    arguments TEXT NOT NULL,
    arguments_hash TEXT NOT NULL,
    -- What the turn needs to continue: the user Messages it answers (space-separated), the id of the reply it ends in,
    -- and the calls it made before this one as JSON.
    answers TEXT NOT NULL,
    reply_id TEXT NOT NULL,
    exchanges TEXT NOT NULL,
    -- Once the turn after the answer is under way: all its calls so far, so a restart continues after them and sends nothing twice.
    progress TEXT,
    requested_at INTEGER NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('PENDING', 'ALLOWED', 'DENIED', 'WITHDRAWN')),
    choice TEXT,
    reason TEXT,
    answered_at INTEGER,
    -- What the Connector returned, so a restart between the call and the reply does not call it again.
    result TEXT,
    -- The turn after the answer is over: exchanges, progress and result are emptied.
    resumed INTEGER NOT NULL DEFAULT 0,
    -- The model was told that a new Message withdrew the request.
    told INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX approvals_status ON approvals (status);

-- An Approval for more than one call. session_id is NULL for ALWAYS, keyed by Connector and tool.
CREATE TABLE standing_approvals (
    id TEXT PRIMARY KEY,
    connector TEXT NOT NULL,
    tool TEXT NOT NULL,
    session_id TEXT REFERENCES sessions (id),
    granted_at INTEGER NOT NULL
);

CREATE UNIQUE INDEX standing_approvals_scope ON standing_approvals (connector, tool, COALESCE(session_id, ''));

-- One call that left the machine, written before it was sent. A stored record, never a log line.
-- reply_id has no reference: the turn may end without storing that reply. approval_id names a request or a standing Approval.
CREATE TABLE disclosures (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions (id),
    reply_id TEXT NOT NULL,
    connector TEXT NOT NULL,
    tool TEXT NOT NULL,
    arguments TEXT NOT NULL,
    approval_id TEXT NOT NULL,
    choice TEXT NOT NULL CHECK (choice IN ('ONCE', 'SESSION', 'ALWAYS')),
    disclosed_at INTEGER NOT NULL
);

CREATE INDEX disclosures_approval ON disclosures (approval_id);
