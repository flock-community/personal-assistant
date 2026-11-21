//! The user's Vault on this machine (ADR 0037): a folder of their own notes, such as an Obsidian vault. Every path is
//! checked by the domain's rules first, then resolved and refused unless it stays inside the Vault: a link that
//! leads out, into a hidden folder or into the Notebook folder is not followed. Walks skip links, hidden folders
//! (`.obsidian`, `.trash`) and the Notebook folder. The assistant writes new notes, changes a note through a file it
//! renames over it, and moves a note into `.trash/`, which is the one hidden folder it writes in and never reads
//! (ADR 0060). A merge of a sync conflict (ADR 0063) writes over the note and moves its conflict files into the
//! writable folder.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use pa_application::port::outbound::{
    NOTE_CHANGED, NOTE_CUT, SyncConflict, VaultEntry, VaultError, VaultFolder, VaultText, WholeNote, WrittenNote,
};
use pa_domain::vault::{
    ConflictedNote, SYNC_CONFLICTS_FOLDER, TRASH_FOLDER, Vault, VaultNote, VaultPathError, conflicted_notes,
    is_note_name, is_sync_conflict, note_to_change, note_to_write, note_version, trash_name, vault_path,
};

/// A read returns at most this much of a note; the stored result is cut further to its token cap (ADR 0021).
const MAX_READ_BYTES: u64 = pa_domain::vault::MAX_READ_BYTES as u64;
/// A larger note is matched by its path only.
const MAX_SEARCHED_NOTE_BYTES: u64 = 1_000_000;
/// One search reads at most this much text in all.
const MAX_SEARCHED_BYTES: u64 = 64_000_000;
const MAX_DEPTH: usize = 24;
const MAX_NOTES: usize = 20_000;
const MAX_LISTED: usize = 200;
const EXCERPT_BYTES: u64 = 4_096;
const EXCERPT_CHARS: usize = 200;
const MERGE_TEMPORARY: &str = ".pa-merge";

pub struct VaultDirectory {
    excluded: Vec<PathBuf>,
    home: Option<PathBuf>,
    /// One change or trash at a time, from its version check to its rename.
    changing: Mutex<()>,
}

struct Found {
    path: String,
    file: PathBuf,
    modified: SystemTime,
    size: u64,
}

fn refused(error: VaultPathError) -> VaultError {
    VaultError(error.told().into())
}

fn error(text: &str) -> VaultError {
    VaultError(text.into())
}

