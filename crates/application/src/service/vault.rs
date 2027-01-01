use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use pa_domain::connector::{ApprovalChoice, ConnectorTool, Disclosure, ToolKind};
use pa_domain::round::{NoteTask, changed_notes, open_tasks};
use pa_domain::vault::{
    DEFAULT_WRITABLE_FOLDER, MAX_NOTE_BYTES, NoteChange, Vault, VaultChoice, VaultNote, apply_changes,
    holds_word, note_to_change, note_to_write, subject_words, text, unescape, writable_folder,
};
use serde_json::Value;

use super::mail_run_inform::{ADDS, MAKES, TRASHES, whole_line_matches};
use super::matter_tools::decided_about_notes;
use crate::port::inbound::{VaultChange, VaultRefusal, VaultSettings, VaultSource, VaultView};
use crate::port::outbound::{
    Acted, Connector, ConnectorError, ErasedVaultNotes, MatterStore, NOTE_CHANGED, NOTE_CUT, NoteTaskSource,
    StoreError, VaultError, VaultFolder, VaultSettingStore, WholeNote, WrittenNote,
};
use crate::settings::LiveSettings;

const NAME: &str = "vault";
const MAX_RESULTS: u64 = 20;
const DEFAULT_RESULTS: u64 = 8;
const MAX_QUERY_CHARS: usize = 200;
/// A note and its conflict files are returned together up to this size, so the model can merge them in one turn.
const MAX_CONFLICT_BYTES: usize = 48_000;
const EXCERPT: usize = 160;
/// How many notes the search for a subject's note reads to check whole words.
const CANDIDATES: usize = 10;

/// Whether a note is in the Vault (see [`VaultService::note_state`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteState {
    Present,
    Missing,
    /// No Vault is in use, or the folder cannot be read: nothing is known about the note.
    Unreadable,
}

/// The user's Vault (ADR 0037): which folder is in use, as the user chose it in the client or the configuration
/// names it, and what the assistant reads from it. A saved choice takes the place of the configured one until the
/// user forgets it.
pub struct VaultService {
    folder: Arc<dyn VaultFolder>,
    store: Arc<dyn VaultSettingStore>,
    configured: Option<VaultChoice>,
    current: RwLock<Option<Vault>>,
    /// The switch of the Features page (ADR 0069); None in tests that do not switch it.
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

    /// The path of the newest note whose file name (the last part of the path, without its extension) holds `title`
    /// as whole words, ignoring case (ADR 0079). A folder name or a part of a word does not match, and neither does a
    /// note that holds the words only in its text. None when no Vault is in use or the search fails; the failure is
    /// logged without the title.
    pub fn note_named(&self, title: &str) -> Option<String> {
        let vault = self.in_use()?;
        match self.folder.search(&vault, title, SEARCHED_NOTES) {
            Ok(notes) => notes.into_iter().map(|n| n.path).find(|path| file_name_holds(path, title)),
            Err(_) => {
                tracing::warn!("a note for the mail inbox run summary could not be searched");
                None
            }
        }
    }

    /// The whole note with its version, when a Vault is in use and the note is there and short enough to change.
    pub fn whole(&self, note: &str) -> Option<WholeNote> {
        let vault = self.in_use()?;
        self.folder.whole(&vault, note).ok()
    }

