-- The assistant's own Calendars and their Events (ADR 0077). A Calendar is setup: Erase Everything keeps it. extension
-- and external_id name the calendar at a Connector that a Linked Calendar is the copy of; both NULL for a Local
-- Calendar. point is where the last read of its changes ended: Personal Data, cleared by Erase Everything.
CREATE TABLE calendars (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    colour          TEXT,
    assistant_reads INTEGER NOT NULL DEFAULT 1 CHECK (assistant_reads IN (0, 1)),
    extension       TEXT,
    external_id     TEXT,
    writable        INTEGER NOT NULL DEFAULT 1 CHECK (writable IN (0, 1)),
    point           TEXT
);
CREATE UNIQUE INDEX calendars_link ON calendars (extension, external_id) WHERE extension IS NOT NULL;

INSERT INTO calendars (id, name) VALUES ('personal', 'Personal');

-- One Event, or one occurrence of a series at a Connector. Times are Unix seconds; end is exclusive. Personal Data.
-- attendees is a JSON array of names or addresses, read only.
CREATE TABLE calendar_events (
    id             TEXT PRIMARY KEY,
    calendar_id    TEXT NOT NULL REFERENCES calendars (id) ON DELETE CASCADE,
    external_id    TEXT,
    title          TEXT NOT NULL,
    start_at       INTEGER NOT NULL,
    end_at         INTEGER NOT NULL,
    all_day        INTEGER NOT NULL CHECK (all_day IN (0, 1)),
    location       TEXT,
    notes          TEXT NOT NULL DEFAULT '',
    series         TEXT,
    original_start INTEGER,
    version        TEXT,
    attendees      TEXT NOT NULL DEFAULT '[]'
);
CREATE INDEX calendar_events_span ON calendar_events (start_at, end_at);
CREATE UNIQUE INDEX calendar_events_link ON calendar_events (calendar_id, external_id) WHERE external_id IS NOT NULL;