// Only the kind of failure: a path is Personal Data.
fn io(operation: &'static str) -> impl Fn(std::io::Error) -> VaultError {
    move |e| VaultError(format!("Could not {operation} ({:?}).", e.kind()))
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn read_start(file: &Path, limit: u64) -> std::io::Result<(String, bool)> {
    let mut bytes = Vec::new();
    File::open(file)?.take(limit + 1).read_to_end(&mut bytes)?;
    Ok(start_of(bytes, limit))
}

/// The text of `bytes` up to `limit`, and whether it was cut there.
fn start_of(mut bytes: Vec<u8>, limit: u64) -> (String, bool) {
    let cut = bytes.len() as u64 > limit;
    bytes.truncate(limit as usize);
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if cut && text.ends_with('\u{FFFD}') {
        text.pop();
    }
    (text, cut)
}

/// The first words of a note: its text after the frontmatter, headings without their marks, on one line.
fn excerpt(text: &str) -> String {
    let body = match text.strip_prefix("---\n") {
        Some(rest) => rest.split_once("\n---").map_or(rest, |(_, after)| after.trim_start_matches('-')),
        None => text,
    };
    let flat = body
        .lines()
        .map(|line| line.trim().trim_start_matches('#').trim())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    flat.chars().take(EXCERPT_CHARS).collect()
}

/// The text around the first place `word` occurs in `text`, ignoring case.
fn around(text: &str, word: &str) -> String {
    let lower = text.to_lowercase();
    let Some(at) = lower.find(word) else { return excerpt(text) };
    let at = lower[..at].chars().count();
    let chars: Vec<char> = text.chars().collect();
    let start = at.saturating_sub(EXCERPT_CHARS / 3).min(chars.len());
    let end = (start + EXCERPT_CHARS).min(chars.len());
    let window: String = chars[start..end].iter().collect();
    let window = window.split_whitespace().collect::<Vec<_>>().join(" ");
    if start > 0 { format!("…{window}") } else { window }
}

impl VaultDirectory {
    /// `excluded` are folders never read through the Vault, such as the Notebook folder when it lies inside it.
    /// `home` expands a leading `~` in a chosen path.
    pub fn new(excluded: impl IntoIterator<Item = PathBuf>, home: Option<PathBuf>) -> Self {
        let excluded = excluded.into_iter().map(|path| fs::canonicalize(&path).unwrap_or(path)).collect();
        Self { excluded, home, changing: Mutex::new(()) }
    }

    fn is_excluded(&self, path: &Path) -> bool {
        self.excluded.iter().any(|excluded| path.starts_with(excluded))
    }

    /// The resolved path of `parts` inside the Vault, when it exists and stays inside it.
    fn inside(&self, vault: &Vault, parts: &[String]) -> Result<PathBuf, VaultError> {
        let joined = parts.iter().fold(vault.root.clone(), |path, part| path.join(part));
        let resolved = fs::canonicalize(&joined).map_err(|_| error("There is no such note or folder."))?;
        if !resolved.starts_with(&vault.root) {
            return Err(error("The path leads out of the vault."));
        }
        if relative(&vault.root, &resolved).split('/').any(|part| part.starts_with('.')) {
            return Err(refused(VaultPathError::Hidden));
        }
        if self.is_excluded(&resolved) {
            return Err(error("The assistant's own Notebook is not read through the vault."));
        }
        Ok(resolved)
    }

    fn walk(&self, vault: &Vault) -> Vec<Found> {
        let mut found = Vec::new();
        let mut folders = vec![(vault.root.clone(), 0)];
        while let Some((folder, depth)) = folders.pop() {
            let Ok(entries) = fs::read_dir(&folder) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let Ok(kind) = entry.file_type() else { continue };
                if name.starts_with('.') || kind.is_symlink() {
                    continue;
                }
                let path = entry.path();
                if kind.is_dir() {
                    if depth < MAX_DEPTH && !self.is_excluded(&path) {
                        folders.push((path, depth + 1));
                    }
                } else if kind.is_file() && is_note_name(&name) && !self.is_excluded(&path) {
                    let Ok(metadata) = entry.metadata() else { continue };
                    found.push(Found {
                        path: relative(&vault.root, &path),
                        file: path,
                        modified: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                        size: metadata.len(),
                    });
                    if found.len() >= MAX_NOTES {
                        return found;
                    }
                }
            }
        }
        found
    }

    fn newest_first(&self, vault: &Vault) -> Vec<Found> {
        let mut found = self.walk(vault);
        found.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.path.cmp(&b.path)));
        found
    }

    /// The note at `parts`, reached step by step without following a link.
    fn plain_note(&self, vault: &Vault, parts: &[String]) -> Result<PathBuf, VaultError> {
        let Some((name, folders)) = parts.split_last() else { return Err(refused(VaultPathError::Empty)) };
        if !is_note_name(name) {
            return Err(error("Only Markdown and text notes can be merged."));
        }
        let mut file = vault.root.clone();
        for (at, part) in parts.iter().enumerate() {
            file.push(part);
            if self.is_excluded(&file) {
                return Err(error("The assistant's own Notebook is not read through the vault."));
            }
            let metadata = fs::symlink_metadata(&file).map_err(|_| error("There is no such note."))?;
            let last = at == folders.len();
            if (last && !metadata.is_file()) || (!last && !metadata.is_dir()) {
                return Err(error("A part of the path is a link, or not a folder or a note."));
            }
        }
        Ok(file)
    }

    /// Steps into `parts` below `folder`, creating each missing folder, and refuses a link or a file on the way.
    fn make_folders(&self, folder: &Path, parts: &[String]) -> Result<PathBuf, VaultError> {
        let mut current = folder.to_path_buf();
        for part in parts {
            current.push(part);
            if self.is_excluded(&current) {
                return Err(error("The assistant does not write in its Notebook through the vault."));
            }
            match fs::symlink_metadata(&current) {
                Ok(metadata) if metadata.is_dir() => {}
                Ok(_) => return Err(error("A part of the path is a file or a link, not a folder.")),
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    fs::create_dir(&current).map_err(io("create a folder"))?
                }
                Err(e) => return Err(io("open a folder")(e)),
            }
        }
        Ok(current)
    }
}

