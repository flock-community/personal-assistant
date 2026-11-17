use pa_application::port::outbound::{ModeStore, StoreError};
use pa_domain::modes::{ModeCatalog, ModeDefinition, ModeId};
use rusqlite::{OptionalExtension, params};

use super::SqliteStore;

impl ModeStore for SqliteStore {
    fn mode_catalog(&self) -> Result<Option<ModeCatalog>, StoreError> {
        self.with(|c| {
            let defaults: Option<(String, String)> = c
                .query_row("SELECT session_mode, voice_note_mode FROM mode_defaults WHERE id = 1", [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .optional()?;
            let Some((session_mode, voice_note_mode)) = defaults else { return Ok(None) };
            let mut statement = c.prepare(
                "SELECT id, name, symbol, description, command, prompt, retired FROM modes ORDER BY position",
            )?;
            let modes = statement
                .query_map([], |r| {
                    Ok(ModeDefinition {
                        id: ModeId(r.get(0)?),
                        name: r.get(1)?,
                        symbol: r.get(2)?,
                        description: r.get(3)?,
                        command: r.get(4)?,
                        prompt: r.get(5)?,
                        retired: r.get(6)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(Some(ModeCatalog {
                modes,
                session_default: ModeId(session_mode),
                voice_note_default: ModeId(voice_note_mode),
            }))
        })
    }

    fn save_mode_catalog(&self, catalog: &ModeCatalog) -> Result<(), StoreError> {
        self.atomic(|tx| {
            tx.execute("DELETE FROM modes", [])?;
            for (position, mode) in catalog.modes.iter().enumerate() {
                tx.execute(
                    "INSERT INTO modes (id, position, name, symbol, description, command, prompt, retired)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        mode.id.0,
                        position as i64,
                        mode.name,
                        mode.symbol,
                        mode.description,
                        mode.command,
                        mode.prompt,
                        mode.retired
                    ],
                )?;
            }
            tx.execute(
                "INSERT INTO mode_defaults (id, session_mode, voice_note_mode) VALUES (1, ?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET session_mode = excluded.session_mode, voice_note_mode = excluded.voice_note_mode",
                params![catalog.session_default.0, catalog.voice_note_default.0],
            )?;
            Ok(())
        })
    }
}
