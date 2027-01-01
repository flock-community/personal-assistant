//! Runs an agent in a working copy of the user's folder, a git worktree on a branch of its own, and puts what it changed
//! on that branch. The one place that starts an agent: `crates/app/tests/egress.rs` names it.

use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use pa_application::port::outbound::Changes;
use pa_domain::delegation::{Agent, Delegation};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWriteExt as _};
use tokio::process::Command;

/// How much of what a program writes is kept.
const MAX_OUTPUT: usize = 4 * 1024 * 1024;

/// The ways a git remote is reached. Pushes to them are turned away in the environment of an agent. It is a guard against
/// a push nobody asked for, not a wall: an agent that wants to can go around it.
const REMOTES: [&str; 5] = ["https://", "http://", "ssh://", "git@", "git://"];

pub struct Workshop {
    search_path: Vec<PathBuf>,
    environment: HashMap<String, String>,
    copies: PathBuf,
}

/// What a program wrote, and whether it ended well.
struct Ran {
    ok: bool,
    out: String,
    err: String,
}

/// Stops the whole process group of an agent when it is dropped, so a command the agent started does not go on.
struct Group(Option<i32>);

impl Drop for Group {
    fn drop(&mut self) {
        if let Some(group) = self.0 {
            // SAFETY: kill takes plain numbers and touches no memory. The group is the one `process_group(0)` made.
            unsafe { libc::kill(-group, libc::SIGKILL) };
        }
    }
}

async fn read(stream: Option<impl AsyncRead + Unpin>) -> String {
    let Some(mut stream) = stream else { return String::new() };
    let (mut kept, mut buffer) = (Vec::new(), vec![0u8; 64 * 1024]);
    while let Ok(read @ 1..) = stream.read(&mut buffer).await {
        // Read on after the limit, or the program would wait for a reader.
        kept.extend_from_slice(&buffer[..read.min(MAX_OUTPUT.saturating_sub(kept.len()))]);
    }
    String::from_utf8_lossy(&kept).into_owned()
}

impl Workshop {
    pub fn new(search_path: Vec<PathBuf>, environment: HashMap<String, String>, copies: PathBuf) -> Self {
        Self { search_path, environment, copies }
    }

    pub fn program(&self, name: &str) -> Option<PathBuf> {
        let executable = |path: &PathBuf| {
            std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        };
        self.search_path.iter().map(|dir| dir.join(name)).find(executable)
    }

    /// Runs `program` in `folder` with only the variables an agent may have, in a process group of its own. Dropping the
    /// call stops the group.
    async fn run(&self, program: &str, args: &[&str], folder: &Path, input: &str) -> Result<Ran, String> {
        let path =
            self.program(program).ok_or_else(|| format!("{program} was not found on this computer."))?;
        let search_path = std::env::join_paths(&self.search_path).map_err(|_| "The PATH cannot be used.")?;
        let mut command = Command::new(path);
        command
            .args(args)
            .current_dir(folder)
            .env_clear()
            .envs(&self.environment)
            .env("PATH", search_path)
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .kill_on_drop(true);
        for (n, remote) in REMOTES.iter().enumerate() {
            command.env(format!("GIT_CONFIG_KEY_{n}"), "url.assistant-does-not-push://.pushInsteadOf");
            command.env(format!("GIT_CONFIG_VALUE_{n}"), remote);
        }
        command.env("GIT_CONFIG_COUNT", REMOTES.len().to_string());
        let mut child = command.spawn().map_err(|_| format!("{program} did not start."))?;
        let _group = Group(child.id().and_then(|id| id.try_into().ok()));
        let (stdin, out, err) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let write = async {
            if let Some(mut stdin) = stdin {
                // A program that ended before it read this says why itself.
                let _ = stdin.write_all(input.as_bytes()).await;
            }
        };
        // Ends with the program, not with its output: a server it left running keeps the output open.
        let reads = async { tokio::join!(read(out), read(err), write) };
        tokio::pin!(reads);
        let mut texts = None;
        let status = tokio::select! {
            status = child.wait() => status,
            done = &mut reads => {
                texts = Some(done);
                child.wait().await
            }
        };
        let status = status.map_err(|_| format!("{program} did not finish."))?;
        let (out, err, ()) = match texts {
            Some(texts) => texts,
            None => {
                // What the program left behind is stopped, which closes the output.
                drop(_group);
                reads.await
            }
        };
        Ok(Ran { ok: status.success(), out, err })
    }

    /// Runs git without the hooks of the repository. None when it failed.
    async fn git(&self, folder: &Path, args: &[&str]) -> Option<String> {
        let args = [&["-c", "core.hooksPath=/dev/null", "-c", "commit.gpgsign=false"], args].concat();
        let ran = self.run("git", &args, folder, "").await.ok()?;
        ran.ok.then(|| ran.out.trim().to_string())
    }

    /// The top folder of the git repository that holds `folder`, when it has a commit.
    pub async fn repository(&self, folder: &Path) -> Option<PathBuf> {
        self.git(folder, &["rev-parse", "--verify", "HEAD"]).await?;
        let top = self.git(folder, &["rev-parse", "--show-toplevel"]).await?;
        Path::new(&top).canonicalize().ok()
    }

