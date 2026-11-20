use chrono::{DateTime, Utc};
use pa_domain::model::{FactId, MessageId, ProjectId, RelationId, SubtaskId, TaskId, ThreadId};
use rusqlite::ToSql;
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, ValueRef};
use uuid::Uuid;

/// Instants are stored as epoch microseconds in an INTEGER column.
pub(super) fn encode_instant(at: DateTime<Utc>) -> i64 {
    at.timestamp_micros()
}

pub(super) fn decode_instant(micros: i64) -> DateTime<Utc> {
    DateTime::from_timestamp_micros(micros).unwrap_or_default()
}

/// Embeddings are little-endian f32 arrays, the layout sqlite-vec reads.
pub(super) fn encode_embedding(embedding: &[f32]) -> Vec<u8> {
    embedding.iter().flat_map(|value| value.to_le_bytes()).collect()
}

pub(super) fn decode_embedding(bytes: &[u8]) -> Vec<f32> {
    bytes.as_chunks::<4>().0.iter().map(|chunk| f32::from_le_bytes(*chunk)).collect()
}

/// A UUID column, stored as the lowercase hyphenated text the Kotlin backend wrote.
pub(super) struct Id(pub Uuid);

impl ToSql for Id {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::from(self.0.to_string()))
    }
}

impl FromSql for Id {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let text = value.as_str()?;
        Uuid::parse_str(text).map(Id).map_err(|e| FromSqlError::Other(Box::new(e)))
    }
}

pub(super) fn fact_id(id: Id) -> FactId {
    FactId(id.0)
}

pub(super) fn message_id(id: Id) -> MessageId {
    MessageId(id.0)
}

pub(super) fn thread_id(id: Id) -> ThreadId {
    ThreadId(id.0)
}

pub(super) fn relation_id(id: Id) -> RelationId {
    RelationId(id.0)
}

pub(super) fn project_id(id: Id) -> ProjectId {
    ProjectId(id.0)
}

pub(super) fn task_id(id: Id) -> TaskId {
    TaskId(id.0)
}

pub(super) fn subtask_id(id: Id) -> SubtaskId {
    SubtaskId(id.0)
}

/// A list of ids in one column, space-separated.
pub(super) fn join_ids<T: std::fmt::Display>(ids: &[T]) -> String {
    ids.iter().map(ToString::to_string).collect::<Vec<_>>().join(" ")
}

pub(super) fn split_ids(text: &str) -> Vec<Uuid> {
    text.split(' ').filter(|s| !s.is_empty()).filter_map(|s| Uuid::parse_str(s).ok()).collect()
}
