use pa_application::port::outbound::{BlockedCallLog, StoreError};
use pa_domain::egress::{BlockedCall, BlockedKind};
use pa_domain::model::SessionId;
use rusqlite::{Row, params};

use super::SqliteStore;
use super::codec::{decode_instant, encode_instant};

fn to_blocked_call(row: &Row<'_>) -> rusqlite::Result<BlockedCall> {
    let kind: String = row.get(0)?;
    Ok(BlockedCall {
        kind: BlockedKind::from_name(&kind).ok_or(rusqlite::Error::InvalidColumnType(
            0,
            "kind".into(),
            rusqlite::types::Type::Text,
        ))?,
        target: row.get(1)?,
        arguments: row.get(2)?,
        session_id: row.get::<_, Option<String>>(3)?.map(SessionId),
        blocked_at: decode_instant(row.get(4)?),
    })
}

impl BlockedCallLog for SqliteStore {
    fn record(&self, call: &BlockedCall) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO blocked_calls (kind, target, arguments, session_id, blocked_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    call.kind.name(),
                    call.target,
                    call.arguments,
                    call.session_id.as_ref().map(|s| s.0.as_str()),
                    encode_instant(call.blocked_at)
                ],
            )
        })
        .map(drop)
    }

    fn all(&self) -> Result<Vec<BlockedCall>, StoreError> {
        self.with(|c| {
            c.prepare("SELECT kind, target, arguments, session_id, blocked_at FROM blocked_calls ORDER BY rowid DESC")?
                .query_map([], to_blocked_call)?
                .collect()
        })
    }

    fn erase_all(&self) -> Result<usize, StoreError> {
        self.with(|c| c.execute("DELETE FROM blocked_calls", []))
    }
}
