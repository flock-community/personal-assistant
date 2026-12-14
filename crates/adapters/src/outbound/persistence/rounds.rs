use chrono::{DateTime, Utc};
use pa_application::port::outbound::{BriefStore, RoundStore, StoreError};
use pa_domain::model::{RoundId, ScheduledTaskId, SessionId};
use pa_domain::round::{Round, RoundBrief, RoundOutcome, ScheduledTask, TaskFailure, TaskRun, Trigger};
use rusqlite::types::Type;
use rusqlite::{OptionalExtension, Row, params};

use super::SqliteStore;
use super::codec::{Id, decode_instant, encode_instant};

const ROUND_COLUMNS: &str = "id, started_at, ended_at, outcome, notes, tasks, events, mails, model";
const BRIEF_COLUMNS: &str = "round_id, written_at, text, fingerprint, from_mail, model";
const TASK_COLUMNS: &str =
    "id, prompt, trigger, query, wait_for_idle, scope, enabled, next_at, mark, attempts, created_at, name";
const RUN_COLUMNS: &str = "id, task_id, started_at, ended_at, outcome, session_id, model, failure";

fn to_task(row: &Row<'_>) -> rusqlite::Result<ScheduledTask> {
    let trigger: String = row.get(2)?;
    let query: Option<String> = row.get(3)?;
    let scope: String = row.get(5)?;
    Ok(ScheduledTask {
        id: ScheduledTaskId(row.get::<_, Id>(0)?.0),
        prompt: row.get(1)?,
        trigger: Trigger::from_name(&trigger, query.as_deref())
            .ok_or_else(|| rusqlite::Error::InvalidColumnType(2, "trigger".into(), Type::Text))?,
        wait_for_idle: row.get(4)?,
        scope: scope.split_whitespace().map(String::from).collect(),
        enabled: row.get(6)?,
        next_at: row.get::<_, Option<i64>>(7)?.map(decode_instant),
        mark: row.get(8)?,
        attempts: row.get(9)?,
        created_at: decode_instant(row.get(10)?),
        name: row.get(11)?,
    })
}

fn to_run(row: &Row<'_>) -> rusqlite::Result<TaskRun> {
    let outcome: String = row.get(4)?;
    Ok(TaskRun {
        id: RoundId(row.get::<_, Id>(0)?.0),
        task_id: ScheduledTaskId(row.get::<_, Id>(1)?.0),
        started_at: decode_instant(row.get(2)?),
        ended_at: decode_instant(row.get(3)?),
        outcome: RoundOutcome::from_name(&outcome)
            .ok_or_else(|| rusqlite::Error::InvalidColumnType(4, "outcome".into(), Type::Text))?,
        session_id: row.get::<_, Option<String>>(5)?.map(SessionId),
        model: row.get(6)?,
        failure: match row.get::<_, Option<String>>(7)? {
            Some(failure) => Some(
                TaskFailure::from_name(&failure)
                    .ok_or_else(|| rusqlite::Error::InvalidColumnType(7, "failure".into(), Type::Text))?,
            ),
            None => None,
        },
    })
}

fn to_round(row: &Row<'_>) -> rusqlite::Result<Round> {
    let outcome: String = row.get(3)?;
    let count = |i: usize| row.get::<_, i64>(i).map(|n| n as usize);
    Ok(Round {
        id: RoundId(row.get::<_, Id>(0)?.0),
        started_at: decode_instant(row.get(1)?),
        ended_at: decode_instant(row.get(2)?),
        outcome: RoundOutcome::from_name(&outcome)
            .ok_or_else(|| rusqlite::Error::InvalidColumnType(3, "outcome".into(), Type::Text))?,
        notes: count(4)?,
        tasks: count(5)?,
        events: count(6)?,
        mails: count(7)?,
        model: row.get(8)?,
    })
}

fn to_brief(row: &Row<'_>) -> rusqlite::Result<RoundBrief> {
    Ok(RoundBrief {
        round_id: RoundId(row.get::<_, Id>(0)?.0),
        written_at: decode_instant(row.get(1)?),
        text: row.get(2)?,
        fingerprint: row.get(3)?,
        from_mail: row.get(4)?,
        model: row.get(5)?,
    })
}

