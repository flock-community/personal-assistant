//! Runs an agent in a working copy of the user's folder, a git worktree on a branch of its own, and puts what it changed
//! on that branch. The one place that starts an agent: `crates/app/tests/egress.rs` names it.

use std::collections::{HashMap, HashSet};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::NaiveDateTime;
use pa_application::port::outbound::{Changes, OnStep};
use pa_domain::delegation::{Agent, Delegation, StepKind, plain_text};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWriteExt as _};
use tokio::process::{Child, Command};

use crate::stream::Follower;

/// How much of what a program writes is kept.
const MAX_OUTPUT: usize = 4 * 1024 * 1024;

/// The ways a git remote is reached. Pushes to them are turned away in the environment of an agent. It is a guard against
/// a push nobody asked for, not a wall: an agent that wants to can go around it.
const REMOTES: [&str; 5] = ["https://", "http://", "ssh://", "git@", "git://"];

/// The refs of the repository when the work started, one on each line.
const REFS: &str = "refs";
/// The number of the agent's process and when it started.
const PROCESS: &str = "process";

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

/// How long a program has to end by itself once it is told to stop.
const GRACE: Duration = Duration::from_secs(5);

/// A program in a process group of its own. Dropping it stops the program and every command it started, and returns when
/// they are gone, so nothing writes in the working copy any more. That holds its thread up, for [`GRACE`] at most.
struct Group {
    child: Child,
    mark: Option<PathBuf>,
}

impl Drop for Group {
    fn drop(&mut self) {
        // Without an id the program has ended and was waited for.
        if let Some(pid) = self.child.id().and_then(|id| id.try_into().ok()) {
            stop(pid, || !matches!(self.child.try_wait(), Ok(None)));
        }
        if let Some(mark) = &self.mark {
            let _ = std::fs::remove_file(mark);
        }
    }
}

/// Sends `signal` to a process, or to a group when `target` is negative, and says whether there was one. 0 only asks.
fn send(target: i32, signal: i32) -> bool {
    // SAFETY: kill and getpgrp take plain numbers and touch no memory. 0, 1 and our own group are never meant.
    unsafe { target.abs() > 1 && target != -libc::getpgrp() && libc::kill(target, signal) == 0 }
}

