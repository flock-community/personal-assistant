use pa_application::port::outbound::{DelegationStore, StoreError};
use pa_domain::delegation::{Agent, Delegation, DelegationState, Step, StepKind};
use pa_domain::model::{DelegationId, SessionId};
use rusqlite::types::Type;
use rusqlite::{Row, params};

use super::SqliteStore;
use super::codec::{Id, decode_instant, encode_instant};

fn invalid(column: usize, name: &str) -> rusqlite::Error {
    rusqlite::Error::InvalidColumnType(column, name.into(), Type::Text)
}

fn to_delegation(row: &Row<'_>) -> rusqlite::Result<Delegation> {
    let (agent, state): (Option<String>, String) = (row.get(3)?, row.get(6)?);
    Ok(Delegation {
        id: DelegationId(row.get::<_, Id>(0)?.0),
        session_id: row.get::<_, Option<String>>(1)?.map(SessionId),
        source: row.get(2)?,
        agent: agent.map(|id| Agent::from_id(&id).ok_or_else(|| invalid(3, "agent"))).transpose()?,
        folder: row.get(4)?,
        brief: row.get(5)?,
        state: DelegationState::from_name(&state).ok_or_else(|| invalid(6, "state"))?,
        branch: row.get(7)?,
        changes: row.get(8)?,
        result: row.get(9)?,
        created_at: decode_instant(row.get(10)?),
        started_at: row.get::<_, Option<i64>>(11)?.map(decode_instant),
        ended_at: row.get::<_, Option<i64>>(12)?.map(decode_instant),
    })
}

impl DelegationStore for SqliteStore {
    fn save_delegation(&self, d: &Delegation) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO delegations (id, session_id, source, agent, folder, brief, state, branch, changes, result,
                                          created_at, started_at, ended_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                 ON CONFLICT (id) DO UPDATE SET session_id = excluded.session_id, source = excluded.source,
                     agent = excluded.agent, folder = excluded.folder, brief = excluded.brief, state = excluded.state,
                     branch = excluded.branch, changes = excluded.changes, result = excluded.result,
                     started_at = excluded.started_at, ended_at = excluded.ended_at",
                params![
                    Id(d.id.0),
                    d.session_id.as_ref().map(|id| &id.0),
                    d.source,
                    d.agent.map(Agent::id),
                    d.folder,
                    d.brief,
                    d.state.name(),
                    d.branch,
                    d.changes,
                    d.result,
                    encode_instant(d.created_at),
                    d.started_at.map(encode_instant),
                    d.ended_at.map(encode_instant),
                ],
            )
        })
        .map(drop)
    }

    fn delegations(&self) -> Result<Vec<Delegation>, StoreError> {
        self.with(|c| {
            c.prepare(
                "SELECT id, session_id, source, agent, folder, brief, state, branch, changes, result, created_at,
                        started_at, ended_at
                 FROM delegations ORDER BY rowid",
            )?
            .query_map([], to_delegation)?
            .collect()
        })
    }

    fn delete_delegation(&self, id: DelegationId) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute("DELETE FROM delegation_steps WHERE delegation_id = ?1", [Id(id.0)])?;
            c.execute("DELETE FROM delegations WHERE id = ?1", [Id(id.0)])
        })
        .map(drop)
    }

    fn add_step(&self, id: DelegationId, step: &Step) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO delegation_steps (delegation_id, at, kind, text) VALUES (?1, ?2, ?3, ?4)",
                params![Id(id.0), encode_instant(step.at), step.kind.name(), step.text],
            )
        })
        .map(drop)
    }

    fn steps(&self, id: DelegationId) -> Result<Vec<Step>, StoreError> {
        self.with(|c| {
            c.prepare("SELECT at, kind, text FROM delegation_steps WHERE delegation_id = ?1 ORDER BY rowid")?
                .query_map([Id(id.0)], |row| {
                    let kind: String = row.get(1)?;
                    Ok(Step {
                        at: decode_instant(row.get(0)?),
                        kind: StepKind::from_name(&kind).ok_or_else(|| invalid(1, "kind"))?,
                        text: row.get(2)?,
                    })
                })?
                .collect()
        })
    }
}
