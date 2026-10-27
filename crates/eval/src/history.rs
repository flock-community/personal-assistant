//! The results files, which keep one row or section per run so results can be compared over time, and the reports
//! of the last run.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::Context as _;

pub fn workspace() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.canonicalize().unwrap_or(root)
}

pub fn results_file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("results").join(name)
}

/// Appends `text` to the results file, which starts with `header` when it does not exist yet. The file is
/// append-only: earlier rows and notes are never rewritten.
pub fn append(path: &Path, header: &str, text: &str) -> anyhow::Result<()> {
    let new = !path.is_file();
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .with_context(|| format!("opening {}", path.display()))?;
    if new {
        file.write_all(header.as_bytes())?;
    }
    file.write_all(text.as_bytes())?;
    println!("Appended to {}", path.display());
    Ok(())
}

/// Writes the report of this run to target/eval/<name> and prints it.
pub fn report(name: &str, text: &str) -> anyhow::Result<PathBuf> {
    println!("{text}");
    let dir = workspace().join("target/eval");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(name);
    std::fs::write(&path, text)?;
    println!("Report: {}", path.display());
    Ok(path)
}

/// The date in UTC, as the rows name it.
pub fn today() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}
