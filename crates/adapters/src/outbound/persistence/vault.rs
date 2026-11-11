use pa_application::port::outbound::{StoreError, VaultSettingStore};
use pa_domain::vault::VaultChoice;
use rusqlite::OptionalExtension;

use super::SqliteStore;

impl VaultSettingStore for SqliteStore {
    fn saved_vault(&self) -> Result<Option<VaultChoice>, StoreError> {
        self.with(|c| {
            c.query_row("SELECT path, writable_folder FROM vault_setting WHERE id = 1", [], |row| {
                Ok(VaultChoice { path: row.get(0)?, writable_folder: row.get(1)? })
            })
            .optional()
        })
    }

    fn save_vault(&self, choice: &VaultChoice) -> Result<(), StoreError> {
        self.with(|c| {
            c.execute(
                "INSERT INTO vault_setting (id, path, writable_folder) VALUES (1, ?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET path = excluded.path, writable_folder = excluded.writable_folder",
                (&choice.path, &choice.writable_folder),
            )
        })
        .map(drop)
    }

    fn forget_vault(&self) -> Result<(), StoreError> {
        self.with(|c| c.execute("DELETE FROM vault_setting", [])).map(drop)
    }
}
