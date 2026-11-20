-- A key-value store of each task Extension's own (ADR 0051). Every value is secret: no route, log line or export shows one.
-- The user's setup, like extension_settings: Erase Everything leaves it.
CREATE TABLE extension_storage (
    extension TEXT NOT NULL,
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (extension, key)
);
