use std::fs;
use std::path::Path;

use pa_adapters::outbound::notebook::NotebookDirectory;
use pa_application::port::outbound::NotebookFolder;
use pa_domain::notebook::OWNED_BY;
use tempfile::TempDir;

fn page(title: &str, body: &str) -> String {
    format!("---\ntype: thread\n{OWNED_BY}\n---\n\n# {title}\n\n{body}\n")
}

fn files(root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, found: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, found);
            } else {
                found.push(path.strip_prefix(root).unwrap().to_string_lossy().to_string());
            }
        }
    }
    let mut found = Vec::new();
    walk(root, root, &mut found);
    found.sort();
    found
}

#[test]
fn writes_a_new_page_and_reads_it_back() {
    let vault = TempDir::new().unwrap();
    let folder = NotebookDirectory::new(vault.path());

    assert!(folder.write("Threads/House move.md", &page("House move", "We move in April."), None).unwrap());

    assert_eq!(folder.read("Threads/House move.md").unwrap(), Some(page("House move", "We move in April.")));
    assert_eq!(folder.read("Threads/Work.md").unwrap(), None);
    assert_eq!(files(vault.path()), ["Threads/House move.md"]);
}

#[test]
fn writes_over_a_page_only_while_it_holds_what_the_caller_last_read() {
    let vault = TempDir::new().unwrap();
    let folder = NotebookDirectory::new(vault.path());
    let first = page("Work", "I work at Acme.");
    folder.write("Threads/Work.md", &first, None).unwrap();
    let edited = format!("{first}My edit.\n");
    fs::write(vault.path().join("Threads/Work.md"), &edited).unwrap();

    assert!(!folder.write("Threads/Work.md", &page("Work", "I work at Globex."), Some(&first)).unwrap());
    assert_eq!(fs::read_to_string(vault.path().join("Threads/Work.md")).unwrap(), edited);

    assert!(folder.write("Threads/Work.md", &page("Work", "I work at Globex."), Some(&edited)).unwrap());
    assert_eq!(
        fs::read_to_string(vault.path().join("Threads/Work.md")).unwrap(),
        page("Work", "I work at Globex.")
    );
}

#[test]
fn never_writes_over_or_deletes_a_file_it_did_not_write_and_lists_only_what_it_owns() {
    let vault = TempDir::new().unwrap();
    let root = vault.path();
    fs::write(root.join("Ideas.md"), "# Ideas\n").unwrap();
    fs::create_dir_all(root.join("Daily")).unwrap();
    fs::write(root.join("Daily/2026-09-16.md"), "---\ntags: [daily]\n---\nowned-by: personal-assistant\n")
        .unwrap();
    fs::create_dir_all(root.join(".obsidian")).unwrap();
    fs::write(root.join(".obsidian/app.json"), "{}").unwrap();
    fs::create_dir_all(root.join(".trash")).unwrap();
    fs::write(root.join(".trash/Old.md"), page("Old", "")).unwrap();
    let folder = NotebookDirectory::new(root);
    folder.write("index.md", &page("Notebook", ""), None).unwrap();

    assert!(!folder.write("Ideas.md", &page("Ideas", ""), Some("# Ideas\n")).unwrap());
    folder.delete("Ideas.md").unwrap();
    folder.delete("Daily/2026-09-16.md").unwrap();

    assert_eq!(folder.owned().unwrap(), ["index.md"]);
    assert_eq!(
        files(root),
        [".obsidian/app.json", ".trash/Old.md", "Daily/2026-09-16.md", "Ideas.md", "index.md"]
    );
    assert_eq!(fs::read_to_string(root.join("Ideas.md")).unwrap(), "# Ideas\n");
}

#[test]
fn deletes_an_owned_page_with_its_emptied_folder_and_a_temporary_file_a_stopped_write_left_behind() {
    let vault = TempDir::new().unwrap();
    let root = vault.path();
    let folder = NotebookDirectory::new(root);
    folder
        .write("Relations/Relation a0a0.md", &page("Relation a0a0", "Pieter is my manager."), None)
        .unwrap();
    fs::create_dir_all(root.join("Threads")).unwrap();
    fs::write(root.join("Threads/.Work.md.notebook.tmp"), "My manager is Pieter.").unwrap();

    assert_eq!(folder.owned().unwrap(), ["Relations/Relation a0a0.md", "Threads/.Work.md.notebook.tmp"]);
    for path in folder.owned().unwrap() {
        folder.delete(&path).unwrap();
    }

    assert!(files(root).is_empty());
    assert!(!root.join("Relations").exists());
    assert!(!root.join("Threads").exists());
}

#[test]
fn refuses_a_page_path_that_leaves_the_folder() {
    let vault = TempDir::new().unwrap();
    let folder = NotebookDirectory::new(vault.path().join("Notebook"));

    assert!(folder.write("../Ideas.md", &page("Ideas", ""), None).is_err());
    assert!(folder.read("/etc/passwd").is_err());
    assert!(!vault.path().join("Ideas.md").exists());
}

#[test]
fn prepare_creates_the_root_subdirectories_and_initial_files() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("assistant");
    let folder = NotebookDirectory::new(&root);

    folder.prepare().unwrap();

    assert!(root.join("Threads").is_dir());
    assert!(root.join("Lexicon").is_dir());
    assert!(root.join("Relations").is_dir());
    let index = fs::read_to_string(root.join("index.md")).unwrap();
    assert!(index.contains(OWNED_BY));
    let log = fs::read_to_string(root.join("log.md")).unwrap();
    assert!(log.contains(OWNED_BY));
}

#[test]
fn prepare_is_idempotent_and_does_not_overwrite_existing_files() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("assistant");
    let folder = NotebookDirectory::new(&root);
    folder.prepare().unwrap();

    let index_before = fs::read_to_string(root.join("index.md")).unwrap();
    let log_before = fs::read_to_string(root.join("log.md")).unwrap();
    folder.prepare().unwrap();

    assert_eq!(fs::read_to_string(root.join("index.md")).unwrap(), index_before);
    assert_eq!(fs::read_to_string(root.join("log.md")).unwrap(), log_before);
}

#[test]
fn prepare_does_not_overwrite_a_user_edited_index() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("assistant");
    fs::create_dir_all(&root).unwrap();
    let user_index = "# My Notebook\n\nI edited this myself.\n";
    fs::write(root.join("index.md"), user_index).unwrap();
    let folder = NotebookDirectory::new(&root);

    folder.prepare().unwrap();

    assert_eq!(fs::read_to_string(root.join("index.md")).unwrap(), user_index);
}
