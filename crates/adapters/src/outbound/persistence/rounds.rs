use chrono::{DateTime, Utc};
use pa_application::port::outbound::{RoundStore, StoreError, SuggestionStore};
use pa_domain::model::{RoundId, SuggestionId};
use pa_domain::round::{
    RefKind, Round, RoundOutcome, Suggestion, SuggestionKind, SuggestionRef, SuggestionStatus,
};
use rusqlite::types::Type;
use rusqlite::{OptionalExtension, Row, params};
use serde_json::{Value, json};

use super::SqliteStore;
use super::codec::{Id, decode_instant, encode_instant};

const ROUND_COLUMNS: &str = "id, started_at, ended_at, outcome, notes, tasks, suggestions, model";
const SUGGESTION_COLUMNS: &str =
    "id, round_id, created_at, kind, title, body, rationale, refs, status, status_at, feedback, snooze_until";

fn invalid(column: usize, name: &str) -> rusqlite::Error {
    rusqlite::Error::InvalidColumnType(column, name.into(), Type::Text)
}

fn to_round(row: &Row<'_>) -> rusqlite::Result<Round> {
    let outcome: String = row.get(3)?;
    let count = |i: usize| row.get::<_, i64>(i).map(|n| n as usize);
    Ok(Round {
        id: RoundId(row.get::<_, Id>(0)?.0),
        started_at: decode_instant(row.get(1)?),
        ended_at: decode_instant(row.get(2)?),
        outcome: RoundOutcome::from_name(&outcome).ok_or_else(|| invalid(3, "outcome"))?,
        notes: count(4)?,
        tasks: count(5)?,
        suggestions: count(6)?,
        model: row.get(7)?,
    })
}

fn encode_refs(refs: &[SuggestionRef]) -> String {
    Value::Array(
        refs.iter().map(|r| json!({ "kind": r.kind.name(), "path": r.path, "text": r.text })).collect(),
    )
    .to_string()
}

fn decode_refs(text: &str) -> Option<Vec<SuggestionRef>> {
    let parsed: Value = serde_json::from_str(text).ok()?;
    parsed
        .as_array()?
        .iter()
        .map(|r| {
            Some(SuggestionRef {
                kind: RefKind::from_name(r.get("kind")?.as_str()?)?,
                path: r.get("path")?.as_str()?.to_string(),
                text: r.get("text").and_then(Value::as_str).map(str::to_string),
            })
        })
        .collect()
}

fn to_suggestion(row: &Row<'_>) -> rusqlite::Result<Suggestion> {
    let kind: String = row.get(3)?;
    let refs: String = row.get(7)?;
    let status: String = row.get(8)?;
    let instant = |i: usize| row.get::<_, Option<i64>>(i).map(|at| at.map(decode_instant));
    Ok(Suggestion {
        id: SuggestionId(row.get::<_, Id>(0)?.0),
        round_id: RoundId(row.get::<_, Id>(1)?.0),
        created_at: decode_instant(row.get(2)?),
        kind: SuggestionKind::from_name(&kind).ok_or_else(|| invalid(3, "kind"))?,
        title: row.get(4)?,
        body: row.get(5)?,
        rationale: row.get(6)?,
        refs: decode_refs(&refs).ok_or_else(|| invalid(7, "refs"))?,
        status: SuggestionStatus::from_name(&status).ok_or_else(|| invalid(8, "status"))?,
        status_at: instant(9)?,
        feedback: row.get(10)?,
        snooze_until: instant(11)?,
    })
}

impl RoundStore for SqliteStore {
    fn record(&self, round: &Round, keep: usize) -> Result<(), StoreError> {
        self.atomic(|c| {
            c.execute(
                &format!("INSERT INTO rounds ({ROUND_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"),
                params![
                    Id(round.id.0),
                    encode_instant(round.started_at),
                    encode_instant(round.ended_at),
                    round.outcome.name(),
                    round.notes as i64,
                    round.tasks as i64,
                    round.suggestions as i64,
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

impl SuggestionStore for SqliteStore {
    fn save(&self, s: &Suggestion) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                &format!(
                    "INSERT INTO suggestions ({SUGGESTION_COLUMNS})
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                     ON CONFLICT (id) DO UPDATE SET
                         status = excluded.status, status_at = excluded.status_at,
                         feedback = excluded.feedback, snooze_until = excluded.snooze_until"
                ),
                params![
                    Id(s.id.0),
                    Id(s.round_id.0),
                    encode_instant(s.created_at),
                    s.kind.name(),
                    s.title,
                    s.body,
                    s.rationale,
                    encode_refs(&s.refs),
                    s.status.name(),
                    s.status_at.map(encode_instant),
                    s.feedback,
                    s.snooze_until.map(encode_instant)
                ],
            )
        })
        .map(drop)
    }

    fn find(&self, id: SuggestionId) -> Result<Option<Suggestion>, StoreError> {
        self.with(|c| {
            c.query_row(
                &format!("SELECT {SUGGESTION_COLUMNS} FROM suggestions WHERE id = ?1"),
                [Id(id.0)],
                to_suggestion,
            )
            .optional()
        })
    }

    fn all(&self) -> Result<Vec<Suggestion>, StoreError> {
        self.with(|c| {
            c.prepare(&format!(
                "SELECT {SUGGESTION_COLUMNS} FROM suggestions ORDER BY created_at DESC, rowid DESC"
            ))?
            .query_map([], to_suggestion)?
            .collect()
        })
    }

    fn unanswered(&self) -> Result<Vec<Suggestion>, StoreError> {
        self.with(|c| {
            c.prepare(&format!(
                "SELECT {SUGGESTION_COLUMNS} FROM suggestions WHERE status IN ('open', 'snoozed')
                 ORDER BY created_at DESC, rowid DESC"
            ))?
            .query_map([], to_suggestion)?
            .collect()
        })
    }
}
