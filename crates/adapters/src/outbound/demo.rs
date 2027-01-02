//! Demo mode (ADR 0073): adapters that answer from fixture files in place of Gmail, the calendar and a task Extension,
//! so the assistant can be shown with real inference and no personal data. Nothing here opens a network connection.
//!
//! The fixtures are JSON files in one folder: `mail.json`, `calendar.json` and `tasks.json`, and a `vault/` folder of
//! notes. Times in them are relative to the moment the backend starts (mail) or to the day it is asked about
//! (calendar), so a demo looks the same on any day.

mod calendar;
mod mail;
mod tasks;

use std::path::Path;
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use chrono_tz::Tz;

pub use calendar::DemoCalendar;
pub use mail::DemoMailbox;
pub use tasks::DemoTasks;

/// The three demo adapters, read from the fixture folder.
pub struct Demo {
    pub mailbox: DemoMailbox,
    pub calendar: DemoCalendar,
    pub tasks: DemoTasks,
}

impl Demo {
    /// Reads `mail.json`, `calendar.json` and `tasks.json` in `fixtures`. Fails on a file that is missing or does not
    /// read as its fixture.
    pub fn load(fixtures: &Path, zone: Tz, now: DateTime<Utc>) -> Result<Self, String> {
        Ok(Self {
            mailbox: DemoMailbox::new(read(fixtures, "mail.json")?, zone, now)?,
            calendar: DemoCalendar::new(read(fixtures, "calendar.json")?, zone)?,
            tasks: DemoTasks::new(read(fixtures, "tasks.json")?, zone, now)?,
        })
    }
}

fn read<T: serde::de::DeserializeOwned>(fixtures: &Path, name: &str) -> Result<T, String> {
    let path = fixtures.join(name);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("reading {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("reading {}: {e}", path.display()))
}

/// Makes `folder` and, when `folder/vault` is not there, copies the fixture Vault `fixtures/vault` into it. A Vault
/// already there is kept, with the changes the last demo made; delete `folder` to start again.
pub fn prepare_folder(fixtures: &Path, folder: &Path) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("making {}: {e}", folder.display()))?;
    let vault = folder.join("vault");
    let source = fixtures.join("vault");
    if !vault.exists() && source.is_dir() {
        copy_folder(&source, &vault).map_err(|e| format!("copying {}: {e}", source.display()))?;
    }
    Ok(())
}

fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
            // On macOS a copy keeps the time of the original, and a Round reads only notes that changed lately.
            std::fs::File::options().write(true).open(&target)?.set_modified(SystemTime::now())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixtures the repository ships load, so `make demo` starts.
    #[test]
    fn the_shipped_fixtures_load() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../demo");
        let demo = Demo::load(&fixtures, chrono_tz::Europe::Amsterdam, Utc::now());
        assert!(demo.is_ok(), "{:?}", demo.err());
    }

    #[test]
    fn the_vault_is_copied_once() {
        let fixtures = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(fixtures.path().join("vault/Inbox")).unwrap();
        let note = fixtures.path().join("vault/Inbox/a.md");
        std::fs::write(&note, "first").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&note)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH)
            .unwrap();
        let folder = tempfile::tempdir().unwrap();
        let run = folder.path().join("run");
        prepare_folder(fixtures.path(), &run).unwrap();
        assert_eq!(std::fs::read_to_string(run.join("vault/Inbox/a.md")).unwrap(), "first");
        let changed = std::fs::metadata(run.join("vault/Inbox/a.md")).unwrap().modified().unwrap();
        assert!(changed.elapsed().unwrap().as_secs() < 3_600, "a copied note counts as changed now");
        std::fs::write(run.join("vault/Inbox/a.md"), "changed in the demo").unwrap();
        prepare_folder(fixtures.path(), &run).unwrap();
        assert_eq!(std::fs::read_to_string(run.join("vault/Inbox/a.md")).unwrap(), "changed in the demo");
    }
}
