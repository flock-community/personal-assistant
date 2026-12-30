use pa_application::port::outbound::{ChoreStore, StoreError};
use pa_domain::chore::{Chore, ChoreState, ChoreStep, Outcome, Point, Source, StepAction, StepState};
use pa_domain::model::{ApprovalId, ChoreId, MessageId, SessionId};
use rusqlite::types::Type;
use rusqlite::{Row, params};
use serde::{Deserialize, Serialize};

use super::SqliteStore;
use super::codec::{Id, decode_instant, encode_instant};

fn invalid(column: usize, name: &str) -> rusqlite::Error {
    rusqlite::Error::InvalidColumnType(column, name.into(), Type::Text)
}

#[derive(Serialize, Deserialize)]
struct HitJson {
    place: String,
    id: String,
    title: String,
    from: String,
    day: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct PointJson {
    text: String,
    passages: Vec<usize>,
}

/// The `outcome` column.
#[derive(Serialize, Deserialize)]
struct OutcomeJson {
    hits: Vec<HitJson>,
    passages: Vec<String>,
    cut: bool,
    points: Vec<PointJson>,
    left_out: usize,
    summary: Option<String>,
}

fn outcome_to_json(outcome: &Outcome) -> String {
    let outcome = outcome.clone();
    let hits = outcome.hits.into_iter().map(|hit| HitJson {
        place: hit.place,
        id: hit.id,
        title: hit.title,
        from: hit.from,
        day: hit.day.map(|day| day.to_string()),
    });
    let points = outcome.points.into_iter().map(|p| PointJson { text: p.text, passages: p.passages });
    let json = OutcomeJson {
        hits: hits.collect(),
        passages: outcome.passages,
        cut: outcome.cut,
        points: points.collect(),
        left_out: outcome.left_out,
        summary: outcome.summary,
    };
    serde_json::to_string(&json).expect("strings, numbers and lists are JSON")
}

fn outcome_from_json(json: &str) -> Option<Outcome> {
    let json: OutcomeJson = serde_json::from_str(json).ok()?;
    let hits = json.hits.into_iter().map(|hit| Source {
        place: hit.place,
        id: hit.id,
        title: hit.title,
        from: hit.from,
        day: hit.day.and_then(|day| day.parse().ok()),
    });
    Some(Outcome {
        hits: hits.collect(),
        passages: json.passages,
        cut: json.cut,
        points: json.points.into_iter().map(|p| Point { text: p.text, passages: p.passages }).collect(),
        left_out: json.left_out,
        summary: json.summary,
    })
}

fn to_chore(row: &Row<'_>) -> rusqlite::Result<Chore> {
    let accounts: String = row.get(6)?;
    let state: String = row.get(7)?;
    Ok(Chore {
        id: ChoreId(row.get::<_, Id>(0)?.0),
        session_id: SessionId(row.get(1)?),
        reply_id: MessageId(row.get::<_, Id>(2)?.0),
        approval_id: ApprovalId(row.get::<_, Id>(3)?.0),
        question: row.get(4)?,
        notes: row.get(5)?,
        accounts: accounts.split_whitespace().map(String::from).collect(),
        state: ChoreState::from_name(&state).ok_or_else(|| invalid(7, "state"))?,
        worked_ms: row.get::<_, i64>(8)?.unsigned_abs(),
        created_at: decode_instant(row.get(9)?),
        ended_at: row.get::<_, Option<i64>>(10)?.map(decode_instant),
    })
}

fn to_step(row: &Row<'_>) -> rusqlite::Result<ChoreStep> {
    let kind: String = row.get(1)?;
    let text = |column: usize| row.get::<_, Option<String>>(column).map(Option::unwrap_or_default);
    let (state, outcome): (String, String) = (row.get(7)?, row.get(9)?);
    Ok(ChoreStep {
        position: row.get::<_, i64>(0)? as usize,
        action: match kind.as_str() {
            "choose" => StepAction::Choose,
            "search" => StepAction::Search { place: text(2)?, phrase: text(3)? },
            "read" => StepAction::Read(Source {
                place: text(2)?,
                id: text(3)?,
                title: text(4)?,
                from: text(5)?,
                day: text(6)?.parse().ok(),
            }),
            "look_again" => StepAction::LookAgain,
            "points" => StepAction::Points,
            "summary" => StepAction::Summary,
            _ => return Err(invalid(1, "kind")),
        },
        state: StepState::from_name(&state).ok_or_else(|| invalid(7, "state"))?,
        tries: row.get(8)?,
        outcome: outcome_from_json(&outcome).ok_or_else(|| invalid(9, "outcome"))?,
    })
}

impl ChoreStore for SqliteStore {
    fn save_chore(&self, chore: &Chore) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO chores (id, session_id, reply_id, approval_id, question, notes, accounts, state, worked_ms, created_at, ended_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT (id) DO UPDATE SET state = excluded.state, worked_ms = excluded.worked_ms, ended_at = excluded.ended_at",
                params![
                    Id(chore.id.0),
                    chore.session_id.0,
                    Id(chore.reply_id.0),
                    Id(chore.approval_id.0),
                    chore.question,
                    chore.notes,
                    chore.accounts.join(" "),
                    chore.state.name(),
                    chore.worked_ms as i64,
                    encode_instant(chore.created_at),
                    chore.ended_at.map(encode_instant),
                ],
            )
        })
        .map(drop)
    }

    fn chores(&self) -> Result<Vec<Chore>, StoreError> {
        self.with(|c| {
            c.prepare(
                "SELECT id, session_id, reply_id, approval_id, question, notes, accounts, state, worked_ms, created_at, ended_at
                 FROM chores ORDER BY rowid",
            )?
            .query_map([], to_chore)?
            .collect()
        })
    }

    fn save_steps(&self, id: ChoreId, steps: &[ChoreStep]) -> Result<(), StoreError> {
        self.atomic(|c| {
            for step in steps {
                let (kind, about) = match &step.action {
                    StepAction::Choose => ("choose", None),
                    StepAction::Search { place, phrase } => {
                        let about = Source { place: place.clone(), id: phrase.clone(), ..Source::default() };
                        ("search", Some(about))
                    }
                    StepAction::Read(source) => ("read", Some(source.clone())),
                    StepAction::LookAgain => ("look_again", None),
                    StepAction::Points => ("points", None),
                    StepAction::Summary => ("summary", None),
                };
                let about = about.as_ref();
                c.execute(
                    "INSERT OR REPLACE INTO chore_steps (chore_id, position, kind, place, target, title, sender, day, state, tries, outcome)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        Id(id.0),
                        step.position as i64,
                        kind,
                        about.map(|a| &a.place),
                        about.map(|a| &a.id),
                        about.map(|a| &a.title),
                        about.map(|a| &a.from),
                        about.and_then(|a| a.day).map(|day| day.to_string()),
                        step.state.name(),
                        step.tries,
                        outcome_to_json(&step.outcome),
                    ],
                )?;
            }
            Ok(())
        })
    }

    fn chore_steps(&self, id: ChoreId) -> Result<Vec<ChoreStep>, StoreError> {
        self.with(|c| {
            c.prepare(
                "SELECT position, kind, place, target, title, sender, day, state, tries, outcome
                 FROM chore_steps WHERE chore_id = ?1 ORDER BY position",
            )?
            .query_map([Id(id.0)], to_step)?
            .collect()
        })
    }
}