impl VaultDirectory {
    /// The resolved file of a note that may be changed or trashed, and its whole text, when it is not longer than a
    /// read returns and is UTF-8.
    fn whole_note(&self, vault: &Vault, note: &str) -> Result<(PathBuf, WholeNote), VaultError> {
        let file = self.inside(vault, &note_to_change(note).map_err(refused)?)?;
        let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if !file.is_file() || !is_note_name(&name) {
            return Err(refused(VaultPathError::NotANote));
        }
        let mut bytes = Vec::new();
        File::open(&file)
            .and_then(|f| f.take(MAX_READ_BYTES + 1).read_to_end(&mut bytes))
            .map_err(io("read the note"))?;
        if bytes.len() as u64 > MAX_READ_BYTES {
            return Err(error(NOTE_CUT));
        }
        let version = note_version(&bytes);
        let text = String::from_utf8(bytes)
            .map_err(|_| error("The note is not UTF-8 text, so it cannot be changed."))?;
        Ok((file.clone(), WholeNote { path: relative(&vault.root, &file), text, version }))
    }

    /// `.trash/` with the note's name, numbered on a clash, and whether `.trash/` is still to be made. Refuses a
    /// `.trash` that is a link or a file. Only asks whether a name is taken; it reads nothing in `.trash/`.
    fn trash_destination_of(&self, vault: &Vault, file: &Path) -> Result<(String, bool), VaultError> {
        let trash = vault.root.join(TRASH_FOLDER);
        let missing = match fs::symlink_metadata(&trash) {
            Ok(metadata) if metadata.is_dir() => false,
            Ok(_) => return Err(error("The vault's .trash is not a folder.")),
            Err(e) if e.kind() == ErrorKind::NotFound => true,
            Err(e) => return Err(io("open .trash")(e)),
        };
        let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        (0..10_000)
            .map(|number| trash_name(&name, number))
            .find(|candidate| missing || fs::symlink_metadata(trash.join(candidate)).is_err())
            .map(|free| (format!("{TRASH_FOLDER}/{free}"), missing))
            .ok_or_else(|| error("The trash holds too many notes with that name."))
    }
}

fn note(found: &Found, excerpt: String) -> VaultNote {
    VaultNote { path: found.path.clone(), modified: DateTime::<Utc>::from(found.modified), excerpt }
}

impl VaultFolder for VaultDirectory {
    fn resolve(&self, path: &str) -> Result<PathBuf, VaultError> {
        let path = path.trim();
        let expanded = match (path.strip_prefix('~'), &self.home) {
            (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
                home.join(rest.trim_start_matches('/'))
            }
            _ => PathBuf::from(path),
        };
        if path.is_empty() || !expanded.is_absolute() {
            return Err(error("The vault must be an absolute path to a folder."));
        }
        fs::canonicalize(&expanded)
            .ok()
            .filter(|resolved| resolved.is_dir())
            .ok_or_else(|| error("The folder does not exist."))
    }

