use chrono::NaiveDate;
use pa_application::port::outbound::{MatterStore, MatterSweep, StoreError, SweepOutcome};
use pa_domain::matter::{
    ItemKind, Matter, MatterAct, MatterAnswer, MatterOption, MatterSource, MatterState, SeenItem,
};
use pa_domain::model::MatterId;
use rusqlite::types::Type;
use rusqlite::{OptionalExtension, Row, params};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::SqliteStore;
use super::codec::{Id, decode_instant, encode_instant};

const COLUMNS: &str = "id, title, context, sources, waiting_for, options, recommended, reason, due, ends, state, \
                       opened_at, closed_at, answer, outcome";

#[derive(Serialize, Deserialize)]
struct SourceJson {
    kind: String,
    key: String,
    label: String,
    target: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct OptionJson {
    label: String,
    consequence: String,
    act: String,
    days: i64,
}

#[derive(Serialize, Deserialize)]
struct AnswerJson {
    option: Option<usize>,
    text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

fn invalid(column: usize, name: &str) -> rusqlite::Error {
    rusqlite::Error::InvalidColumnType(column, name.into(), Type::Text)
}

fn json<T: DeserializeOwned>(row: &Row<'_>, column: usize, name: &str) -> rusqlite::Result<T> {
    serde_json::from_str(&row.get::<_, String>(column)?).map_err(|_| invalid(column, name))
}

fn encode(value: &impl Serialize) -> rusqlite::Result<String> {
    serde_json::to_string(value).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

fn to_matter(row: &Row<'_>) -> rusqlite::Result<Matter> {
    let sources: Vec<SourceJson> = json(row, 3, "sources")?;
    let options: Vec<OptionJson> = json(row, 5, "options")?;
    let due: Option<String> = row.get(8)?;
    let state: String = row.get(10)?;
    let answer: Option<String> = row.get(13)?;
    Ok(Matter {
        id: MatterId(row.get::<_, Id>(0)?.0),
        title: row.get(1)?,
        context: row.get(2)?,
        sources: sources
            .into_iter()
            .map(|s| {
                let kind = ItemKind::from_name(&s.kind).ok_or_else(|| invalid(3, "sources"))?;
                Ok(MatterSource { kind, key: s.key, label: s.label, target: s.target })
            })
            .collect::<rusqlite::Result<_>>()?,
        waiting_for: row.get(4)?,
        options: options
            .into_iter()
            .map(|o| MatterOption {
                label: o.label,
                consequence: o.consequence,
                act: MatterAct::from_name(&o.act, o.days),
            })
            .collect(),
        recommended: row.get::<_, Option<i64>>(6)?.and_then(|index| usize::try_from(index).ok()),
        reason: row.get(7)?,
        due: due.map(|day| day.parse::<NaiveDate>().map_err(|_| invalid(8, "due"))).transpose()?,
        ends: row.get::<_, Option<i64>>(9)?.map(decode_instant),
        state: MatterState::from_name(&state).ok_or_else(|| invalid(10, "state"))?,
        opened_at: decode_instant(row.get(11)?),
        closed_at: row.get::<_, Option<i64>>(12)?.map(decode_instant),
        answer: answer
            .map(|answer| serde_json::from_str::<AnswerJson>(&answer).map_err(|_| invalid(13, "answer")))
            .transpose()?
            .map(|answer| MatterAnswer { option: answer.option, text: answer.text, message: answer.message }),
        outcome: row.get(14)?,
    })
}

impl MatterStore for SqliteStore {
    fn matters(&self) -> Result<Vec<Matter>, StoreError> {
        self.with(|c| {
            c.prepare(&format!("SELECT {COLUMNS} FROM matters ORDER BY opened_at, rowid"))?
                .query_map([], to_matter)?
                .collect()
        })
    }

    fn save_matter(&self, matter: &Matter, keep: usize) -> Result<(), StoreError> {
        self.atomic(|c| {
            let sources: Vec<SourceJson> = matter
                .sources
                .iter()
                .map(|s| SourceJson {
                    kind: s.kind.name().into(),
                    key: s.key.clone(),
                    label: s.label.clone(),
                    target: s.target.clone(),
                })
                .collect();
            let options: Vec<OptionJson> = matter
                .options
                .iter()
                .map(|o| OptionJson {
                    label: o.label.clone(),
                    consequence: o.consequence.clone(),
                    act: o.act.name().into(),
                    days: o.act.days(),
                })
                .collect();
            let answer = matter
                .answer
                .as_ref()
                .map(|a| {
                    encode(&AnswerJson { option: a.option, text: a.text.clone(), message: a.message.clone() })
                })
                .transpose()?;
            c.execute(
                &format!(
                    "INSERT INTO matters ({COLUMNS})
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                     ON CONFLICT (id) DO UPDATE SET state = excluded.state, closed_at = excluded.closed_at,
                         answer = excluded.answer, outcome = excluded.outcome"
                ),
                params![
                    Id(matter.id.0),
                    matter.title,
                    matter.context,
                    encode(&sources)?,
                    matter.waiting_for,
                    encode(&options)?,
                    matter.recommended.map(|index| index as i64),
                    matter.reason,
                    matter.due.map(|day| day.to_string()),
                    matter.ends.map(encode_instant),
                    matter.state.name(),
                    encode_instant(matter.opened_at),
                    matter.closed_at.map(encode_instant),
                    answer,
                    matter.outcome
                ],
            )?;
            c.execute(
                "DELETE FROM matters WHERE rowid IN (
                     SELECT rowid FROM matters WHERE state <> 'open'
                     ORDER BY closed_at DESC, rowid DESC LIMIT -1 OFFSET ?1)",
                [keep as i64],
            )?;
            Ok(())
        })
    }

    fn seen_items(&self) -> Result<Vec<SeenItem>, StoreError> {
        self.with(|c| {
            c.prepare("SELECT key, content, since, asked, muted FROM matter_items")?
                .query_map([], |row| {
                    Ok(SeenItem {
                        key: row.get(0)?,
                        content: row.get(1)?,
                        since: decode_instant(row.get(2)?),
                        asked: row.get(3)?,
                        muted: row.get(4)?,
                    })
                })?
                .collect()
        })
    }

    fn save_seen(&self, item: &SeenItem) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT OR REPLACE INTO matter_items (key, content, since, asked, muted) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![item.key, item.content, encode_instant(item.since), item.asked, item.muted],
            )
        })
        .map(drop)
    }

    fn forget_seen(&self, key: &str) -> Result<(), StoreError> {
        self.with(|c| c.execute("DELETE FROM matter_items WHERE key = ?1", [key])).map(drop)
    }

    fn record_sweep(&self, sweep: &MatterSweep) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT OR REPLACE INTO matter_sweep (id, at, outcome, read, raised) VALUES (1, ?1, ?2, ?3, ?4)",
                params![
                    encode_instant(sweep.at),
                    sweep.outcome.name(),
                    sweep.read as i64,
                    sweep.raised as i64
                ],
            )
        })
        .map(drop)
    }

    fn last_sweep(&self) -> Result<Option<MatterSweep>, StoreError> {
        self.with(|c| {
            c.query_row("SELECT at, outcome, read, raised FROM matter_sweep", [], |row| {
                let outcome: String = row.get(1)?;
                Ok(MatterSweep {
                    at: decode_instant(row.get(0)?),
                    outcome: SweepOutcome::from_name(&outcome).ok_or_else(|| invalid(1, "outcome"))?,
                    read: row.get::<_, i64>(2)? as usize,
                    raised: row.get::<_, i64>(3)? as usize,
                })
            })
            .optional()
        })
    }
}
