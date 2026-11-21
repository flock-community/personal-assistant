//! ADR 0037: the Vault folder reads only inside the Vault, never through a link that leads out, into a hidden
//! folder or into the Notebook, and writes only new notes inside its writable folder.

use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use pa_adapters::outbound::vault::VaultDirectory;
use pa_application::port::outbound::{VaultFolder, WrittenNote};
use pa_domain::vault::Vault;
use tempfile::TempDir;

struct Setup {
    _dir: TempDir,
    outside: PathBuf,
    vault: Vault,
    folder: VaultDirectory,
}

fn note(root: &Path, path: &str, text: &str, days_ago: u64) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, text).unwrap();
    let at = SystemTime::now() - Duration::from_secs(days_ago * 86_400);
    File::options().write(true).open(&file).unwrap().set_modified(at).unwrap();
}

fn setup() -> Setup {
    let dir = TempDir::new().unwrap();
    let base = fs::canonicalize(dir.path()).unwrap();
    let root = base.join("vault");
    let outside = base.join("outside");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&outside).unwrap();
    note(&outside, "secret.md", "the outside secret", 0);
    note(&root, "Journal/2026-11-10.md", "---\ntags: [day]\n---\n# Tuesday\n\nSlept badly. Called Anouk.", 1);
    note(&root, "Projects/House.md", "# House\nOffer on the flat in Kerkstraat.", 3);
    note(&root, "Recipes/Soup.md", "Leek and potato.", 30);
    note(&root, "attachment.png", "not a note", 0);
    note(&root, ".obsidian/workspace.md", "hidden settings", 0);
    note(&root, ".trash/old.md", "thrown away", 0);
    note(&root, "assistant-pages/Threads/House.md", "the Notebook's own page", 0);
    let folder = VaultDirectory::new([root.join("assistant-pages")], Some(base.clone()));
    let vault =
        Vault { root: folder.resolve(root.to_str().unwrap()).unwrap(), writable_folder: "Assistant".into() };
    Setup { _dir: dir, outside, vault, folder }
}

#[test]
fn a_vault_is_an_existing_folder_and_a_leading_tilde_is_the_home_folder() {
    let s = setup();
    assert_eq!(s.folder.resolve("~/vault").unwrap(), s.vault.root);
    assert!(s.folder.resolve("~/nowhere").is_err());
    assert!(s.folder.resolve(s.vault.root.join("Projects/House.md").to_str().unwrap()).is_err());
    assert!(s.folder.resolve("vault").is_err());
    assert!(s.folder.resolve("").is_err());
}

#[test]
fn recent_notes_are_the_newest_first_and_skip_hidden_folders_attachments_and_the_notebook() {
    let s = setup();

    let recent = s.folder.recent(&s.vault, 10).unwrap();

    let paths: Vec<&str> = recent.iter().map(|n| n.path.as_str()).collect();
    assert_eq!(paths, ["Journal/2026-11-10.md", "Projects/House.md", "Recipes/Soup.md"]);
    assert_eq!(recent[0].excerpt, "Tuesday Slept badly. Called Anouk.");
    assert!(recent[0].modified > recent[1].modified);
    assert_eq!(s.folder.recent(&s.vault, 1).unwrap().len(), 1);
}

#[test]
fn a_note_is_read_by_its_path_inside_the_vault() {
    let s = setup();
    let read = s.folder.read(&s.vault, "Projects/House.md").unwrap();
    assert_eq!(read.text, "# House\nOffer on the flat in Kerkstraat.");
    assert!(!read.truncated);
}

#[test]
fn a_path_out_of_the_vault_into_a_hidden_folder_the_notebook_or_a_file_that_is_no_note_is_refused() {
    let s = setup();
    let outside = s.outside.join("secret.md");
    for path in [
        "../outside/secret.md",
        outside.to_str().unwrap(),
        ".obsidian/workspace.md",
        ".trash/old.md",
        "assistant-pages/Threads/House.md",
        "attachment.png",
        "Projects",
        "Projects/Missing.md",
        "",
    ] {
        assert!(s.folder.read(&s.vault, path).is_err(), "{path}");
    }
}

#[test]
fn a_link_that_leads_out_of_the_vault_or_into_a_hidden_folder_is_not_followed() {
    let s = setup();
    symlink(s.outside.join("secret.md"), s.vault.root.join("link.md")).unwrap();
    symlink(&s.outside, s.vault.root.join("Linked")).unwrap();
    symlink(s.vault.root.join(".obsidian/workspace.md"), s.vault.root.join("settings.md")).unwrap();

    for path in ["link.md", "Linked/secret.md", "settings.md"] {
        assert!(s.folder.read(&s.vault, path).is_err(), "{path}");
    }
    assert!(s.folder.list(&s.vault, "Linked").is_err());
    let everywhere = s.folder.search(&s.vault, "secret", 20).unwrap();
    assert!(everywhere.is_empty(), "{everywhere:?}");
    assert!(s.folder.recent(&s.vault, 20).unwrap().iter().all(|n| !n.path.contains("link")));
}