    fn list(&self, vault: &Vault, folder: &str) -> Result<Vec<VaultEntry>, VaultError> {
        let folder = self.inside(vault, &vault_path(folder).map_err(refused)?)?;
        if !folder.is_dir() {
            return Err(error("That is a note, not a folder."));
        }
        let mut entries = Vec::new();
        for entry in fs::read_dir(&folder).map_err(io("list the folder"))?.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            if name.starts_with('.') || kind.is_symlink() || self.is_excluded(&path) {
                continue;
            }
            if kind.is_dir() || (kind.is_file() && is_note_name(&name)) {
                entries.push(VaultEntry { path: relative(&vault.root, &path), folder: kind.is_dir() });
            }
        }
        entries.sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| a.path.cmp(&b.path)));
        entries.truncate(MAX_LISTED);
        Ok(entries)
    }

    fn read(&self, vault: &Vault, note: &str) -> Result<VaultText, VaultError> {
        let parts = vault_path(note).map_err(refused)?;
        if parts.is_empty() {
            return Err(refused(VaultPathError::Empty));
        }
        let file = self.inside(vault, &parts)?;
        let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if !file.is_file() || !is_note_name(&name) {
            return Err(error("Only Markdown and text notes can be read."));
        }
        let mut bytes = Vec::new();
        File::open(&file)
            .and_then(|f| f.take(MAX_READ_BYTES + 1).read_to_end(&mut bytes))
            .map_err(io("read the note"))?;
        let version = (bytes.len() as u64 <= MAX_READ_BYTES).then(|| note_version(&bytes));
        let (text, truncated) = start_of(bytes, MAX_READ_BYTES);
        Ok(VaultText { text, truncated, version })
    }

    fn search(&self, vault: &Vault, query: &str, limit: usize) -> Result<Vec<VaultNote>, VaultError> {
        let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
        if words.is_empty() {
            return Err(error("The query is empty."));
        }
        let mut by_path = Vec::new();
        let mut by_text = Vec::new();
        let mut read = 0;
        for found in self.newest_first(vault) {
            if by_path.len() >= limit {
                break;
            }
            let path = found.path.to_lowercase();
            if words.iter().all(|word| path.contains(word)) {
                let start = read_start(&found.file, EXCERPT_BYTES).map(|(t, _)| t).unwrap_or_default();
                by_path.push(note(&found, excerpt(&start)));
                continue;
            }
            if by_text.len() >= limit || found.size > MAX_SEARCHED_NOTE_BYTES || read > MAX_SEARCHED_BYTES {
                continue;
            }
            read += found.size;
            let Ok(text) = fs::read_to_string(&found.file) else { continue };
            let haystack = format!("{path}\n{}", text.to_lowercase());
            if words.iter().all(|word| haystack.contains(word)) {
                by_text.push(note(&found, around(&text, &words[0])));
            }
        }
        by_path.extend(by_text);
        by_path.truncate(limit);
        Ok(by_path)
    }

    fn recent(&self, vault: &Vault, limit: usize) -> Result<Vec<VaultNote>, VaultError> {
        Ok(self
            .newest_first(vault)
            .iter()
            .take(limit)
            .map(|found| {
                let start = read_start(&found.file, EXCERPT_BYTES).map(|(t, _)| t).unwrap_or_default();
                note(found, excerpt(&start))
            })
            .collect())
    }

    fn create(&self, vault: &Vault, note: &str, content: &str) -> Result<String, VaultError> {
        let mut parts = note_to_write(note).map_err(refused)?;
        let name = parts.pop().expect("a note has a name");
        let folder = self.make_folders(&vault.root, &parts)?;
        let file = folder.join(&name);
        let mut opened = OpenOptions::new().write(true).create_new(true).open(&file).map_err(|e| {
            if e.kind() == ErrorKind::AlreadyExists {
                error("A note with that name exists; choose another name.")
            } else {
                io("create the note")(e)
            }
        })?;
        if let Err(e) = opened.write_all(content.as_bytes()).and_then(|()| opened.sync_all()) {
            drop(opened);
            let _ = fs::remove_file(&file);
            return Err(io("write the note")(e));
        }
        Ok(relative(&vault.root, &file))
    }

    fn whole(&self, vault: &Vault, note: &str) -> Result<WholeNote, VaultError> {
        self.whole_note(vault, note).map(|(_, whole)| whole)
    }

    fn replace(&self, vault: &Vault, note: &str, version: &str, text: &str) -> Result<(), VaultError> {
        let _changing = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let (file, whole) = self.whole_note(vault, note)?;
        if whole.version != version {
            return Err(error(NOTE_CHANGED));
        }
        let folder = file.parent().ok_or_else(|| error("The note has no folder."))?;
        let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        // Hidden, so Obsidian and the walks here skip it, and named as Syncthing names its own, so it is not synced.
        let temporary = folder.join(format!(".syncthing.{name}.{}.tmp", uuid::Uuid::new_v4().simple()));
        let permissions = fs::metadata(&file).map_err(io("read the note"))?.permissions();
        let written = (|| {
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(
                &mut options,
                std::os::unix::fs::PermissionsExt::mode(&permissions),
            );
            let mut opened = options.open(&temporary)?;
            opened.set_permissions(permissions.clone())?;
            opened.write_all(text.as_bytes())?;
            opened.sync_all()?;
            fs::rename(&temporary, &file)
        })();
        if let Err(e) = written {
            let _ = fs::remove_file(&temporary);
            return Err(io("change the note")(e));
        }
        Ok(())
    }

    fn trash(&self, vault: &Vault, note: &str, version: &str) -> Result<String, VaultError> {
        let _changing = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let (file, whole) = self.whole_note(vault, note)?;
        if whole.version != version {
            return Err(error(NOTE_CHANGED));
        }
        let (destination, missing) = self.trash_destination_of(vault, &file)?;
        if missing {
            fs::create_dir(vault.root.join(TRASH_FOLDER)).map_err(io("create .trash"))?;
        }
        let target = vault.root.join(&destination);
        // A link and a remove never write over a note that reached `.trash/` since the name was chosen.
        match fs::hard_link(&file, &target) {
            Ok(()) => {
                if let Err(e) = fs::remove_file(&file) {
                    let _ = fs::remove_file(&target);
                    return Err(io("move the note to the trash")(e));
                }
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                return Err(error(
                    "A note with that name just reached .trash, so nothing was moved. Try again.",
                ));
            }
            Err(_) => fs::rename(&file, &target).map_err(io("move the note to the trash"))?,
        }
        Ok(destination)
    }

    fn trash_destination(&self, vault: &Vault, note: &str) -> Result<String, VaultError> {
        let (file, _) = self.whole_note(vault, note)?;
        self.trash_destination_of(vault, &file).map(|(destination, _)| destination)
    }

    fn erase_written(&self, vault: &Vault, note: &str, content: &str) -> Result<WrittenNote, VaultError> {
        let parts = vault_path(note).map_err(refused)?;
        if parts.is_empty() {
            return Err(refused(VaultPathError::Empty));
        }
        // Step by step and without following a link, as `create` made the path.
        let mut file = vault.root.clone();
        let count = parts.len();
        for (at, part) in parts.iter().enumerate() {
            file.push(part);
            if self.is_excluded(&file) {
                return Ok(WrittenNote::Gone);
            }
            let metadata = match fs::symlink_metadata(&file) {
                Ok(metadata) => metadata,
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(WrittenNote::Gone),
                Err(e) => return Err(io("open the note")(e)),
            };
            let last = at + 1 == count;
            if (last && !metadata.is_file()) || (!last && !metadata.is_dir()) {
                return Ok(WrittenNote::Gone);
            }
        }
        let (text, cut) = read_start(&file, content.len() as u64).map_err(io("read the note"))?;
        if cut || text != content {
            return Ok(WrittenNote::Changed);
        }
        fs::remove_file(&file).map_err(io("delete the note"))?;
        Ok(WrittenNote::Erased)
    }

    fn sync_conflict(&self, vault: &Vault, note: &str) -> Result<SyncConflict, VaultError> {
        let file = self.plain_note(vault, &vault_path(note).map_err(refused)?)?;
        let whole = |file: &Path| match read_start(file, MAX_READ_BYTES) {
            Ok((_, true)) => {
                Err(error("A note or conflict file is longer than the read limit; merge it by hand."))
            }
            Ok((text, false)) => Ok(text),
            Err(e) => Err(io("read the note")(e)),
        };
        let text = whole(&file)?;
        let name = file.file_name().expect("a note has a name").to_string_lossy().to_string();
        let folder = file.parent().expect("a note lies in a folder");
        let mut conflicts = Vec::new();
        for entry in fs::read_dir(folder).map_err(io("list the folder"))?.flatten() {
            let other = entry.file_name().to_string_lossy().to_string();
            if entry.file_type().is_ok_and(|kind| kind.is_file()) && is_sync_conflict(&name, &other) {
                whole(&entry.path())?;
                conflicts.push(relative(&vault.root, &entry.path()));
            }
        }
        if conflicts.is_empty() {
            return Err(error("The note has no sync conflict files."));
        }
        conflicts.sort();
        Ok(SyncConflict { text, conflicts })
    }

    fn sync_conflicts(&self, vault: &Vault) -> Result<Vec<ConflictedNote>, VaultError> {
        let archive = format!("{}/{SYNC_CONFLICTS_FOLDER}/", vault.writable_folder);
        let found = self.walk(vault);
        Ok(conflicted_notes(found.iter().map(|f| f.path.as_str()).filter(|path| !path.starts_with(&archive))))
    }

    fn resolve_conflict(
        &self,
        vault: &Vault,
        note: &str,
        merged: &str,
        before: &SyncConflict,
    ) -> Result<Vec<String>, VaultError> {
        if self.sync_conflict(vault, note)? != *before {
            return Err(error("The note or its conflict files changed; read them again."));
        }
        let parts = vault_path(note).map_err(refused)?;
        let file = self.plain_note(vault, &parts)?;
        let writable = vault_path(&vault.writable_folder).map_err(refused)?;
        if writable.is_empty() {
            return Err(refused(VaultPathError::Empty));
        }
        let mut archive_parts = vec![SYNC_CONFLICTS_FOLDER.to_string()];
        archive_parts.extend(parts[..parts.len() - 1].iter().cloned());
        let archive = self.make_folders(&self.make_folders(&vault.root, &writable)?, &archive_parts)?;
        let moves: Vec<(PathBuf, PathBuf)> = before
            .conflicts
            .iter()
            .map(|conflict| {
                let from = vault.root.join(conflict);
                let to = archive.join(from.file_name().expect("a conflict file has a name"));
                (from, to)
            })
            .collect();
        if moves.iter().any(|(_, to)| fs::symlink_metadata(to).is_ok()) {
            return Err(error("A file with that name is already in the sync conflicts folder."));
        }
        let name = file.file_name().expect("a note has a name").to_string_lossy();
        let temporary = file.with_file_name(format!(".{name}{MERGE_TEMPORARY}"));
        let written = File::create(&temporary)
            .and_then(|mut opened| opened.write_all(merged.as_bytes()).and_then(|()| opened.sync_all()));
        if let Err(e) = written {
            let _ = fs::remove_file(&temporary);
            return Err(io("write the note")(e));
        }
        // Next to its target, so the rename is atomic and Obsidian or Syncthing never see half a note.
        fs::rename(&temporary, &file).map_err(io("write the note"))?;
        let mut moved = Vec::new();
        for (from, to) in moves {
            // A hard link fails on a file that exists, so nothing is moved over one.
            fs::hard_link(&from, &to).map_err(io("move a conflict file"))?;
            fs::remove_file(&from).map_err(io("move a conflict file"))?;
            moved.push(relative(&vault.root, &to));
        }
        Ok(moved)
    }
}
