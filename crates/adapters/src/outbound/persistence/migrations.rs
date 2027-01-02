use pa_application::port::outbound::StoreError;
use rusqlite::{Connection, OptionalExtension};

use super::failed;

/// The versioned migrations, applied in order and never edited once merged (ADR 0016). They are the Flyway
/// migrations the Kotlin backend applied, so a database it wrote opens here (see `adopt_flyway_history`).
const MIGRATIONS: [(i64, &str, &str); 50] = [
    (1, "initial schema", include_str!("../../../migrations/V1__initial_schema.sql")),
    (2, "thread summaries", include_str!("../../../migrations/V2__thread_summaries.sql")),
    (
        3,
        "session state and chunk progress",
        include_str!("../../../migrations/V3__session_state_and_chunk_progress.sql"),
    ),
    (4, "session title", include_str!("../../../migrations/V4__session_title.sql")),
    (5, "approvals and disclosures", include_str!("../../../migrations/V5__approvals_and_disclosures.sql")),
    (6, "connector exchanges", include_str!("../../../migrations/V6__connector_exchanges.sql")),
    (7, "notebook pages", include_str!("../../../migrations/V7__notebook_pages.sql")),
    (8, "message braindump", include_str!("../../../migrations/V8__message_braindump.sql")),
    (9, "relations", include_str!("../../../migrations/V9__relations.sql")),
    (10, "blocked calls", include_str!("../../../migrations/V10__blocked_calls.sql")),
    (11, "assistant name", include_str!("../../../migrations/V11__assistant_name.sql")),
    (12, "harness overrides", include_str!("../../../migrations/V12__harness_overrides.sql")),
    (13, "vault", include_str!("../../../migrations/V13__vault.sql")),
    (14, "mail assist", include_str!("../../../migrations/V14__mail_assist.sql")),
    (15, "tasks", include_str!("../../../migrations/V15__tasks.sql")),
    (16, "rounds", include_str!("../../../migrations/V16__rounds.sql")),
    (17, "task done", include_str!("../../../migrations/V17__task_done.sql")),
    (18, "task due", include_str!("../../../migrations/V18__task_due.sql")),
    (19, "message mode", include_str!("../../../migrations/V19__message_mode.sql")),
    (20, "modes", include_str!("../../../migrations/V20__modes.sql")),
    (21, "attachments", include_str!("../../../migrations/V21__attachments.sql")),
    (22, "subtasks", include_str!("../../../migrations/V22__subtasks.sql")),
    (23, "project archived", include_str!("../../../migrations/V23__project_archived.sql")),
    (24, "linked tasks", include_str!("../../../migrations/V24__linked_tasks.sql")),
    (25, "pending changes", include_str!("../../../migrations/V25__pending_changes.sql")),
    (
        26,
        "disclosure without session",
        include_str!("../../../migrations/V26__disclosure_without_session.sql"),
    ),
    (27, "changes of every kind", include_str!("../../../migrations/V27__changes_of_every_kind.sql")),
    (
        28,
        "what a sync tells about a delete",
        include_str!("../../../migrations/V28__what_a_sync_tells_about_a_delete.sql"),
    ),
    (29, "extension storage", include_str!("../../../migrations/V29__extension_storage.sql")),
    (30, "stemmed keyword index", include_str!("../../../migrations/V30__stemmed_keyword_index.sql")),
    (31, "vault changes", include_str!("../../../migrations/V31__vault_changes.sql")),
    (32, "mail assist run log", include_str!("../../../migrations/V32__mail_assist_run_log.sql")),
    (33, "button acts", include_str!("../../../migrations/V33__button_acts.sql")),
    (34, "interrupted messages", include_str!("../../../migrations/V34__interrupted_messages.sql")),
    (35, "approval groups", include_str!("../../../migrations/V35__approval_groups.sql")),
    (36, "exchange links", include_str!("../../../migrations/V36__exchange_links.sql")),
    (37, "mail assist failures", include_str!("../../../migrations/V37__mail_assist_failures.sql")),
    (38, "relation addresses", include_str!("../../../migrations/V38__relation_addresses.sql")),
    (39, "mail inbox runs", include_str!("../../../migrations/V39__mail_inbox_runs.sql")),
    (40, "mail inbox run acts", include_str!("../../../migrations/V40__mail_inbox_run_acts.sql")),
    (41, "calendars", include_str!("../../../migrations/V41__calendars.sql")),
    (42, "mail run spam", include_str!("../../../migrations/V42__mail_run_spam.sql")),
    (43, "scheduled tasks", include_str!("../../../migrations/V43__scheduled_tasks.sql")),
    (44, "scheduled task names", include_str!("../../../migrations/V44__scheduled_task_names.sql")),
    (45, "mail inbox run drafts", include_str!("../../../migrations/V45__mail_inbox_run_drafts.sql")),
    (46, "mail inbox run informs", include_str!("../../../migrations/V46__mail_inbox_run_informs.sql")),
    (47, "built in modes off", include_str!("../../../migrations/V47__built_in_modes_off.sql")),
    (49, "matters", include_str!("../../../migrations/V49__matters.sql")),
    (50, "delegations", include_str!("../../../migrations/V50__delegations.sql")),
    (51, "delegation steps", include_str!("../../../migrations/V51__delegation_steps.sql")),
];

