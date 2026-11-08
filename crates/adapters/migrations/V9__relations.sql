-- A person in the user's life, created the first time the user names them plainly. Two spellings are two Relations
-- (ADR 0007, ADR 0032). The name is unique ignoring case, so two batches that name the same new person share it.
CREATE TABLE relations (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);

-- Set on a link Fact only: the user said that the Fact's Subject and this Relation are one person.
ALTER TABLE facts ADD COLUMN linked_to TEXT REFERENCES relations (id);

CREATE INDEX facts_subject ON facts (subject_id);
CREATE INDEX facts_linked_to ON facts (linked_to);

-- SQLite adds no foreign key to an existing column without rebuilding the table, so these triggers keep the rule for
-- facts.subject_id: a Fact is about a stored Relation, and a Relation is erased only after the Facts about it.
CREATE TRIGGER facts_subject_is_stored BEFORE INSERT ON facts
WHEN NEW.subject_type = 'RELATION' AND NOT EXISTS (SELECT 1 FROM relations WHERE id = NEW.subject_id)
BEGIN
    SELECT RAISE(ABORT, 'unknown relation');
END;

CREATE TRIGGER relations_erased_after_their_facts BEFORE DELETE ON relations
WHEN EXISTS (SELECT 1 FROM facts WHERE subject_type = 'RELATION' AND subject_id = OLD.id)
BEGIN
    SELECT RAISE(ABORT, 'a Fact is about the relation');
END;
