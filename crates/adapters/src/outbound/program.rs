//! The programs an install or a download runs, such as `curl` (ADR 0068, ADR 0092). They reach the network on their own,
//! outside the Egress Allowlist, so the egress test names the modules that may use `program::run`.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt as _, BufReader, Lines};
use tokio::process::{Child, ChildStdout, Command};

/// Runs `program` with `search_path` as its `PATH`. A lock on `stdout` holds for as long as the program lives, also when
/// the backend is killed and the program is not. A failure names the program and its last line of errors.
///
/// `input` is what the program reads: a secret goes there, since the list of processes shows `args`.
pub async fn run(
    search_path: &[PathBuf],
    program: &Path,
    args: &[&str],
    input: &str,
    stdout: Stdio,
) -> Result<(), String> {
    let name = program.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let path = std::env::join_paths(search_path).map_err(|_| "the search path holds a colon".to_string())?;
    let mut child = Command::new(program)
        .args(args)
        .env("PATH", path)
        .stdin(if input.is_empty() { Stdio::null() } else { Stdio::piped() })
        .stdout(stdout)
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| format!("{name} did not start"))?;
    if let Some(mut stdin) = child.stdin.take() {
        // A program that stopped before it read this says why itself.
        let _ = stdin.write_all(input.as_bytes()).await;
    }
    let mut last = String::new();
    if let Some(stderr) = child.stderr.take() {
        let mut lines = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if !line.trim().is_empty() {
                last = line.trim().chars().take(200).collect();
            }
        }
    }
    let status = child.wait().await.map_err(|_| format!("{name} did not finish"))?;
    if status.success() {
        Ok(())
    } else if last.is_empty() {
        Err(format!("{name} failed"))
    } else {
        Err(format!("{name} failed: {last}"))
    }
}

/// Starts a program of Hugging Face, such as `hf auth login`, whose answers come line by line on its output. Dropping the
/// child stops it.
pub fn start(
    search_path: &[PathBuf],
    program: &Path,
    args: &[&str],
) -> Option<(Child, Lines<BufReader<ChildStdout>>)> {
    let mut child = Command::new(program)
        .args(args)
        .env("PATH", std::env::join_paths(search_path).ok()?)
        .envs([("PYTHONUNBUFFERED", "1"), ("HF_HUB_DISABLE_TELEMETRY", "1"), ("DO_NOT_TRACK", "1")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .ok()?;
    let lines = BufReader::new(child.stdout.take()?).lines();
    Some((child, lines))
}

/// The size and the SHA-256 in lowercase hex of a file.
pub fn sha256_of(path: &Path) -> Option<(u64, String)> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut bytes = 0u64;
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        bytes += read as u64;
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Some((bytes, digest))
}

pub fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

pub fn find(search_path: &[PathBuf], name: &str) -> Option<PathBuf> {
    search_path.iter().map(|dir| dir.join(name)).find(|path| executable(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_hashed_in_full() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_of(&path).unwrap(),
            (3, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_string())
        );
    }
}