    /// The first `limit` notes that have sync conflict copies, each with its copies. Empty when no Vault is in use or it
    /// could not be read. A note too long to merge is left out.
    pub fn conflicts(&self, limit: usize) -> Vec<(String, Vec<String>)> {
        let Some(vault) = self.in_use() else { return Vec::new() };
        let notes = self.folder.sync_conflicts(&vault).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "could not look for sync conflicts");
            Vec::new()
        });
        notes
            .into_iter()
            .filter_map(|note| {
                let copies = self.folder.sync_conflict(&vault, &note.path).ok()?.conflicts;
                Some((note.path, copies))
            })
            .take(limit)
            .collect()
    }

    /// True when a Vault is in use and holds a note at `note`, also one too long to change.
    pub fn has_note(&self, note: &str) -> bool {
        self.in_use().is_some_and(|vault| self.folder.read(&vault, note).is_ok())
    }

    /// The folder the assistant's own notes go in, when a Vault is in use.
    pub fn writable_folder(&self) -> Option<String> {
        self.in_use().map(|vault| vault.writable_folder)
    }

    /// The note that fits a mail's subject best: the newest note whose path or text holds every one of its words as a
    /// whole word, and when none does, one that holds all but the last, never fewer than three words (ADR 0081).
    /// None when nothing fits or no Vault is in use. A keyword match, not the match of the related pages (ADR 0072),
    /// which reads Notebook pages.
    pub fn matching_note(&self, subject: &str) -> Option<String> {
        let vault = self.in_use()?;
        let words = subject_words(subject);
        (words.len().min(3)..=words.len()).rev().find_map(|n| {
            // The search matches inside words; the notes it finds are read and checked for whole words.
            let found = self.folder.search(&vault, &words[..n].join(" "), CANDIDATES).ok()?;
            found.into_iter().map(|note| note.path).find(|path| {
                let text = self.folder.read(&vault, path).map(|read| read.text).unwrap_or_default();
                words[..n].iter().all(|word| holds_word(path, word) || holds_word(&text, word))
            })
        })
    }

    /// Whether the note is there, found by looking for the note and not by listing its folder: a listing fails for a
    /// folder that is not there yet, stops at 200 entries and skips links. A failure is `Unreadable`, never `Missing`.
    pub fn note_state(&self, note: &str) -> NoteState {
        let Some(vault) = self.in_use() else { return NoteState::Unreadable };
        match self.folder.exists(&vault, note) {
            Ok(true) => NoteState::Present,
            Ok(false) => NoteState::Missing,
            Err(_) => NoteState::Unreadable,
        }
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
            // Before ADR 0064 a write named its note inside the writable folder, and its Disclosure no destination.
            let written = match &disclosure.destination {
                Some(destination) => destination.clone(),
                None => match note_to_write(path) {
                    Ok(parts) => format!("{}/{}", vault.writable_folder, parts.join("/")),
                    Err(_) => continue,
                },
            };
            match self.folder.erase_written(&vault, &written, &unescape(content)) {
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
        self.erase_informed(&vault, disclosures, &mut erased);
        erased
    }

    /// The notes a Mail Inbox Run's Inform made (ADR 0081): every text Inform added to them is taken out, also the
    /// texts of later Informs. A note with nothing else left is deleted, as any note the assistant wrote; one that holds the user's own
    /// text stays without Inform's. A note Inform only added to is the user's and is not touched.
    fn erase_informed(&self, vault: &Vault, disclosures: &[Disclosure], erased: &mut ErasedVaultNotes) {
        // Note -> (made by Inform, the texts Inform put in it).
        let mut informed: Vec<(String, bool, Vec<String>)> = Vec::new();
        // Only Inform's own button acts count: they are the Vault Disclosures without a Session. A call the model made
        // keeps its raw arguments, which can hold any fields, and must never decide what is cut or deleted.
        let own = |d: &&Disclosure| d.connector == NAME && d.session_id.is_none();
        for d in disclosures.iter().filter(own).filter(|d| matches!(d.tool.as_str(), "write" | "edit")) {
            let Ok(shown) = serde_json::from_str::<Value>(&d.arguments) else { continue };
            let made = shown["does"] == MAKES;
            if !made && shown["does"] != ADDS {
                continue;
            }
            let (Some(note), Some(text)) = (shown["note"].as_str(), shown["text"].as_str()) else { continue };
            // A made note is named by where the Vault put it; an entry without that is not trusted to name a note.
            let note = if made {
                let Some(destination) = d.destination.clone() else { continue };
                destination
            } else {
                note.to_string()
            };
            match informed.iter_mut().find(|(n, _, _)| *n == note) {
                Some((_, was_made, texts)) => {
                    *was_made |= made;
                    texts.push(text.to_string());
                }
                None => informed.push((note, made, vec![text.to_string()])),
            }
        }
        // The copy Undo all left in `.trash` of a note Inform made holds the same text: it goes too.
        for d in disclosures.iter().filter(own).filter(|d| d.tool == "trash") {
            let Ok(shown) = serde_json::from_str::<Value>(&d.arguments) else { continue };
            let (TRASHES, Some(text), Some(copy)) =
                (shown["does"].as_str().unwrap_or(""), shown["text"].as_str(), &d.destination)
            else {
                continue;
            };
            match self.folder.erase_written(vault, copy, &format!("{text}\n")) {
                Ok(WrittenNote::Erased) => erased.erased += 1,
                Ok(WrittenNote::Gone) => {}
                Ok(WrittenNote::Changed) | Err(_) => erased.kept += 1,
            }
        }
        for (note, _, texts) in informed.into_iter().filter(|(_, made, _)| *made) {
            if !matches!(self.folder.exists(vault, &note), Ok(true)) {
                continue;
            }
            let Ok(read) = self.folder.read(vault, &note) else {
                erased.kept += 1;
                continue;
            };
            let (Some(version), false) = (read.version, read.truncated) else {
                erased.kept += 1;
                continue;
            };
            let read_text = read.text.clone();
            let mut left = read.text;
            let mut missed = false;
            for text in &texts {
                match without(&left, text) {
                    Some(rest) => left = rest,
                    None => missed = true,
                }
            }
            let done = if left.trim().is_empty() {
                // Nothing but Inform's text was in it: deleted, as any note the assistant wrote (ADR 0041).
                matches!(self.folder.erase_written(vault, &note, &read_text), Ok(WrittenNote::Erased))
            } else {
                self.folder.replace(vault, &note, &version, &left).is_ok()
            };
            if done && !missed {
                erased.erased += 1;
            } else {
                erased.kept += 1;
            }
        }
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
                .map_or(DEFAULT_WRITABLE_FOLDER.into(), |c| c.writable_folder.clone()),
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

/// The Vault's tools as the model calls them (ADR 0037, ADR 0064). The Lookups read inside the Custody Boundary and
/// need no Approval. `write`, `edit` and `trash` are Outward Acts on the user's own files, each offered Once only: one
/// note for each call, or an `edit` and the `trash` of the note it merged from as one pair. A sync conflict is merged
/// with those too (ADR 0064). What they return is the user's note text, or only what was done, and it reaches the
/// model as marked data.
pub struct VaultTools {
    vault: Arc<VaultService>,
    /// Where the user's decisions about a note are (ADR 0102).
    decisions: Option<(Arc<dyn MatterStore>, LiveSettings)>,
}

impl VaultTools {
    pub fn new(vault: Arc<VaultService>) -> Self {
        Self { vault, decisions: None }
    }

    /// Puts what the user decided about a note above what a Lookup reads of it.
    pub fn with_decisions(self, store: Arc<dyn MatterStore>, settings: LiveSettings) -> Self {
        Self { decisions: Some((store, settings)), ..self }
    }

    fn decided(&self, tool: &str, raw: &str, content: &str) -> String {
        let (Some((store, settings)), "recent" | "search" | "read") = (&self.decisions, tool) else {
            return String::new();
        };
        let path = arguments(raw).ok().and_then(|a| a["path"].as_str().map(String::from)).unwrap_or_default();
        // The note is worth reading without them.
        decided_about_notes(&**store, settings, &format!("{path}\n{content}")).unwrap_or_default()
    }
}

fn failed(text: &str) -> ConnectorError {
    ConnectorError(text.into())
}

fn told(e: VaultError) -> ConnectorError {
    ConnectorError(e.0)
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

/// One note the model names to change or trash, with the version it read.
struct Named {
    path: String,
    version: String,
}

fn named(arguments: &Value) -> Result<Named, ConnectorError> {
    let path = arguments["path"].as_str().ok_or_else(|| failed("The path is missing"))?;
    note_to_change(path).map_err(|e| failed(e.told()))?;
    let version = arguments["version"].as_str().filter(|v| !v.trim().is_empty()).ok_or_else(|| {
        failed("The version is missing. Read the note first; the read ends with its version.")
    })?;
    Ok(Named { path: path.into(), version: version.trim().into() })
}

/// An `edit` checked against the notes as they are now: the new text of the note, its diff, and the note it merged
/// from when the call is a pair.
struct Edit {
    note: Named,
    text: String,
    diff: String,
    trash: Option<Named>,
}

impl VaultTools {
    /// The whole note when its version is still the one the model read.
    fn current(&self, vault: &Vault, note: &Named) -> Result<WholeNote, ConnectorError> {
        let whole = self.vault.folder.whole(vault, &note.path).map_err(told)?;
        if whole.version != note.version {
            return Err(failed(NOTE_CHANGED));
        }
        Ok(whole)
    }

    fn edit(&self, vault: &Vault, arguments: &Value) -> Result<Edit, ConnectorError> {
        let note = named(arguments)?;
        let changes = arguments["changes"].as_array().ok_or_else(|| failed("The changes are missing"))?;
        let changes = changes
            .iter()
            .map(|change| {
                let old = change["old"].as_str();
                let new = change.get("new").map_or(Some(""), Value::as_str);
                match (old, new) {
                    (Some(old), Some(new)) => Ok(NoteChange { old: old.into(), new: new.into() }),
                    _ => Err(failed("Each change is an object with an old and a new text")),
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        let trash = match arguments.get("trash").filter(|t| !t.is_null()) {
            Some(trash) => Some(named(trash)?),
            None => None,
        };
        let whole = self.current(vault, &note)?;
        let changed = apply_changes(&whole.text, &changes).map_err(|e| ConnectorError(e.told()))?;
        if let Some(trash) = &trash {
            if self.current(vault, trash)?.path == whole.path {
                return Err(failed("A pair trashes another note than the one it changes."));
            }
            // So that once the note is changed, only a change to the merged note in the moments since stops the trash.
            self.vault.folder.trash_destination(vault, &trash.path).map_err(told)?;
        }
        Ok(Edit { note, text: changed.text, diff: changed.diff, trash })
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
        let writable =
            self.vault.in_use().map_or(DEFAULT_WRITABLE_FOLDER.into(), |vault| vault.writable_folder);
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
                "Read one note of the user's notes vault, by its path relative to the vault. Returns at most 24 kB. The result ends with the note's version, which edit and trash need; a note cut at 24 kB has no version and cannot be changed or trashed.",
                r#"{"type":"object","properties":{"path":{"type":"string","description":"Path relative to the vault, such as Journal/2026-11-10.md"}},"required":["path"]}"#,
                ToolKind::Lookup,
                &[],
            ),
            tool(
                "conflicts",
                "Find the notes of the user's notes vault that have Syncthing sync conflict copies. Without a path it lists them; with a path it returns that note and each copy, each ending with its version. To fix one note: call this with its path, then call vault_edit on the note with changes that add what only the copies hold, each fact once, and with trash set to the first copy's path and version; then call vault_trash for each further copy with its version. The user approves each call. If you run out of tool calls, tell the user how many notes are left and to say \"continue\".",
                r#"{"type":"object","properties":{"path":{"type":"string","description":"A note from the list. Leave it out to list the notes."}}}"#,
                ToolKind::Lookup,
                &[],
            ),
            tool(
                "write",
                &format!(
                    "Limits: creates one new note per call, never over an existing file, never in a hidden folder; the user approves each note before it is written. Write a new Markdown note anywhere in the user's notes vault. When the user names no folder, write in the assistant's own folder, {writable}. Send raw characters, not escaped ones: & and <, not &amp; and &lt;."
                ),
                r#"{"type":"object","properties":{"path":{"type":"string","description":"Path of the new note relative to the vault, such as Assistant/Research/Heat pumps.md or Journal/2026-11-21.md"},"content":{"type":"string","description":"The note in Markdown, at most 100 kB"}},"required":["path","content"]}"#,
                ToolKind::OutwardAct,
                &[ApprovalChoice::Once],
            ),
            tool(
                "edit",
                "Limits: changes one existing note per call; the user approves each call after seeing the diff; no folders, no hidden folders, no restore from .trash; a note cut on read cannot be changed; at most 20 changes; if the note changed since you read it, nothing is changed. Each old text must occur exactly once in the note and is replaced by its new text; an empty new text removes it. Send raw characters, not escaped ones: & and <, not &amp; and &lt;. To merge one note into another, such as a Syncthing conflict copy into its note, add trash with the merged note's path and version: one approval then covers the change and the trash, and neither happens if either note changed. With several conflict copies, merge them all in one edit, add trash for the first, and trash the others with vault_trash.",
                r#"{"type":"object","properties":{"path":{"type":"string","description":"Path of the note relative to the vault"},"version":{"type":"string","description":"The version the last read of the note ended with"},"changes":{"type":"array","maxItems":20,"items":{"type":"object","properties":{"old":{"type":"string","description":"Text copied exactly from the note, occurring once in it"},"new":{"type":"string","description":"The text that takes its place"}},"required":["old","new"]}},"trash":{"type":"object","description":"Only for a merge: the note whose text this edit merges in, moved to .trash after the change","properties":{"path":{"type":"string"},"version":{"type":"string"}},"required":["path","version"]}},"required":["path","version","changes"]}"#,
                ToolKind::OutwardAct,
                &[ApprovalChoice::Once],
            ),
            tool(
                "trash",
                "Limits: moves one note per call to the vault's .trash folder, where the user can restore it; it never deletes; the user approves each call; no folders, no hidden folders; a note cut on read cannot be trashed; if the note changed since you read it, nothing happens. To trash a note whose text you merge into another, add it as trash to that edit instead; only further conflict copies merged by the same edit are trashed with this tool.",
                r#"{"type":"object","properties":{"path":{"type":"string","description":"Path of the note relative to the vault"},"version":{"type":"string","description":"The version the last read of the note ended with"}},"required":["path","version"]}"#,
                ToolKind::OutwardAct,
                &[ApprovalChoice::Once],
            ),
        ]
    }

    fn preview(&self, tool: &str, raw: &str) -> Result<Option<String>, ConnectorError> {
        let Some(vault) = self.vault.in_use() else { return Ok(None) };
        let arguments = arguments(raw)?;
        match tool {
            "edit" => {
                let edit = self.edit(&vault, &arguments)?;
                let trash =
                    edit.trash.map(|t| format!("\nAnd moves {} to .trash", t.path)).unwrap_or_default();
                Ok(Some(format!("Changes {}\n{}{trash}", edit.note.path, edit.diff)))
            }
            "trash" => {
                let note = named(&arguments)?;
                self.current(&vault, &note)?;
                Ok(Some(format!("Moves {} to .trash", note.path)))
            }
            _ => Ok(None),
        }
    }

    async fn call(&self, tool: &str, raw: &str) -> Result<String, ConnectorError> {
        let content = self.run(tool, raw)?.content;
        Ok(self.decided(tool, raw, &content) + &content)
    }

    async fn act(&self, tool: &str, raw: &str) -> Option<Result<Acted, ConnectorError>> {
        Some(self.run(tool, raw))
    }
}

impl VaultTools {
    fn run(&self, tool: &str, raw: &str) -> Result<Acted, ConnectorError> {
        let answered = |content: String| Acted { content, destination: None };
        let vault = self.vault.in_use().ok_or_else(|| failed("No notes vault is connected"))?;
        let folder = &self.vault.folder;
        let arguments = arguments(raw)?;
        match tool {
            "recent" => Ok(answered(listed(
                &folder.recent(&vault, count(&arguments)).map_err(told)?,
                "The vault holds no notes.",
            ))),
            "list" => {
                let entries =
                    folder.list(&vault, arguments["folder"].as_str().unwrap_or("")).map_err(told)?;
                if entries.is_empty() {
                    return Ok(answered("The folder is empty.".into()));
                }
                Ok(answered(
                    entries
                        .iter()
                        .map(
                            |entry| {
                                if entry.folder { format!("{}/", entry.path) } else { entry.path.clone() }
                            },
                        )
                        .collect::<Vec<_>>()
                        .join("\n"),
                ))
            }
            "search" => {
                let query = arguments["query"].as_str().map(str::trim).filter(|q| !q.is_empty());
                let query = query.ok_or_else(|| failed("The query is missing"))?;
                if query.chars().count() > MAX_QUERY_CHARS {
                    return Err(failed("The query is longer than 200 characters"));
                }
                Ok(answered(listed(
                    &folder.search(&vault, query, count(&arguments)).map_err(told)?,
                    "No notes match.",
                )))
            }
            "read" => {
                let path = arguments["path"].as_str().ok_or_else(|| failed("The path is missing"))?;
                let note = folder.read(&vault, path).map_err(told)?;
                Ok(answered(match note.version {
                    Some(version) if !note.truncated => format!("{}\n\n[Version: {version}]", note.text),
                    _ => format!(
                        "{}\n\n[Cut here: the note is longer than the read limit. It has no version, so it cannot be changed or trashed.]",
                        note.text
                    ),
                }))
            }
            "conflicts" => match arguments["path"].as_str().map(str::trim).filter(|p| !p.is_empty()) {
                None => {
                    let notes = folder.sync_conflicts(&vault).map_err(told)?;
                    if notes.is_empty() {
                        return Ok(answered("No note has sync conflict copies.".into()));
                    }
                    let shown = notes.len().min(MAX_RESULTS as usize);
                    let mut lines =
                        vec![format!("{} notes have sync conflict copies; showing {shown}:", notes.len())];
                    lines.extend(notes[..shown].iter().map(|n| {
                        format!("{} ({} {})", n.path, n.copies, if n.copies == 1 { "copy" } else { "copies" })
                    }));
                    Ok(answered(lines.join("\n")))
                }
                Some(path) => {
                    let found = folder.sync_conflict(&vault, path).map_err(told)?;
                    let versioned = |note: &str| -> Result<String, ConnectorError> {
                        let read = folder.read(&vault, note).map_err(told)?;
                        let version =
                            read.version.filter(|_| !read.truncated).ok_or_else(|| failed(NOTE_CUT))?;
                        Ok(format!("{}\n[Version: {version}]", read.text))
                    };
                    let mut parts = vec![format!("Note {path}:\n{}", versioned(path)?)];
                    for (at, copy) in found.conflicts.iter().enumerate() {
                        let n = found.conflicts.len();
                        parts.push(format!("Copy {} of {n}, {copy}:\n{}", at + 1, versioned(copy)?));
                    }
                    let result = parts.join("\n\n");
                    if result.len() > MAX_CONFLICT_BYTES {
                        return Err(failed(
                            "The note and its copies are longer than 48 kB together; merge them by hand.",
                        ));
                    }
                    Ok(answered(result))
                }
            },
            "write" => {
                let path = arguments["path"].as_str().ok_or_else(|| failed("The path is missing"))?;
                let content =
                    unescape(arguments["content"].as_str().ok_or_else(|| failed("The content is missing"))?);
                if content.len() > MAX_NOTE_BYTES {
                    return Err(failed("The note is longer than 100 kB"));
                }
                let written = folder.create(&vault, path, &content).map_err(told)?;
                Ok(Acted { content: format!("Wrote {written}"), destination: Some(written) })
            }
            "edit" => {
                let edit = self.edit(&vault, &arguments)?;
                folder.replace(&vault, &edit.note.path, &edit.note.version, &edit.text).map_err(told)?;
                let Some(trash) = edit.trash else {
                    return Ok(answered(format!("Changed {}", edit.note.path)));
                };
                // Both versions and the trash were checked just before the change; only a change in the milliseconds
                // since stops it.
                Ok(match folder.trash(&vault, &trash.path, &trash.version) {
                    Ok(trashed) => Acted {
                        content: format!("Changed {}. Moved {} to {trashed}", edit.note.path, trash.path),
                        destination: Some(trashed),
                    },
                    Err(e) => answered(format!(
                        "Changed {}. Did not move {} to .trash: {}",
                        edit.note.path, trash.path, e.0
                    )),
                })
            }
            "trash" => {
                let note = named(&arguments)?;
                let trashed = folder.trash(&vault, &note.path, &note.version).map_err(told)?;
                Ok(Acted { content: format!("Moved {} to {trashed}", note.path), destination: Some(trashed) })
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

/// How many search results `note_named` looks through for a file name that holds the title.
const SEARCHED_NOTES: usize = 20;

/// Whether the file name of `path`, without its extension, holds `title` as whole words, ignoring case.
fn file_name_holds(path: &str, title: &str) -> bool {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem).to_lowercase();
    let title = title.trim().to_lowercase();
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    !title.is_empty()
        && stem.match_indices(&title).any(|(at, found)| {
            !word(stem[..at].chars().next_back()) && !word(stem[at + found.len()..].chars().next())
        })
}

/// The note without `text` and the line breaks that set it apart, when the text is on whole lines of the note exactly
/// once: it starts a line and ends at a line break or at the end. A user's line that holds the text stays whole.
fn without(note: &str, text: &str) -> Option<String> {
    let [start] = whole_line_matches(note, text)[..] else { return None };
    let end = start + text.len();
    // One line break goes with the text, so the user's lines on both sides stay apart. shortcut: the blank line Inform
    // put before its text is taken out only when it is there; a note the user reshaped keeps what it has.
    let after = usize::from(note[end..].starts_with('\n'));
    let (from, to) = if start == 0 && note[end..].starts_with("\n\n") {
        (0, end + 2)
    } else if start > 0 && note[..start].ends_with("\n\n") {
        (start - 1, end + after)
    } else {
        (start, end + after)
    };
    Some(format!("{}{}", &note[..from], &note[to..]))
}
