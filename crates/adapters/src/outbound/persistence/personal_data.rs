use pa_application::port::outbound::{ErasedData, PersonalDataStore, StoreError};
use rusqlite::Connection;

use super::SqliteStore;

/// Every table that holds Personal Data, in an order the foreign keys and the Relation trigger allow. The tables of
/// the user's settings are left out: `standing_approvals` keeps its rows for every Session, and `harness_overrides`,
/// `vault_setting`, `assistant_name`, `modes`, `mode_defaults`, `extension_settings` and `extension_storage` are not touched (ADR 0041, ADR 0043). `tests/sqlite_erase_everything.rs` fails when a new
/// table is in neither list.
const ERASED: &[&str] = &[
    "DELETE FROM notebook_page_sources",
    "DELETE FROM notebook_pages",
    "DELETE FROM thread_summary_facts",
    "DELETE FROM thread_summaries",
    "DELETE FROM pending_consolidations",
    "DELETE FROM disclosures",
    "DELETE FROM connector_exchanges",
    "DELETE FROM approvals",
    "DELETE FROM standing_approvals WHERE session_id IS NOT NULL",
    "DELETE FROM session_states",
    "DELETE FROM pending_extractions",
    "DELETE FROM attachments",
    "DELETE FROM messages",
    "DELETE FROM facts_fts",
    "DELETE FROM facts",
    "DELETE FROM sessions",
    "DELETE FROM threads",
    "DELETE FROM relation_addresses",
    "DELETE FROM relations",
    "DELETE FROM blocked_calls",
    "DELETE FROM mail_assist",
    "DELETE FROM mail_assist_runs",
    "DELETE FROM mail_assist_run_log",
    "DELETE FROM mail_assist_failures",
    "DELETE FROM mail_inbox_run_acts",
    "DELETE FROM mail_inbox_run_drafts",
    "DELETE FROM mail_inbox_run_informs",
    "DELETE FROM mail_inbox_run_mails",
    "DELETE FROM mail_inbox_runs",
    "DELETE FROM round_briefs",
    "DELETE FROM round_watermarks",
    "DELETE FROM rounds",
    "DELETE FROM task_runs",
    "DELETE FROM scheduled_tasks",
    "DELETE FROM delegation_steps",
    "DELETE FROM delegations",
    "DELETE FROM matters",
    "DELETE FROM matter_items",
    "DELETE FROM matter_sweep",
    "DELETE FROM pending_changes",
    "DELETE FROM sync_points",
    "DELETE FROM connector_projects",
    "DELETE FROM subtasks",
    "DELETE FROM tasks",
    "DELETE FROM projects",
    "DELETE FROM calendar_events",
    "UPDATE calendars SET point = NULL",
];

fn count(c: &Connection, table: &str) -> rusqlite::Result<usize> {
    c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get::<_, i64>(0)).map(|n| n as usize)
}

impl PersonalDataStore for SqliteStore {
    fn erase_personal_data(&self) -> Result<ErasedData, StoreError> {
        self.atomic(|c| {
            let erased = ErasedData {
                sessions: count(c, "sessions")?,
                messages: count(c, "messages")?,
                facts: count(c, "facts")?,
                relations: count(c, "relations")?,
                disclosures: count(c, "disclosures")?,
                attachments: count(c, "attachments")?,
            };
            for statement in ERASED {
                c.execute(statement, [])?;
            }
            Ok(erased)
        })
    }
}
