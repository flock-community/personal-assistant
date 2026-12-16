use std::collections::HashSet;

use chrono::{DateTime, Utc};
use pa_application::port::outbound::{MailInboxRunStore, StoreError};
use pa_domain::mail::{
    AppliedAct, AppliedDraft, AppliedInform, InboxRowClosed, InboxRowState, InboxRun, InboxRunMail,
    InboxRunOrigin, MailRunOutcome, ProposedAct,
};
use pa_domain::model::TaskId;
use rusqlite::types::Type;
use rusqlite::{OptionalExtension, Row, params};

use super::SqliteStore;
use super::codec::{decode_instant, encode_instant};

const RUN_COLUMNS: &str = "id, origin, started_at, ended_at, outcome, summary, older_not_read";
const MAIL_COLUMNS: &str = "mail_id, run_id, thread_id, position, state, closed_as, closed_at, waiting_for";

fn invalid(column: usize, name: &str) -> rusqlite::Error {
    rusqlite::Error::InvalidColumnType(column, name.into(), Type::Text)
}

fn to_run(row: &Row<'_>) -> rusqlite::Result<InboxRun> {
    let origin: String = row.get(1)?;
    let outcome: Option<String> = row.get(4)?;
    Ok(InboxRun {
        id: row.get(0)?,
        origin: InboxRunOrigin::from_name(&origin).ok_or_else(|| invalid(1, "origin"))?,
        started_at: decode_instant(row.get(2)?),
        ended_at: row.get::<_, Option<i64>>(3)?.map(decode_instant),
        outcome: outcome
            .map(|o| MailRunOutcome::from_name(&o).ok_or_else(|| invalid(4, "outcome")))
            .transpose()?,
        summary: row.get(5)?,
        older_not_read: row.get(6)?,
    })
}

fn to_mail(row: &Row<'_>) -> rusqlite::Result<InboxRunMail> {
    let state: String = row.get(4)?;
    let closed: Option<String> = row.get(5)?;
    Ok(InboxRunMail {
        mail_id: row.get(0)?,
        run_id: row.get(1)?,
        thread_id: row.get(2)?,
        position: row.get(3)?,
        state: InboxRowState::from_name(&state).ok_or_else(|| invalid(4, "state"))?,
        closed_as: closed
            .map(|c| InboxRowClosed::from_name(&c).ok_or_else(|| invalid(5, "closed_as")))
            .transpose()?,
        closed_at: row.get::<_, Option<i64>>(6)?.map(decode_instant),
        waiting_for: row.get(7)?,
    })
}

fn to_act(row: &Row<'_>) -> rusqlite::Result<AppliedAct> {
    let act: String = row.get(1)?;
    let task: String = row.get(2)?;
    Ok(AppliedAct {
        mail_id: row.get(0)?,
        act: ProposedAct::from_name(&act).ok_or_else(|| invalid(1, "act"))?,
        task_id: TaskId(task.parse().map_err(|_| invalid(2, "task_id"))?),
        applied_at: decode_instant(row.get(3)?),
    })
}

