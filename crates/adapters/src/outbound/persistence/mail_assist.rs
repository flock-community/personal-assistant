use chrono::{DateTime, Utc};
use pa_application::port::outbound::{MailAssistStore, StoreError};
use pa_domain::mail::{
    MailAssistEntry, MailAssistFailure, MailAssistKind, MailAssistOrigin, MailAssistRun, MailFailureCause,
    MailRunOutcome,
};
use rusqlite::types::Type;
use rusqlite::{OptionalExtension, Row, params};

use super::SqliteStore;
use super::codec::{decode_instant, encode_instant};

const COLUMNS: &str = "mail_id, thread_id, kind, body, model, created_at, updated_at, origin";
const RUN_COLUMNS: &str = "task, started_at, ended_at, outcome, handled, skipped, deleted, blanked";
/// The verdict and Proposal of a mail in an open row of a Mail Inbox Run outlive their TTL and cap (ADR 0074): the
/// report shows them until the user closes the row.
const NOT_HELD: &str = "(kind NOT IN ('verdict', 'triage') OR mail_id NOT IN
    (SELECT mail_id FROM mail_inbox_run_mails WHERE closed_as IS NULL))";
const FAILURE_COLUMNS: &str = "mail_id, kind, tries, cause, last_failed_at";

fn to_failure(row: &Row<'_>) -> rusqlite::Result<MailAssistFailure> {
    let kind: String = row.get(1)?;
    let cause: String = row.get(3)?;
    Ok(MailAssistFailure {
        mail_id: row.get(0)?,
        kind: MailAssistKind::from_name(&kind)
            .ok_or_else(|| rusqlite::Error::InvalidColumnType(1, "kind".into(), Type::Text))?,
        tries: row.get(2)?,
        cause: MailFailureCause::from_name(&cause)
            .ok_or_else(|| rusqlite::Error::InvalidColumnType(3, "cause".into(), Type::Text))?,
        last_failed_at: decode_instant(row.get(4)?),
    })
}

fn to_entry(row: &Row<'_>) -> rusqlite::Result<MailAssistEntry> {
    let kind: String = row.get(2)?;
    let origin: Option<String> = row.get(7)?;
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
        origin: origin
            .map(|o| {
                MailAssistOrigin::from_name(&o)
                    .ok_or_else(|| rusqlite::Error::InvalidColumnType(7, "origin".into(), Type::Text))
            })
            .transpose()?,
        created_at: decode_instant(row.get(5)?),
        updated_at: decode_instant(row.get(6)?),
    })
}

