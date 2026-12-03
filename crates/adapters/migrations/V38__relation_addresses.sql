-- The mail addresses the user gave a Relation (ADR 0072). One Relation per address, ignoring case; the backend stores
-- it in lower case. An address is not a Fact: no Statement, no Message it came from, no embedding.
CREATE TABLE relation_addresses (
    address     TEXT PRIMARY KEY COLLATE NOCASE,
    relation_id TEXT NOT NULL REFERENCES relations (id)
);
CREATE INDEX relation_addresses_by_relation ON relation_addresses (relation_id);