#[test]
fn a_link_inside_the_vault_is_read_where_it_leads() {
    let s = setup();
    symlink(s.vault.root.join("Projects/House.md"), s.vault.root.join("Home.md")).unwrap();
    assert!(s.folder.read(&s.vault, "Home.md").unwrap().text.contains("Kerkstraat"));
}

#[test]
fn a_folder_lists_its_folders_first_then_its_notes_without_hidden_entries_or_the_notebook() {
    let s = setup();
    let top: Vec<(String, bool)> =
        s.folder.list(&s.vault, "").unwrap().into_iter().map(|e| (e.path, e.folder)).collect();
    assert_eq!(top, [("Journal".into(), true), ("Projects".into(), true), ("Recipes".into(), true)]);
    let projects = s.folder.list(&s.vault, "Projects/").unwrap();
    assert_eq!(projects[0].path, "Projects/House.md");
    assert!(s.folder.list(&s.vault, "../outside").is_err());
    assert!(s.folder.list(&s.vault, "Projects/House.md").is_err());
}

#[test]
fn search_finds_every_word_in_the_path_or_the_text_ignoring_case_path_matches_first() {
    let s = setup();
    note(&s.vault.root, "Inbox/Ideas.md", "Maybe a house in the dunes.", 0);

    let found = s.folder.search(&s.vault, "HOUSE", 10).unwrap();

    let paths: Vec<&str> = found.iter().map(|n| n.path.as_str()).collect();
    assert_eq!(paths, ["Projects/House.md", "Inbox/Ideas.md"]);
    assert!(found[1].excerpt.contains("house in the dunes"));
    assert_eq!(s.folder.search(&s.vault, "anouk slept", 10).unwrap()[0].path, "Journal/2026-11-10.md");
    assert!(s.folder.search(&s.vault, "anouk kerkstraat", 10).unwrap().is_empty());
    assert!(s.folder.search(&s.vault, "the notebook's own page", 10).unwrap().is_empty());
}

#[test]
fn a_new_note_is_written_in_the_writable_folder_only_and_never_over_a_file() {
    let s = setup();

    let written = s.folder.create(&s.vault, "Research/Heat pumps", "# Heat pumps").unwrap();

    assert_eq!(written, "Assistant/Research/Heat pumps.md");
    assert_eq!(fs::read_to_string(s.vault.root.join(&written)).unwrap(), "# Heat pumps");
    assert!(s.folder.create(&s.vault, "Research/Heat pumps.md", "again").is_err());
    assert_eq!(fs::read_to_string(s.vault.root.join(&written)).unwrap(), "# Heat pumps");
    for path in ["../Projects/House.md", "/tmp/x.md", ".hidden/x.md", ""] {
        assert!(s.folder.create(&s.vault, path, "x").is_err(), "{path}");
    }
    assert_eq!(
        fs::read_to_string(s.vault.root.join("Projects/House.md")).unwrap(),
        "# House\nOffer on the flat in Kerkstraat."
    );
}

#[test]
fn a_write_through_a_link_or_into_the_notebook_is_refused_and_leaves_nothing_outside() {
    let s = setup();
    symlink(&s.outside, s.vault.root.join("Assistant")).unwrap();
    assert!(s.folder.create(&s.vault, "x.md", "leak").is_err());
    assert!(!s.outside.join("x.md").exists());

    let into_notebook = Vault { writable_folder: "assistant-pages".into(), ..s.vault.clone() };
    assert!(s.folder.create(&into_notebook, "Threads/New.md", "x").is_err());
    assert!(!s.vault.root.join("assistant-pages/Threads/New.md").exists());

    fs::remove_file(s.vault.root.join("Assistant")).unwrap();
    fs::create_dir(s.vault.root.join("Assistant")).unwrap();
    symlink(&s.outside, s.vault.root.join("Assistant/Out")).unwrap();
    assert!(s.folder.create(&s.vault, "Out/x.md", "leak").is_err());
    symlink(s.outside.join("secret.md"), s.vault.root.join("Assistant/secret.md")).unwrap();
    assert!(s.folder.create(&s.vault, "secret.md", "overwritten").is_err());
    assert_eq!(fs::read_to_string(s.outside.join("secret.md")).unwrap(), "the outside secret");
}

#[test]
fn a_long_note_is_cut_at_the_read_limit() {
    let s = setup();
    note(&s.vault.root, "Long.md", &"word ".repeat(10_000), 0);
    let read = s.folder.read(&s.vault, "Long.md").unwrap();
    assert!(read.truncated);
    assert_eq!(read.text.len(), 24_000);
}

