-- The keyword index gains the Dutch and the English Snowball stems of each Statement, one column per language
-- (ADR 0062). An FTS5 table cannot add a column, so it is built again from facts. secure_delete is on for the
-- connection, so the pages of the dropped index are zeroed.
DROP TABLE facts_fts;

CREATE VIRTUAL TABLE facts_fts USING fts5(id UNINDEXED, statement, stems_nl, stems_en);

INSERT INTO facts_fts(facts_fts, rank) VALUES('secure-delete', 1);

INSERT INTO facts_fts (id, statement, stems_nl, stems_en)
SELECT id, statement, stems_nl(statement), stems_en(statement) FROM facts;
