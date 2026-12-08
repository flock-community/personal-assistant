//! ADR 0046: the core knows task Extensions only through their port, so it names none. The Todoist Extension's own
//! crate, the composition root, the example configuration, the documents and the scripts are where its name belongs.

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
fn the_word_todoist_is_in_no_file_of_the_core() {
    let root = workspace();
    let mut found = Vec::new();
    for dir in CORE {
        let mut all = Vec::new();
        files(&root.join(dir), &mut all);
        assert!(!all.is_empty(), "{dir} holds no files");
        for file in all {
            // A file that is not text (an image, a database) cannot hold a name in a text.
            if let Ok(text) = std::fs::read_to_string(&file) {
                found.extend(lines_with("todoist", &file, &text, &root));
            }
        }
    }
    assert!(found.is_empty(), "the core names a task Extension:\n{}", found.join("\n"));
}

/// The banks the build ships an Extension for (ADR 0078). Like a task Extension, the core knows one only through its
/// port. A bank's export format is another thing: the Transaction file reader knows each CSV profile by the bank that
/// writes it (ADR 0074), so that reader, its tests and their fixtures may name one.
const BANKS: [&str; 1] = ["bunq"];

const FILE_FORMATS: [&str; 3] = [
    "crates/adapters/src/outbound/transaction_files.rs",
    "crates/adapters/tests/money.rs",
    "crates/adapters/tests/fixtures/money",
];

#[test]
fn no_file_of_the_core_names_a_bank_extension_except_where_its_export_is_read() {
    let root = workspace();
    let mut found = Vec::new();
    for dir in CORE {
        let mut all = Vec::new();
        files(&root.join(dir), &mut all);
        for file in all {
            if FILE_FORMATS.iter().any(|allowed| file.starts_with(root.join(allowed))) {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&file) {
                for bank in BANKS {
                    found.extend(lines_with(bank, &file, &text, &root));
                }
            }
        }
    }
    assert!(found.is_empty(), "the core names a bank Extension:\n{}", found.join("\n"));
}
