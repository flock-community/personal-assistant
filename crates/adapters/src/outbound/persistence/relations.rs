use pa_application::port::outbound::{RelationRename, RelationStore, StoreError};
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

    fn rename(&self, id: RelationId, name: &str) -> Result<RelationRename, StoreError> {
        self.atomic(|c| {
            let taken = c
                .query_row(
                    "SELECT id, name FROM relations WHERE name = ?1 AND id <> ?2",
                    params![name, Id(id.0)],
                    to_relation,
                )
                .optional()?;
            if let Some(other) = taken {
                return Ok(RelationRename::Taken(other));
            }
            let renamed =
                c.execute("UPDATE relations SET name = ?1 WHERE id = ?2", params![name, Id(id.0)])?;
            Ok(if renamed == 0 {
                RelationRename::Unknown
            } else {
                RelationRename::Renamed(Relation { id, name: name.into() })
            })
        })
    }

    fn erase(&self, id: RelationId) -> Result<(), StoreError> {
        self.with(|c| c.execute("DELETE FROM relations WHERE id = ?1", [Id(id.0)])).map(drop)
    }
}
