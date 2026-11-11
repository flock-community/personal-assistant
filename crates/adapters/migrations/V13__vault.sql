-- The Vault the user chose in the client (ADR 0037): at most one row, which takes the place of the configured Vault.
-- path is the folder as the user typed it, empty when they turned the Vault off.
CREATE TABLE vault_setting (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    path TEXT NOT NULL,
    writable_folder TEXT NOT NULL
);
