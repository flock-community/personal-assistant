//! ADR 0046: the core knows task Extensions only through their port, so it names none. The own crate of each, the
//! composition root, the example configuration, the documents and the scripts are where its name belongs.

use std::path::{Path, PathBuf};

const CORE: [&str; 7] = [
    "crates/domain",
    "crates/application",
    "crates/adapters",
    "crates/web",
    "crates/tui",
    "contract",
    "client/src",
];

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if path.is_dir() {
            if name != "target" && name != "node_modules" {
                files(&path, found);
            }
        } else {
            found.push(path);
        }
    }
}

/// Every line of `text` that holds `word` in any case, as "file:line".
fn lines_with(word: &str, file: &Path, text: &str, root: &Path) -> Vec<String> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| line.to_lowercase().contains(word))
        .map(|(number, _)| format!("{}:{}", file.strip_prefix(root).unwrap().display(), number + 1))
        .collect()
}

#[test]
fn the_name_of_a_task_extension_is_in_no_file_of_the_core() {
    let root = workspace();
    let mut found = Vec::new();
    for dir in CORE {
        let mut all = Vec::new();
        files(&root.join(dir), &mut all);
        assert!(!all.is_empty(), "{dir} holds no files");
        for file in all {
            // A file that is not text (an image, a database) cannot hold a name in a text.
            if let Ok(text) = std::fs::read_to_string(&file) {
                for name in ["todoist", "jira"] {
                    found.extend(lines_with(name, &file, &text, &root));
                }
            }
        }
    }
    assert!(found.is_empty(), "the core names a task Extension:\n{}", found.join("\n"));
}
