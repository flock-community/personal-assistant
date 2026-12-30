use pa_application::port::outbound::{ExtensionStore, StoreError};
use rusqlite::OptionalExtension;

use super::SqliteStore;

impl ExtensionStore for SqliteStore {
    fn get(&self, extension: &str, key: &str) -> Result<Option<String>, StoreError> {
        self.with(|c| {
            c.query_row(
                "SELECT value FROM extension_storage WHERE extension = ?1 AND key = ?2",
                (extension, key),
                |row| row.get(0),
            )
            .optional()
        })
    }

    fn set(&self, extension: &str, key: &str, value: &str) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO extension_storage (extension, key, value) VALUES (?1, ?2, ?3)
                 ON CONFLICT (extension, key) DO UPDATE SET value = excluded.value",
                (extension, key, value),
            )
        })
        .map(drop)
    }

    fn remove(&self, extension: &str, key: &str) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute("DELETE FROM extension_storage WHERE extension = ?1 AND key = ?2", (extension, key))
        })
        .map(drop)
    }
}
