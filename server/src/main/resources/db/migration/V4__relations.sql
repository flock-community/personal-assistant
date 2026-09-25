-- A person in the user's life, created the first time the user names them plainly (ADR 0007). Two spellings are two Relations.
CREATE TABLE relations (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);

-- Set on a link Fact only: the user said that the Fact's Subject and this Relation are one person (ADR 0007, amendment).
ALTER TABLE facts ADD COLUMN linked_to TEXT REFERENCES relations (id);
