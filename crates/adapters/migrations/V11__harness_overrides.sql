-- The Harness Settings the user saved in the client over the configuration (ADR 0035): one row per value that differs
-- from config.toml and its environment overrides, by its key there. Never a secret.
CREATE TABLE harness_overrides (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
