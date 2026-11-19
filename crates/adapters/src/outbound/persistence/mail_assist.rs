use chrono::{DateTime, Utc};
use pa_application::port::outbound::{MailAssistStore, StoreError};
use pa_domain::mail::{MailAssistEntry, MailAssistKind};
use rusqlite::{OptionalExtension, Row, params};

use super::SqliteStore;
use super::codec::{decode_instant, encode_instant};

const COLUMNS: &str = "mail_id, thread_id, kind, body, model, created_at, updated_at";

fn to_entry(row: &Row<'_>) -> rusqlite::Result<MailAssistEntry> {
    let kind: String = row.get(2)?;
    Ok(MailAssistEntry {
        mail_id: row.get(0)?,
        thread_id: row.get(1)?,
        kind: MailAssistKind::from_name(&kind).ok_or(rusqlite::Error::InvalidColumnType(
            2,
            "kind".into(),
            rusqlite::types::Type::Text,
        ))?,
        body: row.get(3)?,
        model: row.get(4)?,
        created_at: decode_instant(row.get(5)?),
        updated_at: decode_instant(row.get(6)?),
    })
}

impl MailAssistStore for SqliteStore {
    fn find(&self, mail_id: &str, kind: MailAssistKind) -> Result<Option<MailAssistEntry>, StoreError> {
        self.with(|c| {
            c.query_row(
                &format!("SELECT {COLUMNS} FROM mail_assist WHERE mail_id = ?1 AND kind = ?2"),
                params![mail_id, kind.name()],
                to_entry,
            )
            .optional()
        })
    }

    fn save(&self, entry: &MailAssistEntry) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                &format!(
                    "INSERT INTO mail_assist ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                     ON CONFLICT (mail_id, kind) DO UPDATE SET
                         thread_id = excluded.thread_id, body = excluded.body, model = excluded.model,
                         updated_at = excluded.updated_at"
                ),
                params![
                    entry.mail_id,
                    entry.thread_id,
                    entry.kind.name(),
                    entry.body,
                    entry.model,
                    encode_instant(entry.created_at),
                    encode_instant(entry.updated_at)
                ],
            )
        })
        .map(drop)
    }

    fn all(&self) -> Result<Vec<MailAssistEntry>, StoreError> {
        self.with(|c| {
            c.prepare(&format!("SELECT {COLUMNS} FROM mail_assist ORDER BY updated_at DESC, rowid DESC"))?
                .query_map([], to_entry)?
                .collect()
        })
    }

    fn count(&self, kind: MailAssistKind) -> Result<usize, StoreError> {
        self.with(|c| {
            c.query_row("SELECT count(*) FROM mail_assist WHERE kind = ?1", [kind.name()], |r| {
                r.get::<_, i64>(0)
            })
        })
        .map(|n| n as usize)
    }

    fn delete_for_mail(&self, mail_id: &str) -> Result<usize, StoreError> {
        self.with(|c| c.execute("DELETE FROM mail_assist WHERE mail_id = ?1", [mail_id]))
    }

    fn delete(&self, mail_id: &str, kind: MailAssistKind) -> Result<usize, StoreError> {
        self.with(|c| {
            c.execute(
                "DELETE FROM mail_assist WHERE mail_id = ?1 AND kind = ?2",
                params![mail_id, kind.name()],
            )
        })
    }

    fn delete_older_than(&self, kind: MailAssistKind, before: DateTime<Utc>) -> Result<usize, StoreError> {
        self.with(|c| {
            c.execute(
                "DELETE FROM mail_assist WHERE kind = ?1 AND updated_at < ?2",
                params![kind.name(), encode_instant(before)],
            )
        })
    }

    fn delete_oldest_over(&self, kind: MailAssistKind, cap: usize) -> Result<usize, StoreError> {
        self.with(|c| {
            c.execute(
                "DELETE FROM mail_assist WHERE kind = ?1 AND rowid IN (
                     SELECT rowid FROM mail_assist WHERE kind = ?1
                     ORDER BY updated_at DESC, rowid DESC LIMIT -1 OFFSET ?2)",
                params![kind.name(), cap as i64],
            )
        })
    }

    fn last_run(&self, task: &str) -> Result<Option<DateTime<Utc>>, StoreError> {
        self.with(|c| {
            c.query_row("SELECT ran_at FROM mail_assist_runs WHERE task = ?1", [task], |r| r.get(0))
                .optional()
        })
        .map(|micros| micros.map(decode_instant))
    }

    fn record_run(&self, task: &str, at: DateTime<Utc>) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO mail_assist_runs (task, ran_at) VALUES (?1, ?2)
                 ON CONFLICT (task) DO UPDATE SET ran_at = excluded.ran_at",
                params![task, encode_instant(at)],
            )
        })
        .map(drop)
    }
}
