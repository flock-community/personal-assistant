use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use pa_domain::connector::{ApprovalChoice, ConnectorTool, Disclosure, ToolKind};
use pa_domain::round::{NoteTask, changed_notes, open_tasks};
use pa_domain::vault::{
    DEFAULT_WRITABLE_FOLDER, MAX_NOTE_BYTES, NoteChange, Vault, VaultChoice, VaultNote, apply_changes,
    note_to_change, note_to_write, text, unescape, writable_folder,
};
use serde_json::Value;

use crate::port::inbound::{VaultChange, VaultRefusal, VaultSettings, VaultSource, VaultView};
use crate::port::outbound::{
    Acted, Connector, ConnectorError, ErasedVaultNotes, NOTE_CHANGED, NoteTaskSource, StoreError, SyncConflict,
    VaultError, VaultFolder, VaultSettingStore, WholeNote, WrittenNote,
};

const NAME: &str = "vault";
const MAX_RESULTS: u64 = 20;
const DEFAULT_RESULTS: u64 = 8;
const MAX_QUERY_CHARS: usize = 200;
/// A note and its conflict files are returned together up to this size, so the model can merge them in one turn.
const MAX_CONFLICT_BYTES: usize = 48_000;
const EXCERPT: usize = 160;

/// The user's Vault (ADR 0037): which folder is in use, as the user chose it in the client or the configuration
/// names it, and what the assistant reads from it. A saved choice takes the place of the configured one until the
/// user forgets it.
pub struct VaultService {
    folder: Arc<dyn VaultFolder>,
    store: Arc<dyn VaultSettingStore>,
    configured: Option<VaultChoice>,
    current: RwLock<Option<Vault>>,
}

impl VaultService {
    pub fn new(
        folder: Arc<dyn VaultFolder>,
        store: Arc<dyn VaultSettingStore>,
        configured: Option<VaultChoice>,
    ) -> Self {
        let service = Self { folder, store, configured, current: RwLock::new(None) };
        if let Err(e) = service.refresh() {
            tracing::warn!(error = %e, "could not read the saved vault");
        }
        service
    }