#[test]
fn erase_written_deletes_a_note_only_while_it_holds_what_the_assistant_wrote() {
    let s = setup();
    s.folder.create(&s.vault, "Research/Heat pumps", "# Heat pumps").unwrap();
    s.folder.create(&s.vault, "Plan", "# Plan").unwrap();
    fs::write(s.vault.root.join("Assistant/Plan.md"), "# Plan\n\nMy own edit.").unwrap();

    assert_eq!(
        s.folder.erase_written(&s.vault, "Research/Heat pumps", "# Heat pumps").unwrap(),
        WrittenNote::Erased
    );
    assert_eq!(s.folder.erase_written(&s.vault, "Plan", "# Plan").unwrap(), WrittenNote::Changed);
    assert_eq!(
        s.folder.erase_written(&s.vault, "Research/Heat pumps", "# Heat pumps").unwrap(),
        WrittenNote::Gone
    );

    assert!(!s.vault.root.join("Assistant/Research/Heat pumps.md").exists());
    assert_eq!(fs::read_to_string(s.vault.root.join("Assistant/Plan.md")).unwrap(), "# Plan\n\nMy own edit.");
}

#[test]
fn erase_written_follows_no_link_and_keeps_a_longer_note() {
    let s = setup();
    fs::create_dir_all(s.vault.root.join("Assistant")).unwrap();
    symlink(&s.outside, s.vault.root.join("Assistant/Out")).unwrap();
    symlink(s.outside.join("secret.md"), s.vault.root.join("Assistant/secret.md")).unwrap();
    s.folder.create(&s.vault, "Plan", "# Plan and more").unwrap();

    assert_eq!(
        s.folder.erase_written(&s.vault, "Out/secret", "the outside secret").unwrap(),
        WrittenNote::Gone
    );
    assert_eq!(s.folder.erase_written(&s.vault, "secret", "the outside secret").unwrap(), WrittenNote::Gone);
    assert_eq!(s.folder.erase_written(&s.vault, "Plan", "# Plan").unwrap(), WrittenNote::Changed);

    assert_eq!(fs::read_to_string(s.outside.join("secret.md")).unwrap(), "the outside secret");
    assert!(s.vault.root.join("Assistant/secret.md").symlink_metadata().is_ok());
}

const DAY: &str = "Journal/2026/11 - November/2026-11-19.md";
const CONFLICT_A: &str = "Journal/2026/11 - November/2026-11-19.sync-conflict-20261121-095422-Y5QQ2OF.md";
const CONFLICT_B: &str = "Journal/2026/11 - November/2026-11-19.sync-conflict-20261121-101500-ABCDEFG.md";

fn with_conflicts() -> Setup {
    let s = setup();
    note(&s.vault.root, DAY, "Ran 5 km.", 2);
    note(&s.vault.root, CONFLICT_A, "Ran 5 km. Called mum.", 1);
    note(&s.vault.root, CONFLICT_B, "Bought bread.", 0);
    note(&s.vault.root, "Journal/2026/11 - November/2026-11-20.md", "Another day.", 0);
    s
}

#[test]
fn a_sync_conflict_is_the_note_with_its_conflict_files_next_to_it() {
    let s = with_conflicts();

    let found = s.folder.sync_conflict(&s.vault, DAY).unwrap();

    assert_eq!(found.text, "Ran 5 km.");
    assert_eq!(found.conflicts, [CONFLICT_A, CONFLICT_B]);
    assert!(s.folder.sync_conflict(&s.vault, "Projects/House.md").is_err());
    assert!(s.folder.sync_conflict(&s.vault, "../outside/secret.md").is_err());
}