fn to_run(row: &Row<'_>) -> rusqlite::Result<MailAssistRun> {
    let outcome: String = row.get(3)?;
    let count = |i: usize| row.get::<_, i64>(i).map(|n| n as usize);
    Ok(MailAssistRun {
        task: row.get(0)?,
        started_at: decode_instant(row.get(1)?),
        ended_at: decode_instant(row.get(2)?),
        outcome: MailRunOutcome::from_name(&outcome)
            .ok_or_else(|| rusqlite::Error::InvalidColumnType(3, "outcome".into(), Type::Text))?,
        handled: count(4)?,
        skipped: count(5)?,
        deleted: count(6)?,
        blanked: count(7)?,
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
        self.atomic(|c| {
            c.execute(
                "DELETE FROM mail_assist_failures WHERE mail_id = ?1 AND kind = ?2",
                params![entry.mail_id, entry.kind.name()],
            )?;
            c.execute(
                &format!(
                    "INSERT INTO mail_assist ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT (mail_id, kind) DO UPDATE SET
                         thread_id = excluded.thread_id, body = excluded.body, model = excluded.model,
                         updated_at = excluded.updated_at, origin = excluded.origin"
                ),
                params![
                    entry.mail_id,
                    entry.thread_id,
                    entry.kind.name(),
                    entry.body,
                    entry.model,
                    encode_instant(entry.created_at),
                    encode_instant(entry.updated_at),
                    entry.origin.map(MailAssistOrigin::name)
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

    fn drafts(&self, offset: usize, limit: usize) -> Result<Vec<MailAssistEntry>, StoreError> {
        self.with(|c| {
            c.prepare(&format!(
                "SELECT {COLUMNS} FROM mail_assist WHERE kind = ?1
                 ORDER BY updated_at DESC, rowid DESC LIMIT ?2 OFFSET ?3"
            ))?
            .query_map(
                params![
                    MailAssistKind::Draft.name(),
                    limit as i64,
                    i64::try_from(offset).unwrap_or(i64::MAX)
                ],
                to_entry,
            )?
            .collect()
        })
    }

    fn delete_for_mail(&self, mail_id: &str) -> Result<usize, StoreError> {
        self.atomic(|c| {
            c.execute("DELETE FROM mail_assist_failures WHERE mail_id = ?1", [mail_id])?;
            c.execute("DELETE FROM mail_assist WHERE mail_id = ?1", [mail_id])
        })
    }

    fn failure(&self, mail_id: &str, kind: MailAssistKind) -> Result<Option<MailAssistFailure>, StoreError> {
        self.with(|c| {
            c.query_row(
                &format!(
                    "SELECT {FAILURE_COLUMNS} FROM mail_assist_failures WHERE mail_id = ?1 AND kind = ?2"
                ),
                params![mail_id, kind.name()],
                to_failure,
            )
            .optional()
        })
    }

    fn failures(&self) -> Result<Vec<MailAssistFailure>, StoreError> {
        self.with(|c| {
            c.prepare(&format!("SELECT {FAILURE_COLUMNS} FROM mail_assist_failures ORDER BY mail_id, kind"))?
                .query_map([], to_failure)?
                .collect()
        })
    }

    fn note_failure(
        &self,
        mail_id: &str,
        kind: MailAssistKind,
        cause: MailFailureCause,
        counted: bool,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                &format!(
                    "INSERT INTO mail_assist_failures ({FAILURE_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT (mail_id, kind) DO UPDATE SET
                         tries = tries + excluded.tries, cause = excluded.cause,
                         last_failed_at = excluded.last_failed_at
                     WHERE excluded.tries > 0 OR mail_assist_failures.tries = 0"
                ),
                params![mail_id, kind.name(), i64::from(counted), cause.name(), encode_instant(at)],
            )
        })
        .map(drop)
    }

    fn delete_failures_older_than(
        &self,
        kind: MailAssistKind,
        before: DateTime<Utc>,
    ) -> Result<usize, StoreError> {
        self.with(|c| {
            c.execute(
                "DELETE FROM mail_assist_failures WHERE kind = ?1 AND last_failed_at < ?2",
                params![kind.name(), encode_instant(before)],
            )
        })
    }

    fn delete(&self, mail_id: &str, kind: MailAssistKind) -> Result<usize, StoreError> {
        self.with(|c| {
            c.execute(
                "DELETE FROM mail_assist WHERE mail_id = ?1 AND kind = ?2",
                params![mail_id, kind.name()],
            )
        })
    }

    fn delete_if_body(&self, mail_id: &str, kind: MailAssistKind, body: &str) -> Result<usize, StoreError> {
        self.with(|c| {
            c.execute(
                "DELETE FROM mail_assist WHERE mail_id = ?1 AND kind = ?2 AND body = ?3",
                params![mail_id, kind.name(), body],
            )
        })
    }

    fn delete_older_than(&self, kind: MailAssistKind, before: DateTime<Utc>) -> Result<usize, StoreError> {
        self.with(|c| {
            c.execute(
                &format!("DELETE FROM mail_assist WHERE kind = ?1 AND updated_at < ?2 AND {NOT_HELD}"),
                params![kind.name(), encode_instant(before)],
            )
        })
    }

    fn delete_oldest_over(&self, kind: MailAssistKind, cap: usize) -> Result<usize, StoreError> {
        self.with(|c| {
            c.execute(
                &format!(
                    "DELETE FROM mail_assist WHERE kind = ?1 AND {NOT_HELD} AND rowid IN (
                     SELECT rowid FROM mail_assist WHERE kind = ?1
                     ORDER BY updated_at DESC, rowid DESC LIMIT -1 OFFSET ?2)"
                ),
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

    fn log_run(&self, run: &MailAssistRun) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                &format!(
                    "INSERT INTO mail_assist_run_log ({RUN_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"
                ),
                params![
                    run.task,
                    encode_instant(run.started_at),
                    encode_instant(run.ended_at),
                    run.outcome.name(),
                    run.handled as i64,
                    run.skipped as i64,
                    run.deleted as i64,
                    run.blanked as i64
                ],
            )
        })
        .map(drop)
    }

    fn run_log(&self) -> Result<Vec<MailAssistRun>, StoreError> {
        self.with(|c| {
            c.prepare(&format!("SELECT {RUN_COLUMNS} FROM mail_assist_run_log ORDER BY started_at, id"))?
                .query_map([], to_run)?
                .collect()
        })
    }

    fn trim_run_log(&self, keep: usize) -> Result<usize, StoreError> {
        self.with(|c| {
            c.execute(
                "DELETE FROM mail_assist_run_log WHERE id IN (
                     SELECT id FROM mail_assist_run_log ORDER BY started_at DESC, id DESC LIMIT -1 OFFSET ?1)",
                [keep as i64],
            )
        })
    }
}