impl RoundStore for SqliteStore {
    fn record(&self, round: &Round, keep: usize) -> Result<(), StoreError> {
        self.atomic(|c| {
            c.execute(
                &format!("INSERT INTO rounds ({ROUND_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"),
                params![
                    Id(round.id.0),
                    encode_instant(round.started_at),
                    encode_instant(round.ended_at),
                    round.outcome.name(),
                    round.notes as i64,
                    round.tasks as i64,
                    round.events as i64,
                    round.mails as i64,
                    round.model
                ],
            )?;
            c.execute(
                "DELETE FROM rounds WHERE rowid IN (
                     SELECT rowid FROM rounds ORDER BY started_at DESC, rowid DESC LIMIT -1 OFFSET ?1)",
                [keep as i64],
            )?;
            Ok(())
        })
    }

    fn latest(&self, limit: usize) -> Result<Vec<Round>, StoreError> {
        self.with(|c| {
            c.prepare(&format!(
                "SELECT {ROUND_COLUMNS} FROM rounds ORDER BY started_at DESC, rowid DESC LIMIT ?1"
            ))?
            .query_map([limit as i64], to_round)?
            .collect()
        })
    }

    fn last_counted(&self) -> Result<Option<Round>, StoreError> {
        self.with(|c| {
            c.query_row(
                &format!(
                    "SELECT {ROUND_COLUMNS} FROM rounds WHERE outcome <> 'yielded'
                     ORDER BY started_at DESC, rowid DESC LIMIT 1"
                ),
                [],
                to_round,
            )
            .optional()
        })
    }

    fn watermark(&self, source: &str) -> Result<Option<DateTime<Utc>>, StoreError> {
        self.with(|c| {
            c.query_row("SELECT value FROM round_watermarks WHERE source = ?1", [source], |r| r.get(0))
                .optional()
        })
        .map(|micros| micros.map(decode_instant))
    }

    fn set_watermark(&self, source: &str, at: DateTime<Utc>) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO round_watermarks (source, value) VALUES (?1, ?2)
                 ON CONFLICT (source) DO UPDATE SET value = excluded.value",
                params![source, encode_instant(at)],
            )
        })
        .map(drop)
    }

    fn scheduled_tasks(&self) -> Result<Vec<ScheduledTask>, StoreError> {
        self.with(|c| {
            c.prepare(&format!("SELECT {TASK_COLUMNS} FROM scheduled_tasks ORDER BY created_at, rowid"))?
                .query_map([], to_task)?
                .collect()
        })
    }

    fn save_task(&self, task: &ScheduledTask) -> Result<(), StoreError> {
        let query = match &task.trigger {
            Trigger::Mail(query) => Some(query.as_str()),
            _ => None,
        };
        self.with(|c| {
            c.execute(
                &format!(
                    "INSERT INTO scheduled_tasks ({TASK_COLUMNS})
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                     ON CONFLICT (id) DO UPDATE SET name = excluded.name, prompt = excluded.prompt,
                         trigger = excluded.trigger, query = excluded.query,
                         wait_for_idle = excluded.wait_for_idle, scope = excluded.scope, enabled = excluded.enabled,
                         next_at = excluded.next_at, mark = excluded.mark, attempts = excluded.attempts"
                ),
                params![
                    Id(task.id.0),
                    task.prompt,
                    task.trigger.name(),
                    query,
                    task.wait_for_idle,
                    task.scope.join(" "),
                    task.enabled,
                    task.next_at.map(encode_instant),
                    task.mark,
                    task.attempts,
                    encode_instant(task.created_at),
                    task.name
                ],
            )
        })
        .map(drop)
    }

    fn delete_task(&self, id: ScheduledTaskId) -> Result<(), StoreError> {
        self.with(|c| c.execute("DELETE FROM scheduled_tasks WHERE id = ?1", [Id(id.0)])).map(drop)
    }

    fn record_task_run(&self, run: &TaskRun, keep: usize) -> Result<(), StoreError> {
        self.atomic(|c| {
            c.execute(
                &format!("INSERT INTO task_runs ({RUN_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"),
                params![
                    Id(run.id.0),
                    Id(run.task_id.0),
                    encode_instant(run.started_at),
                    encode_instant(run.ended_at),
                    run.outcome.name(),
                    run.session_id.as_ref().map(|id| &id.0),
                    run.model,
                    run.failure.map(TaskFailure::name)
                ],
            )?;
            c.execute(
                "DELETE FROM task_runs WHERE rowid IN (
                     SELECT rowid FROM task_runs ORDER BY started_at DESC, rowid DESC LIMIT -1 OFFSET ?1)",
                [keep as i64],
            )?;
            Ok(())
        })
    }

    fn task_runs(&self) -> Result<Vec<TaskRun>, StoreError> {
        self.with(|c| {
            c.prepare(&format!("SELECT {RUN_COLUMNS} FROM task_runs ORDER BY started_at DESC, rowid DESC"))?
                .query_map([], to_run)?
                .collect()
        })
    }
}

impl BriefStore for SqliteStore {
    fn save_brief(&self, brief: &RoundBrief, keep: usize) -> Result<(), StoreError> {
        self.atomic(|c| {
            c.execute(
                &format!("INSERT INTO round_briefs ({BRIEF_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6)"),
                params![
                    Id(brief.round_id.0),
                    encode_instant(brief.written_at),
                    brief.text,
                    brief.fingerprint,
                    brief.from_mail,
                    brief.model
                ],
            )?;
            c.execute(
                "DELETE FROM round_briefs WHERE rowid IN (
                     SELECT rowid FROM round_briefs ORDER BY written_at DESC, rowid DESC LIMIT -1 OFFSET ?1)",
                [keep as i64],
            )?;
            Ok(())
        })
    }

    fn latest_brief(&self) -> Result<Option<RoundBrief>, StoreError> {
        self.with(|c| {
            c.query_row(
                &format!(
                    "SELECT {BRIEF_COLUMNS} FROM round_briefs ORDER BY written_at DESC, rowid DESC LIMIT 1"
                ),
                [],
                to_brief,
            )
            .optional()
        })
    }

    fn briefs(&self) -> Result<Vec<RoundBrief>, StoreError> {
        self.with(|c| {
            c.prepare(&format!(
                "SELECT {BRIEF_COLUMNS} FROM round_briefs ORDER BY written_at DESC, rowid DESC"
            ))?
            .query_map([], to_brief)?
            .collect()
        })
    }
}