impl MailInboxRunStore for SqliteStore {
    fn start(
        &self,
        origin: InboxRunOrigin,
        at: DateTime<Utc>,
        older_not_read: bool,
    ) -> Result<i64, StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO mail_inbox_runs (origin, started_at, older_not_read) VALUES (?1, ?2, ?3)",
                params![origin.name(), encode_instant(at), older_not_read],
            )?;
            Ok(c.last_insert_rowid())
        })
    }

    fn end(
        &self,
        id: i64,
        outcome: MailRunOutcome,
        summary: Option<&str>,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "UPDATE mail_inbox_runs SET ended_at = ?2, outcome = ?3, summary = ?4 WHERE id = ?1",
                params![id, encode_instant(at), outcome.name(), summary],
            )
        })
        .map(drop)
    }

    fn add_mail(&self, mail: &InboxRunMail) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                &format!(
                    "INSERT OR IGNORE INTO mail_inbox_run_mails ({MAIL_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"
                ),
                params![
                    mail.mail_id,
                    mail.run_id,
                    mail.thread_id,
                    mail.position,
                    mail.state.name(),
                    mail.closed_as.map(InboxRowClosed::name),
                    mail.closed_at.map(encode_instant),
                    mail.waiting_for
                ],
            )
        })
        .map(drop)
    }

    fn taken(&self) -> Result<HashSet<String>, StoreError> {
        self.with(|c| {
            c.prepare("SELECT mail_id FROM mail_inbox_run_mails")?.query_map([], |row| row.get(0))?.collect()
        })
    }

    fn latest(&self) -> Result<Option<InboxRun>, StoreError> {
        self.with(|c| {
            c.query_row(
                // A run that took no mail leaves no report: the latest one with mails is shown.
                &format!(
                    "SELECT {RUN_COLUMNS} FROM mail_inbox_runs r
                     WHERE EXISTS (SELECT 1 FROM mail_inbox_run_mails m WHERE m.run_id = r.id)
                     ORDER BY id DESC LIMIT 1"
                ),
                [],
                to_run,
            )
            .optional()
        })
    }

    fn mails(&self) -> Result<Vec<InboxRunMail>, StoreError> {
        self.with(|c| {
            c.prepare(&format!("SELECT {MAIL_COLUMNS} FROM mail_inbox_run_mails ORDER BY run_id, position"))?
                .query_map([], to_mail)?
                .collect()
        })
    }

    fn runs(&self) -> Result<Vec<InboxRun>, StoreError> {
        self.with(|c| {
            c.prepare(&format!("SELECT {RUN_COLUMNS} FROM mail_inbox_runs ORDER BY id"))?
                .query_map([], to_run)?
                .collect()
        })
    }

    fn trim_runs(&self, keep: usize) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "UPDATE mail_inbox_runs SET summary = NULL WHERE summary IS NOT NULL
                 AND id NOT IN (SELECT id FROM mail_inbox_runs
                                WHERE id IN (SELECT run_id FROM mail_inbox_run_mails) ORDER BY id DESC LIMIT ?1)",
                [keep as i64],
            )
        })
        .map(drop)
    }

    fn clear_summaries(&self) -> Result<(), StoreError> {
        self.with(|c| c.execute("UPDATE mail_inbox_runs SET summary = NULL", [])).map(drop)
    }

    fn close(
        &self,
        mail_id: &str,
        closed: Option<InboxRowClosed>,
        at: DateTime<Utc>,
    ) -> Result<bool, StoreError> {
        self.with(|c| {
            let changed = match closed {
                Some(closed) => {
                    // Keep and Skip never overwrite an archive, an apply or a report as spam; only Undo does. Archive replaces
                    // any of them, and a report as spam replaces an archive or a report: an apply keeps its Tasks.
                    c.execute(
                        "UPDATE mail_inbox_run_mails SET closed_as = ?2, closed_at = ?3 WHERE mail_id = ?1
                         AND (?2 = 'archived' OR closed_as IS NULL OR closed_as NOT IN ('archived', 'applied', 'spam')
                              OR (?2 = 'spam' AND closed_as IN ('archived', 'spam')))
                         AND (?2 != 'gone' OR closed_as IS NULL)",
                        params![mail_id, closed.name(), encode_instant(at)],
                    )?;
                    c.query_row(
                        "SELECT count(*) FROM mail_inbox_run_mails WHERE mail_id = ?1",
                        [mail_id],
                        |r| r.get::<_, i64>(0),
                    )? as usize
                }
                None => {
                    c.execute(
                        "UPDATE mail_inbox_run_mails SET closed_as = NULL, closed_at = NULL
                         WHERE mail_id = ?1 AND closed_as IN ('archived', 'applied', 'spam')",
                        [mail_id],
                    )?;
                    c.query_row(
                        "SELECT count(*) FROM mail_inbox_run_mails WHERE mail_id = ?1",
                        [mail_id],
                        |r| r.get::<_, i64>(0),
                    )? as usize
                }
            };
            Ok(changed > 0)
        })
    }

    fn add_act(&self, act: &AppliedAct) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO mail_inbox_run_acts (mail_id, act, task_id, applied_at) VALUES (?1, ?2, ?3, ?4)",
                params![
                    act.mail_id,
                    act.act.name(),
                    act.task_id.0.to_string(),
                    encode_instant(act.applied_at)
                ],
            )
        })
        .map(drop)
    }

    fn acts(&self) -> Result<Vec<AppliedAct>, StoreError> {
        self.with(|c| {
            c.prepare("SELECT mail_id, act, task_id, applied_at FROM mail_inbox_run_acts ORDER BY id")?
                .query_map([], to_act)?
                .collect()
        })
    }

    fn remove_act(&self, mail_id: &str, task_id: TaskId) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "DELETE FROM mail_inbox_run_acts WHERE mail_id = ?1 AND task_id = ?2",
                params![mail_id, task_id.0.to_string()],
            )
        })
        .map(drop)
    }

    fn add_draft(&self, draft: &AppliedDraft) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT OR REPLACE INTO mail_inbox_run_drafts (mail_id, body, created, applied_at) VALUES (?1, ?2, ?3, ?4)",
                params![draft.mail_id, draft.body, draft.created, encode_instant(draft.applied_at)],
            )
        })
        .map(drop)
    }

    fn add_inform(&self, inform: &AppliedInform) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO mail_inbox_run_informs (mail_id, note, written, created, applied_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    inform.mail_id,
                    inform.note,
                    inform.written,
                    inform.created,
                    encode_instant(inform.applied_at)
                ],
            )
        })
        .map(drop)
    }

    fn drafts(&self) -> Result<Vec<AppliedDraft>, StoreError> {
        self.with(|c| {
            c.prepare("SELECT mail_id, body, created, applied_at FROM mail_inbox_run_drafts")?
                .query_map([], |r| {
                    Ok(AppliedDraft {
                        mail_id: r.get(0)?,
                        body: r.get(1)?,
                        created: r.get(2)?,
                        applied_at: decode_instant(r.get(3)?),
                    })
                })?
                .collect()
        })
    }

    fn informs(&self) -> Result<Vec<AppliedInform>, StoreError> {
        self.with(|c| {
            c.prepare("SELECT mail_id, note, written, created, applied_at FROM mail_inbox_run_informs")?
                .query_map([], |row| {
                    Ok(AppliedInform {
                        mail_id: row.get(0)?,
                        note: row.get(1)?,
                        written: row.get(2)?,
                        created: row.get(3)?,
                        applied_at: decode_instant(row.get(4)?),
                    })
                })?
                .collect()
        })
    }

    fn remove_draft(&self, mail_id: &str) -> Result<(), StoreError> {
        self.with(|c| c.execute("DELETE FROM mail_inbox_run_drafts WHERE mail_id = ?1", [mail_id])).map(drop)
    }

    fn remove_inform(&self, mail_id: &str) -> Result<(), StoreError> {
        self.with(|c| c.execute("DELETE FROM mail_inbox_run_informs WHERE mail_id = ?1", [mail_id])).map(drop)
    }
}
