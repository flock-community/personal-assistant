use pa_application::port::outbound::{StoreError, ThreadStore};
use pa_domain::model::{Thread, ThreadId};
use rusqlite::{OptionalExtension, Row, params};

use super::SqliteStore;
use super::codec::{Id, thread_id};

fn to_thread(row: &Row<'_>) -> rusqlite::Result<Thread> {
    Ok(Thread { id: thread_id(row.get(0)?), name: row.get(1)? })
}

impl ThreadStore for SqliteStore {
    fn all(&self) -> Result<Vec<Thread>, StoreError> {
        self.with(|c| {
            c.prepare("SELECT id, name FROM threads ORDER BY name")?.query_map([], to_thread)?.collect()
        })
    }

    fn find(&self, id: ThreadId) -> Result<Option<Thread>, StoreError> {
        self.with(|c| {
            c.query_row("SELECT id, name FROM threads WHERE id = ?1", [Id(id.0)], to_thread).optional()
        })
    }

    // The name is unique ignoring case, so two batches that name the same new Thread at once share it.
    fn save(&self, thread: &Thread) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT OR IGNORE INTO threads (id, name) VALUES (?1, ?2)",
                params![Id(thread.id.0), thread.name],
            )
        })
        .map(drop)
    }
}
