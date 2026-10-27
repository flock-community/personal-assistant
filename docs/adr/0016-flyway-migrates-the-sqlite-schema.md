# Flyway migrates the SQLite schema

## Context

- The backend keeps Facts, Threads, Sessions and Messages in one SQLite file.
- Until now, Spring ran one schema script at each startup. The script used `CREATE ... IF NOT EXISTS` only.
- That script cannot change a table that exists. After a column was added to `facts`, the backend did not start on an existing database. The only fix was to delete the database, which deletes every Fact.
- SQLite `ALTER TABLE` can add, rename and drop columns. It cannot change a constraint, for example `NOT NULL`. That change needs a table rebuild.
- Every connection sets `secure_delete` and `foreign_keys` and loads sqlite-vec. The pool has one connection.

## Decision

Flyway applies versioned SQL migrations at startup, before the repositories use the database. The schema that existed when this decision was made is migration V1. Each later schema change is a new migration with the next version number. A migration is not edited after it is merged.

## Why

- An existing database upgrades in place and keeps its rows.
- Flyway records a checksum for each applied migration. Startup fails when a merged migration changes, so two databases cannot have different schemas at the same version.
- Spring Boot runs Flyway on the application datasource. Migrations therefore use the same connection settings as the repositories, including `secure_delete`.
- Flyway supports SQLite in its core module. No other module is necessary.

## Considered options

- **Keep the schema script and delete the database on each change.** Rejected. It deletes the user's Facts.
- **A version check with `PRAGMA user_version` and a small runner.** Rejected. It needs its own code and has no checksum check.
- **Liquibase.** Rejected. Its changelog formats add a layer over SQL. SQLite rebuilds are clearer in plain SQL.

## Consequences

- Put each schema change in a new file `V<n>__<description>.sql` in the migration directory.
- For a constraint change, rebuild the table in the migration: create a new table, copy the rows, drop the old table, rename the new table, and create the indexes again. Run `PRAGMA foreign_key_check` after the rebuild.
- When a migration changes `facts`, keep `facts_fts` in step with it.
- There are no down migrations. To undo a change, write a new migration.
- A database created before this decision has no Flyway history table. Flyway does not start on it. Delete that database once.
- The Flyway history table holds migration names and checksums only. It must not hold user data.

## Amendment: the Rust backend applies the migrations itself (ADR 0027)

The backend no longer uses Flyway. The Rust store applies the same versioned SQL files (`rust/crates/adapters/migrations/`,
V1 onward) at startup, in order, and records each applied version in a `schema_history` table. On a database that the
Kotlin backend migrated, it counts the successful versions in `flyway_schema_history` as applied, so that database
gets only the migrations it lacks. The rules stand: one new file for each schema change, and a merged migration is not edited.
The Rust store does not compare checksums.
