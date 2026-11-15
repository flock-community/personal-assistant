use chrono::{DateTime, Utc};
use pa_application::port::outbound::{BriefStore, RoundStore, StoreError};
use pa_domain::model::RoundId;
use pa_domain::round::{Round, RoundBrief, RoundOutcome};
use rusqlite::types::Type;
use rusqlite::{OptionalExtension, Row, params};

use super::SqliteStore;
use super::codec::{Id, decode_instant, encode_instant};

const ROUND_COLUMNS: &str = "id, started_at, ended_at, outcome, notes, tasks, events, mails, model";
const BRIEF_COLUMNS: &str = "round_id, written_at, text, fingerprint, from_mail, model";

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