/// Stops the program `pid`, which leads a group. Pi and Claude Code stop their own commands when they are told to end,
/// so they get the time for it. Their commands run in groups of their own, which are stopped after that as well.
fn stop(pid: i32, mut ended: impl FnMut() -> bool) {
    let mut started = family(pid);
    send(-pid, libc::SIGTERM);
    let until = Instant::now() + GRACE;
    while !ended() {
        if Instant::now() > until {
            // It can have started more by now.
            started.extend(family(pid));
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    for target in &started {
        send(*target, libc::SIGKILL);
    }
    // A killed process is gone a moment later. One that nobody waits for stays listed, so this does not wait for long.
    for _ in 0..50 {
        let all_ended = ended();
        if all_ended && !started.iter().any(|target| send(*target, 0)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What `ps` says, in UTC and in English.
fn ps(args: &[&str]) -> String {
    let said = std::process::Command::new("/bin/ps").args(args).env("TZ", "UTC").env("LC_ALL", "C").output();
    said.map(|said| String::from_utf8_lossy(&said.stdout).into_owned()).unwrap_or_default()
}

/// `pid`, everything it started, and the groups of these as negative numbers.
fn family(pid: i32) -> HashSet<i32> {
    let listed = ps(&["-A", "-o", "pid=,ppid=,pgid="]);
    let all: Vec<[i32; 3]> = listed
        .lines()
        .filter_map(|line| {
            let numbers: Vec<i32> = line.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            numbers.try_into().ok()
        })
        .collect();
    let (mut found, mut parents) = (HashSet::from([pid, -pid]), vec![pid]);
    while let Some(parent) = parents.pop() {
        for &[child, of, group] in &all {
            if of == parent && found.insert(child) {
                found.insert(-group);
                parents.push(child);
            }
        }
    }
    found
}

/// When the process `pid` started, or None when it does not run.
fn started(pid: i32) -> Option<NaiveDateTime> {
    let said = ps(&["-o", "stat=,lstart=", "-p", &pid.to_string()]);
    let (stat, at) = said.trim().split_once(char::is_whitespace)?;
    let at = at.split_whitespace().collect::<Vec<_>>().join(" ");
    if stat.starts_with('Z') { None } else { NaiveDateTime::parse_from_str(&at, "%a %b %d %H:%M:%S %Y").ok() }
}

/// Stops the agent that `mark` names, when the backend was killed and the agent works on. Its number can belong to another
/// process by now, which started at another time. Linux works that time out again each time, and can be a second off.
fn stop_left_over(mark: &Path) {
    let Ok(text) = std::fs::read_to_string(mark) else { return };
    let named = text.split_once(' ').and_then(|(pid, at)| Some((pid.parse().ok()?, at.parse().ok()?)));
    if let Some((pid, at)) = named {
        let at: NaiveDateTime = at;
        let runs = || started(pid).is_some_and(|now| (now - at).num_seconds().abs() <= 2);
        if runs() {
            tracing::info!("an agent of before the restart is stopped");
            stop(pid, || !runs());
        }
    }
    let _ = std::fs::remove_file(mark);
}

/// Reads the stream to its end. With `on_line` each line goes there, and what is kept is the line that is not complete.
async fn read(stream: Option<impl AsyncRead + Unpin>, on_line: Option<OnLine<'_>>) -> String {
    let Some(mut stream) = stream else { return String::new() };
    let (mut kept, mut buffer) = (Vec::new(), vec![0u8; 64 * 1024]);
    while let Ok(read @ 1..) = stream.read(&mut buffer).await {
        let mut rest = &buffer[..read];
        if let Some(on_line) = on_line {
            while let Some(end) = rest.iter().position(|byte| *byte == b'\n') {
                keep(&mut kept, &rest[..end]);
                on_line(&String::from_utf8_lossy(&kept));
                kept.clear();
                rest = &rest[end + 1..];
            }
        }
        keep(&mut kept, rest);
    }
    let last = String::from_utf8_lossy(&kept).into_owned();
    if let Some(on_line) = on_line {
        on_line(&last);
    }
    last
}

/// Up to the limit. What comes after it is read and dropped, or the program would wait for a reader.
fn keep(kept: &mut Vec<u8>, more: &[u8]) {
    kept.extend_from_slice(&more[..more.len().min(MAX_OUTPUT.saturating_sub(kept.len()))]);
}

type OnLine<'a> = &'a (dyn Fn(&str) + Send + Sync);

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
    /// call stops them. `mark` is a file that names the process while it runs, for [`stop_left_over`].
    async fn run(
        &self,
        program: &str,
        args: &[&str],
        folder: &Path,
        input: &str,
        on_line: Option<OnLine<'_>>,
        mark: Option<PathBuf>,
    ) -> Result<Ran, String> {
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
            .process_group(0);
        for (n, remote) in REMOTES.iter().enumerate() {
            command.env(format!("GIT_CONFIG_KEY_{n}"), "url.assistant-does-not-push://.pushInsteadOf");
            command.env(format!("GIT_CONFIG_VALUE_{n}"), remote);
        }
        command.env("GIT_CONFIG_COUNT", REMOTES.len().to_string());
        let child = command.spawn().map_err(|_| format!("{program} did not start."))?;
        let mut group = Group { child, mark };
        let pid = group.child.id().and_then(|id| id.try_into().ok());
        if let (Some(mark), Some(pid)) = (&group.mark, pid) {
            let named = started(pid).map(|at| std::fs::write(mark, format!("{pid} {at:?}")));
            if !matches!(named, Some(Ok(()))) {
                tracing::warn!(
                    "an agent could not be named, so it is not stopped when the backend is killed"
                );
            }
        }
        let child = &mut group.child;
        let (stdin, out, err) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let write = async {
            if let Some(mut stdin) = stdin {
                // A program that ended before it read this says why itself.
                let _ = stdin.write_all(input.as_bytes()).await;
            }
        };
        // Ends with the program, not with its output: a server it left running keeps the output open.
        let reads = async { tokio::join!(read(out, on_line), read(err, None), write) };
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
        // What the program left behind in its group is stopped, which closes the output.
        if let Some(pid) = pid {
            send(-pid, libc::SIGKILL);
        }
        let (out, err, ()) = match texts {
            Some(texts) => texts,
            None => reads.await,
        };
        Ok(Ran { ok: status.success(), out, err })
    }

    /// Runs git without the hooks of the repository. None when it failed.
    async fn git(&self, folder: &Path, args: &[&str]) -> Option<String> {
        self.git_on(folder, args, "").await
    }

    async fn git_on(&self, folder: &Path, args: &[&str], input: &str) -> Option<String> {
        let args = [&["-c", "core.hooksPath=/dev/null", "-c", "commit.gpgsign=false"], args].concat();
        let ran = self.run("git", &args, folder, input, None, None).await.ok()?;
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

    /// A file about the work next to its copy.
    fn beside(&self, delegation: &Delegation, what: &str) -> PathBuf {
        self.copies.join(format!("{}.{what}", delegation.id))
    }

    pub async fn work(
        &self,
        delegation: &Delegation,
        agent: Agent,
        folder: &Path,
        pi_model: Option<&str>,
        on_step: OnStep<'_>,
    ) -> Result<String, String> {
        std::fs::create_dir_all(&self.copies).map_err(|_| "A working copy could not be made.")?;
        let copy = self.copy(delegation);
        let (branch, path) = (delegation.work_branch(), copy.to_string_lossy().to_string());
        // Every ref as the agent finds it, so what it adds is told apart from what the user has.
        let refs = self.git(folder, &["for-each-ref", "--format=%(objectname) %(refname)"]).await;
        let head = self.git(folder, &["rev-parse", "HEAD"]).await;
        refs.zip(head)
            .and_then(|(refs, head)| {
                std::fs::write(self.beside(delegation, REFS), format!("{head} HEAD\n{refs}\n")).ok()
            })
            .ok_or("A working copy could not be made.")?;
        self.git(folder, &["worktree", "add", "-b", &branch, &path, "HEAD"])
            .await
            .ok_or("A working copy could not be made. Is the folder still a git repository?")?;
        tracing::debug!(delegation = %delegation.id, agent = agent.id(), "an agent starts");
        // The Brief goes in over stdin: the list of processes shows arguments. The agent keeps its own session under the
        // id of the Delegation, so the user can go on with it.
        let id = delegation.id.to_string();
        let mut args = vec!["--session-id", &id];
        match agent {
            Agent::Pi => {
                // The settings of the project are not read: the agent gets the Brief and the folder.
                args.extend(["--mode", "json", "--no-approve"]);
                args.extend(pi_model.into_iter().flat_map(|model| ["--model", model]));
            }
            // Auto mode: Claude Code itself judges each command, and what it would ask the user is refused.
            Agent::Claude => args.extend([
                "--print",
                "--verbose",
                "--output-format",
                "stream-json",
                "--permission-mode",
                "auto",
                "--permission-prompts",
                "none",
                "--disallowedTools",
                "Bash(git push *)",
            ]),
        }
        // As the program names it, which for a folder behind a link is another path.
        let real = copy.canonicalize().unwrap_or(copy.clone());
        let follower = Mutex::new(Follower::new(agent, vec![real, copy.clone()]));
        let on_line = |line: &str| follower.lock().expect("the lock is not poisoned").line(line, on_step);
        let mark = self.beside(delegation, PROCESS);
        let ran = self.run(agent.id(), &args, &copy, &delegation.brief, Some(&on_line), Some(mark)).await?;
        let answer = follower.into_inner().expect("the lock is not poisoned").answer(ran.ok);
        answer.map_err(|said| {
            let said = said
                .unwrap_or_else(|| plain_text(if ran.err.trim().is_empty() { &ran.out } else { &ran.err }));
            failure(agent, &said, on_step)
        })
    }

    pub async fn collect(&self, delegation: &Delegation, folder: &Path) -> Changes {
        let mark = self.beside(delegation, PROCESS);
        let _ = tokio::task::spawn_blocking(move || stop_left_over(&mark)).await;
        let copy = self.copy(delegation);
        if !copy.is_dir() {
            let _ = std::fs::remove_file(self.beside(delegation, REFS));
            return Changes::default();
        }
        let path = copy.to_string_lossy().to_string();
        let Some(branches) = self.commit(delegation, &copy).await else {
            let note = format!("Its changes could not be put on a branch. They are in {path}.");
            return Changes { branch: None, note };
        };
        self.git(folder, &["worktree", "remove", "--force", &path]).await;
        let work = delegation.work_branch();
        if !branches.iter().any(|(branch, _)| *branch == work) {
            self.git(folder, &["branch", "-D", &work]).await;
        }
        let _ = std::fs::remove_file(self.beside(delegation, REFS));
        let on = |(branch, files): &(String, usize)| match files {
            1 => format!("1 file are on the branch `{branch}`"),
            files => format!("{files} files are on the branch `{branch}`"),
        };
        let note = match &branches[..] {
            [] => "It changed no files.".into(),
            [one] => format!("Its changes to {}.", on(one)),
            [one, more @ ..] => {
                let more: Vec<_> = more.iter().map(on).collect();
                format!("Its changes to {}. Other changes, to {}.", on(one), more.join(", and to "))
            }
        };
        Changes { branch: branches.into_iter().next().map(|(branch, _)| branch), note }
    }

    /// Commits what the agent left uncommitted, and names the branches that hold its work, each with how many files it
    /// changed there. None when it cannot be told, and then nothing may be removed.
    ///
    /// The agent can end anywhere: on a branch it made, on a branch of the user, or on no branch. What it left is never
    /// committed to a branch of the user, and no branch is moved back.
    async fn commit(&self, delegation: &Delegation, copy: &Path) -> Option<Vec<(String, usize)>> {
        let before = std::fs::read_to_string(self.beside(delegation, REFS)).ok()?;
        let before: Vec<(&str, &str)> = before.lines().filter_map(|line| line.split_once(' ')).collect();
        let of_user = |branch: &String| {
            let name = format!("refs/heads/{branch}");
            before.iter().any(|(_, known)| *known == name)
        };
        let mut known: String = before.iter().map(|(commit, _)| format!("^{commit}\n")).collect();
        let work = delegation.work_branch();

        self.git(copy, &["add", "--all"]).await?;
        let left = !self.git(copy, &["status", "--porcelain"]).await?.is_empty();
        let mut branch = self.git(copy, &["symbolic-ref", "--quiet", "--short", "HEAD"]).await;
        let adrift = branch.is_none() && self.added(copy, "HEAD", &known).await? > 0;
        if adrift && !left {
            let holds = ["for-each-ref", "--contains", "HEAD", "--format=%(refname:short)", "refs/heads"];
            branch = self.git(copy, &holds).await?.lines().map(String::from).find(|held| !of_user(held));
        }
        if (left && branch.as_ref().is_none_or(of_user)) || (adrift && branch.is_none()) {
            // The branch for the work moves only forward. With commits that are not here, it stays as it is.
            let tip = format!("refs/heads/{work}");
            let forward = self.git(copy, &["merge-base", "--is-ancestor", &tip, "HEAD"]).await.is_some();
            let (how, name) = if forward { ("-B", work.clone()) } else { ("-b", format!("{work}-2")) };
            self.git(copy, &["checkout", "--quiet", how, &name]).await?;
            branch = Some(name);
        }
        if left {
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

        let mut holding = Vec::new();
        for branch in branch.into_iter().chain([work]) {
            let tip = format!("refs/heads/{branch}");
            if self.git(copy, &["rev-parse", "--verify", "--quiet", &tip]).await.is_none()
                || self.added(copy, &tip, &known).await? == 0
            {
                continue;
            }
            let names =
                ["log", "--first-parent", "-m", "--name-only", "--format=", "--ignore-missing", "--stdin"];
            let files = self.git_on(copy, &names, &format!("{tip}\n{known}")).await?;
            let files: HashSet<_> = files.lines().filter(|line| !line.is_empty()).collect();
            known.push_str(&format!("^{tip}\n"));
            holding.push((branch, files.len()));
        }
        Some(holding)
    }

    /// How many commits `tip` has that are not in `known`.
    async fn added(&self, copy: &Path, tip: &str, known: &str) -> Option<usize> {
        let count = ["rev-list", "--count", "--ignore-missing", "--stdin"];
        self.git_on(copy, &count, &format!("{tip}\n{known}")).await?.parse().ok()
    }
}

/// What the server of a local model says when the model and the work do not fit in memory together.
const NO_ROOM: [&str; 5] =
    ["memory guard", "prefill would require", "out of memory", "insufficient memory", "failed to allocate"];

/// Why an agent failed, from what it said. A cause the user can do something about is told in short, and the full text
/// is kept as a step.
fn failure(agent: Agent, said: &str, on_step: OnStep<'_>) -> String {
    let name = agent.name();
    // Pi says this of every session that is new.
    let told = |line: &&str| !line.trim().is_empty() && !line.contains("No project session found");
    let lines: Vec<&str> = said.lines().filter(told).collect();
    let last = lines[lines.len().saturating_sub(5)..].join("\n");
    if last.is_empty() {
        return format!("{name} stopped without saying why.");
    }
    let lower = last.to_lowercase();
    if agent == Agent::Pi && NO_ROOM.iter().any(|words| lower.contains(words)) {
        on_step(StepKind::Said, &last);
        return "The local model has too little free memory for this work. Close other apps or unload models you do not \
                use, and hand it over again. You can also choose another model for Pi, or Claude Code. The full message \
                is in the Agents view, under What it did."
            .into();
    }
    format!("{name} stopped: {}", last.chars().take(1000).collect::<String>())
}
