use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use pa_domain::connector::{ApprovalChoice, ConnectorTool, Disclosure, ToolKind};
use pa_domain::round::{NoteTask, changed_notes, open_tasks};
use pa_domain::vault::{Vault, VaultChoice, VaultNote, text, writable_folder};
use serde_json::Value;

use crate::port::inbound::{VaultChange, VaultRefusal, VaultSettings, VaultSource, VaultView};
use crate::port::outbound::{
    Connector, ConnectorError, ErasedVaultNotes, NoteTaskSource, StoreError, VaultFolder, VaultSettingStore,
    WrittenNote,
};
use crate::settings::LiveSettings;

const NAME: &str = "vault";
const MAX_RESULTS: u64 = 20;
const DEFAULT_RESULTS: u64 = 8;
const MAX_QUERY_CHARS: usize = 200;
const MAX_NOTE_BYTES: usize = 100_000;
const EXCERPT: usize = 160;

/// The user's Vault (ADR 0037): which folder is in use, as the user chose it in the client or the configuration
/// names it, and what the assistant reads from it. A saved choice takes the place of the configured one until the
/// user forgets it.
pub struct VaultService {
    folder: Arc<dyn VaultFolder>,
    store: Arc<dyn VaultSettingStore>,
    configured: Option<VaultChoice>,
    current: RwLock<Option<Vault>>,
    /// The switch of the Features page (ADR 0062); None in tests that do not switch it.
    switch: Option<LiveSettings>,
}

impl VaultService {
    pub fn new(
        folder: Arc<dyn VaultFolder>,
        store: Arc<dyn VaultSettingStore>,
        configured: Option<VaultChoice>,
    ) -> Self {
        let service = Self { folder, store, configured, current: RwLock::new(None), switch: None };
        if let Err(e) = service.refresh() {
            tracing::warn!(error = %e, "could not read the saved vault");
        }
        service
    }

    /// This service behind the user's switch: while it is off, no Vault is in use and the choice stays.
    #[must_use]
    pub fn switched(mut self, settings: LiveSettings) -> Self {
        self.switch = Some(settings);
        self
    }

    /// Whether the user's switch is on.
    pub fn switched_on(&self) -> bool {
        self.switch.as_ref().is_none_or(|settings| settings.get().vault_enabled)
    }

    /// The Vault in use, when the switch is on and its folder exists.
    pub fn in_use(&self) -> Option<Vault> {
        self.switched_on().then(|| self.chosen()).flatten()
    }

    /// The chosen Vault, when its folder exists, whatever the switch says.
    fn chosen(&self) -> Option<Vault> {
        let current = self.current.read().expect("vault lock").clone();
        current.filter(|vault| self.folder.resolve(&vault.root.to_string_lossy()).is_ok())
    }

    /// The notes the user changed most recently, newest first. None when no Vault is in use or it could not be read.
    pub fn recent(&self, limit: usize) -> Option<Vec<VaultNote>> {
        let vault = self.in_use()?;
        match self.folder.recent(&vault, limit) {
            Ok(notes) => Some(notes),
            Err(e) => {
                tracing::warn!(error = %e, "could not read the recent notes");
                None
            }
        }
    }

    /// The text of one note, as far as the read limit goes. None when no Vault is in use or the note cannot be read.
    pub fn read(&self, note: &str) -> Option<String> {
        let vault = self.in_use()?;
        self.folder.read(&vault, note).ok().map(|read| read.text)
    }

    /// Erase Everything with the Vault notes (ADR 0041): deletes each note the `write` Disclosures say the assistant
    /// wrote, while its text is still what it wrote. A note the user changed, or one that cannot be removed, stays.
    /// Runs before the Disclosures are erased: they are the only record of which notes the assistant wrote.
    pub fn erase_written(&self, disclosures: &[Disclosure]) -> ErasedVaultNotes {
        let mut erased = ErasedVaultNotes::default();
        // Also while the switch is off: Erase Everything removes what the assistant wrote.
        let Some(vault) = self.chosen() else { return erased };
        for disclosure in disclosures.iter().filter(|d| d.connector == NAME && d.tool == "write") {
            let Ok(arguments) = serde_json::from_str::<Value>(&disclosure.arguments) else { continue };
            let (Some(path), Some(content)) = (arguments["path"].as_str(), arguments["content"].as_str())
            else {
                continue;
            };
            match self.folder.erase_written(&vault, path, content) {
                Ok(WrittenNote::Erased) => erased.erased += 1,
                Ok(WrittenNote::Changed) => erased.kept += 1,
                Ok(WrittenNote::Gone) => {}
                Err(e) => {
                    // Only the kind of failure: a path is Personal Data.
                    tracing::warn!(error = %e, "could not erase a note the assistant wrote in the vault");
                    erased.kept += 1;
                }
            }
        }
        erased
    }

