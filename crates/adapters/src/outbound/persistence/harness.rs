use pa_application::port::outbound::{HarnessStore, StoreError};

use super::SqliteStore;

impl HarnessStore for SqliteStore {
    fn overrides(&self) -> Result<Vec<(String, String)>, StoreError> {
        self.with(|c| {
            c.prepare("SELECT key, value FROM harness_overrides ORDER BY key")?
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect()
        })
    }

    fn replace_overrides(&self, overrides: &[(String, String)]) -> Result<(), StoreError> {
        self.atomic(|c| {
            c.execute("DELETE FROM harness_overrides", [])?;
            let mut insert = c.prepare("INSERT INTO harness_overrides (key, value) VALUES (?1, ?2)")?;
            for (key, value) in overrides {
                insert.execute((key, value))?;
            }
            Ok(())
        })
    }
}
