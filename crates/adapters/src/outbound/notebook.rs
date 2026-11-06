//! A directory on this machine, such as an Obsidian vault, that holds the Notebook next to the user's own notes
//! (ADR 0025). A file is owned when its frontmatter carries the owned-by line. Folders whose name starts with a dot,
//! such as `.obsidian` and `.trash`, are never entered.

use std::fs;
use std::path::{Component, Path, PathBuf};

use pa_application::port::outbound::{NotebookFolder, StoreError};
use pa_domain::notebook::{INDEX, LOG, empty_log, index_file, is_owned};

const TEMPORARY: &str = ".notebook.tmp";

pub struct NotebookDirectory {
    root: PathBuf,
}

impl NotebookDirectory {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The file at `path` inside the folder. A path that would leave the folder is refused.
    fn target(&self, path: &str) -> Result<PathBuf, StoreError> {
        let relative = Path::new(path);
        let inside = relative.components().all(|c| matches!(c, Component::Normal(_)));
        if !inside || relative.as_os_str().is_empty() {
            return Err(StoreError("a Notebook page path leaves the folder".into()));
        }
        Ok(self.root.join(relative))
    }

    fn walk(&self, dir: &Path, found: &mut Vec<String>) -> std::io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                if !name.starts_with('.') {
                    self.walk(&path, found)?;
                }
            } else if kind.is_file() && (name.ends_with(TEMPORARY) || is_owned_page(&path, &name)) {
                let relative = path.strip_prefix(&self.root).unwrap_or(&path);
                found.push(
                    relative
                        .components()
                        .map(|c| c.as_os_str().to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("/"),
                );
            }
        }
        Ok(())
    }

    /// Creates the root and the standard subdirectories, and writes `index.md` and `log.md` if they
    /// do not exist. Never overwrites files. Idempotent across restarts.
    pub fn prepare(&self) -> std::io::Result<()> {
        fs::create_dir_all(&self.root)?;
        for sub in ["Threads", "Lexicon", "Relations"] {
            fs::create_dir_all(self.root.join(sub))?;
        }
        let index = self.root.join(INDEX);
        if !index.exists() {
            fs::write(index, index_file(&[]))?;
        }
        let log = self.root.join(LOG);
        if !log.exists() {
            fs::write(log, empty_log())?;
        }
        Ok(())
    }

    fn remove_empty_parents(&self, path: &Path) {
        let mut directory = path.parent();
        while let Some(dir) = directory {
            if dir == self.root || !dir.starts_with(&self.root) || fs::remove_dir(dir).is_err() {
                return;
            }
            directory = dir.parent();
        }
    }
}

fn is_owned_page(path: &Path, name: &str) -> bool {
    name.ends_with(".md") && !name.starts_with('.') && fs::read_to_string(path).is_ok_and(|c| is_owned(&c))
}

// Only the kind of failure: a path names a Thread, and logs and errors hold no Personal Data.
fn failed(operation: &'static str) -> impl Fn(std::io::Error) -> StoreError {
    move |e| StoreError(format!("notebook folder: {operation}: {:?}", e.kind()))
}

impl NotebookFolder for NotebookDirectory {
    fn read(&self, path: &str) -> Result<Option<String>, StoreError> {
        let target = self.target(path)?;
        if !target.is_file() {
            return Ok(None);
        }
        fs::read_to_string(target).map(Some).map_err(failed("read"))
    }

    fn write(&self, path: &str, content: &str, expected: Option<&str>) -> Result<bool, StoreError> {
        let target = self.target(path)?;
        let existing = self.read(path)?;
        if existing.as_deref() != expected || existing.as_deref().is_some_and(|e| !is_owned(e)) {
            return Ok(false);
        }
        if existing.as_deref() == Some(content) {
            return Ok(true);
        }
        let parent = target.parent().expect("a page lies inside the folder");
        fs::create_dir_all(parent).map_err(failed("create a folder"))?;
        let name = target.file_name().expect("a page has a name").to_string_lossy();
        let temporary = parent.join(format!(".{name}{TEMPORARY}"));
        fs::write(&temporary, content).map_err(failed("write"))?;
        // The temporary file sits next to its target, so the rename is atomic and Obsidian never sees half a page.
        fs::rename(&temporary, &target).map_err(failed("rename"))?;
        Ok(true)
    }

    fn delete(&self, path: &str) -> Result<(), StoreError> {
        let target = self.target(path)?;
        if path.ends_with(TEMPORARY) || self.read(path)?.is_some_and(|c| is_owned(&c)) {
            if target.exists() {
                fs::remove_file(&target).map_err(failed("delete"))?;
            }
            self.remove_empty_parents(&target);
        }
        Ok(())
    }

    fn owned(&self) -> Result<Vec<String>, StoreError> {
        if !self.root.is_dir() {
            return Ok(Vec::new());
        }
        let mut found = Vec::new();
        self.walk(&self.root, &mut found).map_err(failed("list"))?;
        found.sort();
        Ok(found)
    }
}