    fn choice(&self) -> Result<(Option<VaultChoice>, VaultSource), StoreError> {
        Ok(match (self.store.saved_vault()?, &self.configured) {
            (Some(saved), _) => (Some(saved), VaultSource::Saved),
            (None, Some(configured)) => (Some(configured.clone()), VaultSource::Configuration),
            (None, None) => (None, VaultSource::None),
        })
    }

    fn open(&self, choice: &VaultChoice) -> Option<Vault> {
        if choice.is_off() {
            return None;
        }
        let writable_folder = writable_folder(&choice.writable_folder).ok()?;
        let root = self.folder.resolve(&choice.path).ok()?;
        Some(Vault { root, writable_folder })
    }

    fn refresh(&self) -> Result<VaultView, StoreError> {
        let (choice, source) = self.choice()?;
        let vault = choice.as_ref().and_then(|choice| self.open(choice));
        if choice.as_ref().is_some_and(|c| !c.is_off()) && vault.is_none() {
            tracing::warn!("the vault folder does not exist; its tools are not offered");
        }
        let view = VaultView {
            path: choice.as_ref().filter(|c| !c.is_off()).map(|c| c.path.clone()),
            writable_folder: choice
                .as_ref()
                .map_or(pa_domain::vault::DEFAULT_WRITABLE_FOLDER.into(), |c| c.writable_folder.clone()),
            source,
            available: vault.is_some(),
        };
        *self.current.write().expect("vault lock") = vault;
        Ok(view)
    }
}

#[async_trait]
impl VaultSettings for VaultService {
    async fn vault(&self) -> Result<VaultView, StoreError> {
        self.refresh()
    }

    async fn choose(&self, path: &str, writable: Option<&str>) -> Result<VaultChange, StoreError> {
        let choice = VaultChoice::new(path, writable);
        let folder = match writable_folder(&choice.writable_folder) {
            Ok(folder) => folder,
            Err(e) => return Ok(VaultChange::Refused(VaultRefusal::WritableFolder(e.told()))),
        };
        if !choice.is_off() && self.folder.resolve(&choice.path).is_err() {
            return Ok(VaultChange::Refused(VaultRefusal::NotAFolder));
        }
        self.store.save_vault(&VaultChoice { writable_folder: folder, ..choice })?;
        tracing::info!("vault chosen");
        Ok(VaultChange::Changed(self.refresh()?))
    }

    async fn forget(&self) -> Result<VaultView, StoreError> {
        self.store.forget_vault()?;
        self.refresh()
    }
}

/// The Vault's tools as the model calls them (ADR 0037). The Lookups read inside the Custody Boundary and need no
/// Approval; `write` is an Outward Act on the user's own files, offered Once only, and writes only new notes in the
/// writable folder. What they return is the user's note text, so it reaches the model as marked data.
pub struct VaultTools {
    vault: Arc<VaultService>,
}

impl VaultTools {
    pub fn new(vault: Arc<VaultService>) -> Self {
        Self { vault }
    }
}

fn failed(text: &str) -> ConnectorError {
    ConnectorError(text.into())
}

fn arguments(raw: &str) -> Result<Value, ConnectorError> {
    let text = if raw.trim().is_empty() { "{}" } else { raw };
    serde_json::from_str::<Value>(text)
        .ok()
        .filter(Value::is_object)
        .ok_or_else(|| failed("The arguments are not a JSON object"))
}

fn count(arguments: &Value) -> usize {
    arguments["max_results"].as_u64().unwrap_or(DEFAULT_RESULTS).clamp(1, MAX_RESULTS) as usize
}