    /// The Vault in use, when its folder exists.
    pub fn in_use(&self) -> Option<Vault> {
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
        let Some(vault) = self.in_use() else { return erased };
        for disclosure in disclosures.iter().filter(|d| d.connector == NAME && d.tool == "write") {
            let Ok(arguments) = serde_json::from_str::<Value>(&disclosure.arguments) else { continue };
            let (Some(path), Some(content)) = (arguments["path"].as_str(), arguments["content"].as_str())
            else {
                continue;
            };
            // Before ADR 0060 a write named its note inside the writable folder, and its Disclosure no destination.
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

/// The Vault's tools as the model calls them (ADR 0037, ADR 0060). The Lookups read inside the Custody Boundary and
/// need no Approval. `write`, `edit` and `trash` are Outward Acts on the user's own files, each offered Once only: one
/// note for each call, or an `edit` and the `trash` of the note it merged from as one pair. `resolve_conflict`
/// (ADR 0063) writes a merge over a note that has sync conflict files and moves those into the writable folder, also
/// Once only. What they return is the user's note text, or only what was done, and it reaches the model as marked data.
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

fn text_argument<'a>(arguments: &'a Value, name: &str, missing: &str) -> Result<&'a str, ConnectorError> {
    arguments[name].as_str().ok_or_else(|| failed(missing))
}

fn note_content(arguments: &Value) -> Result<&str, ConnectorError> {
    let content = text_argument(arguments, "content", "The content is missing")?;
    if content.len() > MAX_NOTE_BYTES {
        return Err(failed("The note is longer than 100 kB"));
    }
    Ok(content)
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
                "Find the notes of the user's notes vault that have sync conflict copies. Without a path it lists them; with a path it returns that note and all its copies. To fix sync conflicts, for each listed note: call this with its path, merge the texts keeping all information, then call vault_resolve_conflict. If you run out of tool calls, tell the user how many notes are left and to say \"continue\".",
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
                "Limits: changes one existing note per call; the user approves each call after seeing the diff; no folders, no hidden folders, no restore from .trash; a note cut on read cannot be changed; at most 20 changes; if the note changed since you read it, nothing is changed. Each old text must occur exactly once in the note and is replaced by its new text; an empty new text removes it. Send raw characters, not escaped ones: & and <, not &amp; and &lt;. To merge one note into another, such as a Syncthing conflict copy into its note, add trash with the merged note's path and version: one approval then covers the change and the trash, and neither happens if either note changed.",
                r#"{"type":"object","properties":{"path":{"type":"string","description":"Path of the note relative to the vault"},"version":{"type":"string","description":"The version the last read of the note ended with"},"changes":{"type":"array","maxItems":20,"items":{"type":"object","properties":{"old":{"type":"string","description":"Text copied exactly from the note, occurring once in it"},"new":{"type":"string","description":"The text that takes its place"}},"required":["old","new"]}},"trash":{"type":"object","description":"Only for a merge: the note whose text this edit merges in, moved to .trash after the change","properties":{"path":{"type":"string"},"version":{"type":"string"}},"required":["path","version"]}},"required":["path","version","changes"]}"#,
                ToolKind::OutwardAct,
                &[ApprovalChoice::Once],
            ),
            tool(
                "trash",
                "Limits: moves one note per call to the vault's .trash folder, where the user can restore it; it never deletes; the user approves each call; no folders, no hidden folders; a note cut on read cannot be trashed; if the note changed since you read it, nothing happens. To trash a note whose text you merge into another, use edit with trash instead.",
                r#"{"type":"object","properties":{"path":{"type":"string","description":"Path of the note relative to the vault"},"version":{"type":"string","description":"The version the last read of the note ended with"}},"required":["path","version"]}"#,
                ToolKind::OutwardAct,
                &[ApprovalChoice::Once],
            ),
            tool(
                "resolve_conflict",
                "Merge a note of the user's notes vault with its sync conflict copies, the files named like <note>.sync-conflict-<date>-<time>-<id>.md next to it. First get the note and its copies with vault_conflicts. Then write one merged note that keeps all information from all of them, each fact once, and call this tool with the note's path and the merged text. It replaces the note's text and moves the conflict copies to the assistant's folder; it deletes nothing. The user approves each merge. Only for a note that has conflict copies.",
                r#"{"type":"object","properties":{"path":{"type":"string","description":"Path of the note itself relative to the vault, not of a conflict copy, such as Journal/2026/11 - November/2026-11-19.md"},"content":{"type":"string","description":"The merged note in Markdown, with all information from the note and every conflict copy"}},"required":["path","content"]}"#,
                ToolKind::OutwardAct,
                &[ApprovalChoice::Once],
            ),
        ]
    }

    fn prepare(&self, tool: &str, raw: &str) -> Result<String, ConnectorError> {
        if tool != "resolve_conflict" {
            return Ok(raw.to_string());
        }
        let vault = self.vault.in_use().ok_or_else(|| failed("No notes vault is connected"))?;
        let arguments = arguments(raw)?;
        let path = text_argument(&arguments, "path", "The path is missing")?;
        let content = note_content(&arguments)?;
        let found = self.vault.folder.sync_conflict(&vault, path).map_err(|e| ConnectorError(e.0))?;
        Ok(serde_json::json!({
            "path": path,
            "content": content,
            "conflicts": found.conflicts,
            "previous": found.text,
        })
        .to_string())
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
        self.run(tool, raw).map(|acted| acted.content)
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
                    let mut parts = vec![format!("Note {path}:\n{}", found.text)];
                    for (at, copy) in found.conflicts.iter().enumerate() {
                        let text = folder.read(&vault, copy).map_err(told)?.text;
                        parts.push(format!("Copy {} of {}, {copy}:\n{text}", at + 1, found.conflicts.len()));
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
            "resolve_conflict" => {
                let path = text_argument(&arguments, "path", "The path is missing")?;
                let content = note_content(&arguments)?;
                let before = SyncConflict {
                    text: text_argument(
                        &arguments,
                        "previous",
                        "The note's text before the merge is missing",
                    )?
                    .to_string(),
                    conflicts: arguments["conflicts"]
                        .as_array()
                        .map(|paths| paths.iter().filter_map(Value::as_str).map(String::from).collect())
                        .ok_or_else(|| failed("The conflict files are missing"))?,
                };
                let moved = folder.resolve_conflict(&vault, path, content, &before).map_err(told)?;
                Ok(answered(format!("Merged into {path}. Moved the conflict files to: {}", moved.join(", "))))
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