#[test]
fn resolving_writes_the_merge_over_the_note_and_moves_the_conflict_files_into_the_assistants_folder() {
    let s = with_conflicts();
    let before = s.folder.sync_conflict(&s.vault, DAY).unwrap();

    let moved =
        s.folder.resolve_conflict(&s.vault, DAY, "Ran 5 km. Called mum. Bought bread.", &before).unwrap();

    let archive = "Assistant/Sync conflicts/Journal/2026/11 - November";
    assert_eq!(
        moved,
        [
            format!("{archive}/2026-11-19.sync-conflict-20261121-095422-Y5QQ2OF.md"),
            format!("{archive}/2026-11-19.sync-conflict-20261121-101500-ABCDEFG.md"),
        ]
    );
    assert_eq!(fs::read_to_string(s.vault.root.join(DAY)).unwrap(), "Ran 5 km. Called mum. Bought bread.");
    assert!(!s.vault.root.join(CONFLICT_A).exists() && !s.vault.root.join(CONFLICT_B).exists());
    assert_eq!(fs::read_to_string(s.vault.root.join(&moved[0])).unwrap(), "Ran 5 km. Called mum.");
    assert_eq!(fs::read_to_string(s.vault.root.join(&moved[1])).unwrap(), "Bought bread.");
    let left: Vec<String> = fs::read_dir(s.vault.root.join("Journal/2026/11 - November"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(s.folder.sync_conflict(&s.vault, DAY).is_err());
}

#[test]
fn resolving_changes_nothing_when_the_note_changed_or_an_archived_file_is_in_the_way() {
    let s = with_conflicts();
    let before = s.folder.sync_conflict(&s.vault, DAY).unwrap();
    note(&s.vault.root, DAY, "Ran 5 km. Edited on the phone.", 0);
    assert!(s.folder.resolve_conflict(&s.vault, DAY, "merged", &before).is_err());
    assert_eq!(fs::read_to_string(s.vault.root.join(DAY)).unwrap(), "Ran 5 km. Edited on the phone.");

    let before = s.folder.sync_conflict(&s.vault, DAY).unwrap();
    note(
        &s.vault.root,
        "Assistant/Sync conflicts/Journal/2026/11 - November/2026-11-19.sync-conflict-20261121-101500-ABCDEFG.md",
        "archived before",
        0,
    );
    assert!(s.folder.resolve_conflict(&s.vault, DAY, "merged", &before).is_err());
    assert_eq!(fs::read_to_string(s.vault.root.join(DAY)).unwrap(), "Ran 5 km. Edited on the phone.");
    assert!(s.vault.root.join(CONFLICT_A).exists() && s.vault.root.join(CONFLICT_B).exists());
}

#[test]
fn resolving_follows_no_link_and_leaves_nothing_outside() {
    let s = setup();
    note(&s.vault.root, "Day.sync-conflict-20261121-095422-Y5QQ2OF.md", "conflict", 0);
    symlink(s.outside.join("secret.md"), s.vault.root.join("Day.md")).unwrap();
    assert!(s.folder.sync_conflict(&s.vault, "Day.md").is_err());

    symlink(&s.outside, s.vault.root.join("Out")).unwrap();
    note(&s.outside, "secret.sync-conflict-20261121-095422-Y5QQ2OF.md", "outside conflict", 0);
    assert!(s.folder.sync_conflict(&s.vault, "Out/secret.md").is_err());

    note(&s.vault.root, "Plan.md", "plan", 0);
    symlink(s.outside.join("secret.md"), s.vault.root.join("Plan.sync-conflict-20261121-095422-Y5QQ2OF.md"))
        .unwrap();
    assert!(s.folder.sync_conflict(&s.vault, "Plan.md").is_err());

    note(&s.vault.root, "Plan.sync-conflict-20261121-101500-ABCDEFG.md", "plan b", 0);
    let before = s.folder.sync_conflict(&s.vault, "Plan.md").unwrap();
    symlink(&s.outside, s.vault.root.join("Assistant")).unwrap();
    assert!(s.folder.resolve_conflict(&s.vault, "Plan.md", "merged", &before).is_err());
    assert_eq!(fs::read_to_string(s.vault.root.join("Plan.md")).unwrap(), "plan");
    assert_eq!(fs::read_to_string(s.outside.join("secret.md")).unwrap(), "the outside secret");
    assert!(!s.outside.join("Sync conflicts").exists());
}

#[test]
fn the_conflicted_notes_skip_the_archive_hidden_folders_and_links() {
    let s = with_conflicts();
    note(&s.vault.root, "Plan.md", "plan", 0);
    note(&s.vault.root, "Plan.sync-conflict-20261121-095422-Y5QQ2OF.md", "plan b", 0);
    note(&s.vault.root, "Assistant/Sync conflicts/Old.md", "old", 0);
    note(&s.vault.root, "Assistant/Sync conflicts/Old.sync-conflict-20261121-095422-Y5QQ2OF.md", "old b", 0);
    note(&s.vault.root, ".trash/x.md", "x", 0);
    note(&s.vault.root, ".trash/x.sync-conflict-20261121-095422-Y5QQ2OF.md", "x b", 0);
    note(&s.vault.root, "Linked.md", "linked", 0);
    symlink(
        s.outside.join("secret.md"),
        s.vault.root.join("Linked.sync-conflict-20261121-095422-Y5QQ2OF.md"),
    )
    .unwrap();

    let found = s.folder.sync_conflicts(&s.vault).unwrap();

    let found: Vec<(&str, usize)> = found.iter().map(|n| (n.path.as_str(), n.copies)).collect();
    assert_eq!(found, [(DAY, 2), ("Plan.md", 1)]);
}