fn listed(notes: &[VaultNote], empty: &str) -> String {
    if notes.is_empty() {
        return empty.into();
    }
    notes
        .iter()
        .map(|note| {
            let day = note.modified.format("%Y-%m-%d");
            let excerpt = text(&note.excerpt, EXCERPT);
            if excerpt.is_empty() {
                format!("{} ({day})", note.path)
            } else {
                format!("{} ({day})\n{excerpt}", note.path)
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn tool(
    name: &str,
    description: &str,
    schema: &str,
    kind: ToolKind,
    choices: &[ApprovalChoice],
) -> ConnectorTool {
    ConnectorTool {
        name: name.into(),
        description: description.into(),
        parameters_schema: schema.into(),
        kind,
        choices: choices.to_vec(),
    }
}

#[async_trait]
impl Connector for VaultTools {
    fn name(&self) -> &str {
        NAME
    }

    fn enabled(&self) -> bool {
        self.vault.in_use().is_some()
    }

    fn within_custody(&self) -> bool {
        true
    }

    fn tools(&self) -> Vec<ConnectorTool> {
        vec![
            tool(
                "recent",
                "List the notes the user changed most recently in their own notes vault, newest first, with their first words. Use it to learn what is going on in the user's life.",
                r#"{"type":"object","properties":{"max_results":{"type":"integer","description":"Number of notes, 1 to 20. Default 8."}}}"#,
                ToolKind::Lookup,
                &[],
            ),
            tool(
                "list",
                "List the folders and notes in a folder of the user's notes vault.",
                r#"{"type":"object","properties":{"folder":{"type":"string","description":"Folder relative to the vault, such as Projects/House. Empty for the top."}}}"#,
                ToolKind::Lookup,
                &[],
            ),
            tool(
                "search",
                "Search the user's notes vault for notes whose name or text holds every word of the query. Returns paths, dates and the text around the match.",
                r#"{"type":"object","properties":{"query":{"type":"string","description":"Words to look for, at most 200 characters"},"max_results":{"type":"integer","description":"Number of notes, 1 to 20. Default 8."}},"required":["query"]}"#,
                ToolKind::Lookup,
                &[],
            ),
            tool(
                "read",
                "Read one note of the user's notes vault in full, by its path relative to the vault.",
                r#"{"type":"object","properties":{"path":{"type":"string","description":"Path relative to the vault, such as Journal/2026-11-10.md"}},"required":["path"]}"#,
                ToolKind::Lookup,
                &[],
            ),
            tool(
                "write",
                "Write a new Markdown note with research or other work for the user in the assistant's own folder of their notes vault. The user approves each note. It never changes an existing note.",
                r#"{"type":"object","properties":{"path":{"type":"string","description":"Path of the new note inside the assistant's folder, such as Research/Heat pumps.md"},"content":{"type":"string","description":"The note in Markdown"}},"required":["path","content"]}"#,
                ToolKind::OutwardAct,
                &[ApprovalChoice::Once],
            ),
        ]
    }

    async fn call(&self, tool: &str, raw: &str) -> Result<String, ConnectorError> {
        let vault = self.vault.in_use().ok_or_else(|| failed("No notes vault is connected"))?;
        let folder = &self.vault.folder;
        let arguments = arguments(raw)?;
        let told = |e: crate::port::outbound::VaultError| ConnectorError(e.0);
        match tool {
            "recent" => Ok(listed(
                &folder.recent(&vault, count(&arguments)).map_err(told)?,
                "The vault holds no notes.",
            )),
            "list" => {
                let entries =
                    folder.list(&vault, arguments["folder"].as_str().unwrap_or("")).map_err(told)?;
                if entries.is_empty() {
                    return Ok("The folder is empty.".into());
                }
                Ok(entries
                    .iter()
                    .map(|entry| if entry.folder { format!("{}/", entry.path) } else { entry.path.clone() })
                    .collect::<Vec<_>>()
                    .join("\n"))
            }
            "search" => {
                let query = arguments["query"].as_str().map(str::trim).filter(|q| !q.is_empty());
                let query = query.ok_or_else(|| failed("The query is missing"))?;
                if query.chars().count() > MAX_QUERY_CHARS {
                    return Err(failed("The query is longer than 200 characters"));
                }
                Ok(listed(&folder.search(&vault, query, count(&arguments)).map_err(told)?, "No notes match."))
            }
            "read" => {
                let path = arguments["path"].as_str().ok_or_else(|| failed("The path is missing"))?;
                let note = folder.read(&vault, path).map_err(told)?;
                Ok(if note.truncated {
                    format!("{}\n\n[Cut here: the note is longer than the read limit.]", note.text)
                } else {
                    note.text
                })
            }
            "write" => {
                let path = arguments["path"].as_str().ok_or_else(|| failed("The path is missing"))?;
                let content =
                    arguments["content"].as_str().ok_or_else(|| failed("The content is missing"))?;
                if content.len() > MAX_NOTE_BYTES {
                    return Err(failed("The note is longer than 100 kB"));
                }
                let written = folder.create(&vault, path, content).map_err(told)?;
                Ok(format!("Wrote {written}"))
            }
            _ => Err(failed("That is not a tool of this Connector")),
        }
    }
}

/// How many recently changed notes the note task source looks through.
const TASK_NOTES: usize = 50;

/// The note task source (ADR 0040): the unchecked `- [ ]` lines in the Vault notes the user changed. It reads, and
/// never changes, a note. The assistant's own folder is left out.
pub struct VaultTasks {
    vault: Arc<VaultService>,
}

impl VaultTasks {
    pub fn new(vault: Arc<VaultService>) -> Self {
        Self { vault }
    }
}

#[async_trait]
impl NoteTaskSource for VaultTasks {
    fn available(&self) -> bool {
        self.vault.in_use().is_some()
    }

    async fn changed_since(&self, since: DateTime<Utc>, limit: usize) -> Vec<NoteTask> {
        let Some(vault) = self.vault.in_use() else { return Vec::new() };
        let Some(notes) = self.vault.recent(TASK_NOTES) else { return Vec::new() };
        let mut tasks = Vec::new();
        for note in changed_notes(&notes, since, &vault.writable_folder) {
            if let Some(text) = self.vault.read(&note.path) {
                tasks.extend(open_tasks(&note.path, note.modified, &text));
            }
            if tasks.len() >= limit {
                break;
            }
        }
        tasks.truncate(limit);
        tasks
    }
}
