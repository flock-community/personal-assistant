use pa_application::port::outbound::{RelationStore, StoreError};
use pa_domain::model::{Relation, RelationId};
use rusqlite::{OptionalExtension, Row, params};

use super::SqliteStore;
use super::codec::{Id, relation_id};

fn to_relation(row: &Row<'_>) -> rusqlite::Result<Relation> {
    Ok(Relation { id: relation_id(row.get(0)?), name: row.get(1)? })
}

impl RelationStore for SqliteStore {
    fn all(&self) -> Result<Vec<Relation>, StoreError> {
        self.with(|c| {
            c.prepare("SELECT id, name FROM relations ORDER BY name")?.query_map([], to_relation)?.collect()
        })
    }

    fn find(&self, id: RelationId) -> Result<Option<Relation>, StoreError> {
        self.with(|c| {
            c.query_row("SELECT id, name FROM relations WHERE id = ?1", [Id(id.0)], to_relation).optional()
        })
    }

    // The name is unique ignoring case, so two batches that name the same new person at once share the Relation.
    fn named(&self, name: &str) -> Result<Relation, StoreError> {
        self.atomic(|c| {
            c.execute(
                "INSERT OR IGNORE INTO relations (id, name) VALUES (?1, ?2)",
                params![Id(RelationId::mint().0), name],
            )?;
            c.query_row("SELECT id, name FROM relations WHERE name = ?1", [name], to_relation)
        })
    }

    fn erase(&self, id: RelationId) -> Result<(), StoreError> {
        self.with(|c| c.execute("DELETE FROM relations WHERE id = ?1", [Id(id.0)])).map(drop)
    }

    fn rename(&self, id: RelationId, name: &str) -> Result<(), StoreError> {
        self.with(|c| c.execute("UPDATE relations SET name = ?2 WHERE id = ?1", params![Id(id.0), name]))
            .map(drop)
    }
}