    fn copy(&self, delegation: &Delegation) -> PathBuf {
        self.copies.join(delegation.id.to_string())
    }

    pub async fn work(
        &self,
        delegation: &Delegation,
        agent: Agent,
        folder: &Path,
        pi_model: Option<&str>,
    ) -> Result<String, String> {
        std::fs::create_dir_all(&self.copies).map_err(|_| "A working copy could not be made.")?;
        let copy = self.copy(delegation);
        let (branch, path) = (delegation.work_branch(), copy.to_string_lossy().to_string());
        self.git(folder, &["worktree", "add", "-b", &branch, &path, "HEAD"])
            .await
            .ok_or("A working copy could not be made. Is the folder still a git repository?")?;
        tracing::debug!(delegation = %delegation.id, agent = agent.id(), "an agent starts");
        // The Brief goes in over stdin: the list of processes shows arguments.
        match agent {
            Agent::Pi => {
                // No session file and no settings of the project: the agent gets the Brief and the folder.
                let mut args = vec!["--print", "--no-session", "--no-approve"];
                args.extend(pi_model.into_iter().flat_map(|model| ["--model", model]));
                let ran = self.run("pi", &args, &copy, &delegation.brief).await?;
                if ran.ok { Ok(ran.out) } else { Err(failure("Pi", &ran)) }
            }
            Agent::Claude => {
                // Auto mode: Claude Code itself judges each command, and what it would ask the user is refused.
                let args = [
                    "--print",
                    "--output-format",
                    "json",
                    "--no-session-persistence",
                    "--permission-mode",
                    "auto",
                    "--permission-prompts",
                    "none",
                    "--disallowedTools",
                    "Bash(git push *)",
                ];
                let ran = self.run("claude", &args, &copy, &delegation.brief).await?;
                let answer: Value = serde_json::from_str(ran.out.trim()).unwrap_or_default();
                match (answer["result"].as_str(), answer["is_error"].as_bool().unwrap_or(!ran.ok)) {
                    (Some(text), false) if ran.ok => Ok(text.into()),
                    (Some(text), _) => Err(format!("Claude Code stopped: {text}")),
                    (None, _) => Err(failure("Claude Code", &ran)),
                }
            }
        }
    }

    pub async fn collect(&self, delegation: &Delegation, folder: &Path) -> Changes {
        let copy = self.copy(delegation);
        if !copy.is_dir() {
            return Changes::default();
        }
        let path = copy.to_string_lossy().to_string();
        let changes = match self.commit(delegation, &copy).await {
            Some(changes) => changes,
            None => {
                let note = format!("Its changes could not be put on a branch. They are in {path}.");
                return Changes { branch: None, note };
            }
        };
        self.git(folder, &["worktree", "remove", "--force", &path]).await;
        let work = delegation.work_branch();
        if changes.branch.as_ref() != Some(&work) {
            self.git(folder, &["branch", "-D", &work]).await;
        }
        changes
    }

    /// Commits what the agent left uncommitted, and says what its branch holds.
    async fn commit(&self, delegation: &Delegation, copy: &Path) -> Option<Changes> {
        self.git(copy, &["add", "--all"]).await?;
        if !self.git(copy, &["status", "--porcelain"]).await?.is_empty() {
            let message = format!("Work by {} for the personal assistant", delegation.agent_name());
            let mut args = vec!["commit", "--quiet", "--message", &message];
            if self.git(copy, &["config", "user.email"]).await.is_none() {
                args.splice(
                    0..0,
                    ["-c", "user.name=Personal assistant", "-c", "user.email=assistant@localhost"],
                );
            }
            self.git(copy, &args).await?;
        }
        // The agent may have made a branch of its own in its copy.
        let branch = self.git(copy, &["rev-parse", "--abbrev-ref", "HEAD"]).await?;
        let branch = if branch == "HEAD" {
            let work = delegation.work_branch();
            self.git(copy, &["checkout", "--quiet", "-B", &work]).await?;
            work
        } else {
            branch
        };
        // The first entry of the log of the copy's HEAD is the commit it was made from.
        let log = self.git(copy, &["reflog", "show", "--format=%H", "HEAD"]).await?;
        let base = log.lines().last()?;
        let files = self.git(copy, &["diff", "--name-only", base, "HEAD"]).await?;
        let commits = self.git(copy, &["rev-list", "--count", &format!("{base}..HEAD")]).await?;
        if commits == "0" {
            return Some(Changes { branch: None, note: "It changed no files.".into() });
        }
        let count = files.lines().count();
        let files = if count == 1 { "1 file".to_string() } else { format!("{count} files") };
        let note = format!("Its changes to {files} are on the branch `{branch}`.");
        Some(Changes { branch: Some(branch), note })
    }
}

/// Why a program failed, from the end of what it wrote.
fn failure(name: &str, ran: &Ran) -> String {
    let text = if ran.err.trim().is_empty() { &ran.out } else { &ran.err };
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    let last = lines[lines.len().saturating_sub(5)..].join("\n");
    if last.is_empty() {
        format!("{name} stopped without saying why.")
    } else {
        format!("{name} stopped: {}", last.chars().take(1000).collect::<String>())
    }
}
