# Keyword Recall matches the Dutch and the English stems of a Statement

Amends ADR 0017.
Amended by ADR 0079: the Message a Scheduled Task posts records no Extraction, so it adds no stems.

## Context

- Keyword Recall searches `facts_fts`, an FTS5 table with the default `unicode61` tokenizer (ADR 0017). It matches a
  word only in the form the Statement has. "fietsen" does not find "fiets", and "insurances" does not find
  "insurance".
- A Statement follows the language of its source Message. The user speaks Dutch and English. A Fact has no language
  column, and the language of a short Statement is not reliable to detect.
- FTS5 has a `porter` tokenizer. It stems by English rules only. Over a Dutch Statement it gives wrong stems.
- A custom FTS5 tokenizer is C code that SQLite calls. Each connection that reads or writes the table must register
  it, also the `sqlite3` tool, the `sqlcipher` tool and the raw connections that the tests and the encryption code
  open (ADR 0030). Without it, the table cannot be read.
- `rust-stemmers` implements the Snowball stemmers for Dutch and English in Rust. It has no native code.
- Erase deletes the row of a Fact in `facts` and in `facts_fts` (ADR 0001). `secure_delete` zeroes the freed pages.
- The Recall evaluation has eight cases whose question differs from the Statement only by inflection, four in Dutch
  and four in English. All eight fail with `unicode61`.

## Decision

`facts_fts` has two more columns: `stems_nl`, the Dutch Snowball stems of the content words of the Statement, and
`stems_en`, their English Snowball stems. The store writes both columns with the Statement, at a save and at a
Correct. The match query puts each content word of the query against the Statement, its Dutch stem against
`stems_nl` and its English stem against `stems_en`, all joined with OR. The Dutch stem is the Snowball stem, stemmed
again until it does not change. Migration V30 builds `facts_fts` again from `facts`, through two SQL functions that
the store registers on its connection.

## Why

- A Dutch query word meets Dutch stems only, and an English query word meets English stems only. Neither language is
  stemmed by the rules of the other, and no language has to be detected.
- An exact word matches the Statement and both stems. An inflected word matches a stem only. bm25 therefore ranks the
  exact word higher.
- The table keeps the `unicode61` tokenizer. Every connection reads it without registration, and SQLCipher, the
  migrations and the tests work as before.
- The stems are in the same row as the Statement. Erase deletes them with the row, and there is no second place where
  text of a Fact stays.
- Snowball's Dutch stemmer removes a plural "en" or a final "s", not both. "fietsen" stems to "fiets" and "fiets" to
  "fiet". A second pass brings both to "fiet".
- On the evaluation, Inflection goes from 0/8 to 8/8, and no other case changes from pass to fail.

## Considered options

- **The `porter` tokenizer.** Rejected. It stems Dutch by English rules.
- **A custom FTS5 tokenizer that emits both stems.** Rejected. It gives the same index, and every connection must
  register C callbacks before it can read the table.
- **A language column on the Fact, and one stemmer for each Fact.** Rejected. Extraction would have to detect the
  language of short Statements, and a query has no reliable language either.
- **The `trigram` tokenizer.** Rejected. It changes what a token is and every bm25 score, and the index grows.
- **Vector search only.** Rejected. The embedding model can be absent (ADR 0017), and then keyword Recall is all that
  runs.

## Consequences

- Snowball does not join every pair: "kind" and "kinderen", "huis" and "huizen", "werk" and "werkt", "ran" and "run".
  Vector search covers them when the embedding model answers.
- The stems of a Dutch Statement also go into `stems_en`, and of an English one into `stems_nl`. Such a stem can match
  a query word of the other language by chance. On the evaluation, the mean number of unexpected Facts goes from 1.0
  to 1.1.
- A change of the stemmers or of the stopword list needs a new migration that builds `facts_fts` again.
- Migration V30 runs only on a connection that the store opened, because it calls `stems_nl` and `stems_en`. Reads
  of the table need no function.
- We open this decision again when a Fact gets a language, or when the evaluation with vector search shows that the
  stems add nothing to it.
