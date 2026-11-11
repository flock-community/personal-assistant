use pa_application::port::outbound::{AssistantNameStore, StoreError};
use rusqlite::{OptionalExtension, params};

use super::SqliteStore;

impl AssistantNameStore for SqliteStore {
    fn assistant_name(&self) -> Result<Option<String>, StoreError> {
        self.with(|c| {
            c.query_row("SELECT name FROM assistant_name WHERE id = 1", [], |r| r.get(0)).optional()
        })
    }

    fn set_assistant_name(&self, name: &str) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO assistant_name (id, name) VALUES (1, ?1) ON CONFLICT (id) DO UPDATE SET name = excluded.name",
                params![name],
            )
        })
        .map(drop)
    }
}