pub(super) fn migrate(connection: &mut Connection) -> Result<(), StoreError> {
    connection
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_history (version INTEGER PRIMARY KEY, description TEXT NOT NULL, applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)",
        )
        .map_err(failed("create the schema history"))?;
    adopt_flyway_history(connection)?;
    for (version, description, sql) in MIGRATIONS {
        let applied: Option<i64> = connection
            .query_row("SELECT version FROM schema_history WHERE version = ?1", [version], |row| row.get(0))
            .optional()
            .map_err(failed("read the schema history"))?;
        if applied.is_some() {
            continue;
        }
        let transaction = connection.transaction().map_err(failed("begin a migration"))?;
        transaction.execute_batch(sql).map_err(failed("apply a migration"))?;
        transaction
            .execute(
                "INSERT INTO schema_history (version, description) VALUES (?1, ?2)",
                (version, description),
            )
            .map_err(failed("record a migration"))?;
        transaction.commit().map_err(failed("commit a migration"))?;
        tracing::debug!(version, "applied migration");
    }
    Ok(())
}

/// A database the Kotlin backend migrated carries Flyway's history; its applied versions count as applied here.
fn adopt_flyway_history(connection: &Connection) -> Result<(), StoreError> {
    let flyway: bool = connection
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'flyway_schema_history'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .map(|count| count > 0)
        .map_err(failed("look for a Flyway history"))?;
    if flyway {
        connection
            .execute(
                "INSERT OR IGNORE INTO schema_history (version, description) SELECT CAST(version AS INTEGER), description FROM flyway_schema_history WHERE success = 1 AND version IS NOT NULL",
                [],
            )
            .map_err(failed("adopt the Flyway history"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::MIGRATIONS;

    /// Taken by a branch that is not merged yet. A database that ran it keeps its number, so no other migration may take
    /// it. The branch that adds one takes it out of this list.
    const RESERVED: [i64; 1] = [48];

    /// The list numbers 1, 2, 3, … with no repeat and no gap but [`RESERVED`], and each entry is the file `V{n}__{description}.sql`.
    #[test]
    fn migrations_are_numbered_in_order_and_match_their_files() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
        let mut files: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort_by_key(|name| name[1..name.find("__").unwrap()].parse::<i64>().unwrap());
        assert_eq!(
            files.len(),
            MIGRATIONS.len(),
            "every file in {dir} is listed in MIGRATIONS, and only those"
        );
        let numbers = (1..).filter(|number| !RESERVED.contains(number));
        for (number, ((version, description, sql), file)) in numbers.zip(MIGRATIONS.iter().zip(&files)) {
            assert_eq!(*version, number, "migration versions count up by one from 1");
            assert_eq!(*file, format!("V{version}__{}.sql", description.replace(' ', "_")));
            assert_eq!(
                *sql,
                std::fs::read_to_string(format!("{dir}/{file}")).unwrap(),
                "{file} is the one included"
            );
        }
    }
}
