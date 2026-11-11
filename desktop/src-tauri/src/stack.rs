use std::{
    collections::VecDeque,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;

use crate::login_env::login_env;

pub const BACKEND_PORT: u16 = 8080;
pub const CLIENT_PORT: u16 = 4173;
/// The app's control endpoint, which `vite preview` proxies at `/desktop`, so a browser reaches Update and Restart too.
pub const CONTROL_PORT: u16 = 4174;
const LOG_TAIL: usize = 500;
const LOG_ROTATE_BYTES: u64 = 10 * 1024 * 1024;
const STOP_GRACE: Duration = Duration::from_secs(10);
const REUSED_MODEL_SERVER_WAIT: Duration = Duration::from_secs(600);
const REUSED_SERVICE_WAIT: Duration = Duration::from_secs(30);
const UPDATE_CHECK_EVERY: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Starting,
    Running,
    Updating,
    Failed,
}

/// What a check for updates found. Failed means the fetch failed; the log says why.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Check {
    Available,
    Current,
    Failed,
    Busy,
}

#[derive(Clone, Copy)]
pub enum Screen {
    Status,
    Assistant,
}

#[derive(Serialize)]
pub struct Status {
    phase: Phase,
    detail: String,
    log: Vec<String>,
    log_path: PathBuf,
    assistant_up: bool,
}

struct Service {
    name: &'static str,
    pgid: i32,
}

struct State {
    phase: Phase,
    detail: String,
    generation: u64,
    busy: bool,
    services: Vec<Service>,
    task: Option<i32>,
}

pub struct Stack {
    repo: PathBuf,
    env: OnceLock<Vec<(String, String)>>,
    log: Arc<Log>,
    show: Box<dyn Fn(Screen) + Send + Sync>,
    state: Mutex<State>,
    update_available: AtomicBool,
}

type Job = fn(&Arc<Stack>) -> Result<(), String>;

impl Stack {
    pub fn new(
        repo: PathBuf,
        log_dir: &Path,
        show: Box<dyn Fn(Screen) + Send + Sync>,
    ) -> io::Result<Arc<Self>> {
        Ok(Arc::new(Self {
            repo,
            env: OnceLock::new(),
            log: Arc::new(Log::open(log_dir)?),
            show,
            state: Mutex::new(State {
                phase: Phase::Starting,
                detail: String::new(),
                generation: 0,
                busy: false,
                services: Vec::new(),
                task: None,
            }),
            update_available: AtomicBool::new(false),
        }))
    }

    pub fn status(&self) -> Status {
        let (phase, detail) = {
            let state = self.state.lock().unwrap();
            (state.phase, state.detail.clone())
        };
        Status {
            phase,
            detail,
            log: self.log.tail(),
            log_path: self.log.path.clone(),
            assistant_up: assistant_up(phase),
        }
    }

    pub fn assistant_up(&self) -> bool {
        assistant_up(self.state.lock().unwrap().phase)
    }

    pub fn update_available(&self) -> bool {
        self.update_available.load(Ordering::Relaxed)
    }

    /// Fetches the checkout's upstream now and then, so the client can offer Update when there is something to pull.
    pub fn watch_for_updates(self: &Arc<Self>) {
        let stack = self.clone();
        thread::spawn(move || {
            loop {
                stack.check_for_updates();
                thread::sleep(UPDATE_CHECK_EVERY);
            }
        });
    }

    /// Fetches the upstream now, unless a step is running (an update may be pulling).
    pub fn check_for_updates(&self) -> Check {
        if self.busy().is_some() {
            return Check::Busy;
        }
        self.log.line("desktop", "checking for updates");
        match behind_upstream(&self.repo, self.env()) {
            Ok(behind) => {
                self.update_available.store(behind, Ordering::Relaxed);
                let outcome = if behind { "an update is available" } else { "up to date" };
                self.log.line("desktop", outcome);
                if behind { Check::Available } else { Check::Current }
            }
            Err(reason) => {
                self.log.line("desktop", &format!("could not check for updates: {reason}"));
                Check::Failed
            }
        }
    }

    /// The step running now, while a start, restart or update holds the stack.
    pub fn busy(&self) -> Option<String> {
        let state = self.state.lock().unwrap();
        state.busy.then(|| state.detail.clone())
    }

    pub fn note(&self, text: &str) {
        self.log.line("desktop", text);
    }

    pub fn log_path(&self) -> &Path {
        &self.log.path
    }

    pub fn start(self: &Arc<Self>) {
        self.exclusive(Phase::Starting, |stack| stack.bring_up());
    }

    pub fn restart(self: &Arc<Self>) {
        self.exclusive(Phase::Starting, |stack| {
            stack.stop();
            stack.bring_up()
        });
    }

    pub fn update(self: &Arc<Self>) {
        self.exclusive(Phase::Updating, |stack| {
            stack.step(Phase::Updating, "Pulling the latest sources and building them");
            stack.run("update", "make", &["desktop-update"])?;
            stack.update_available.store(false, Ordering::Relaxed);
            stack.step(Phase::Updating, "Restarting with the new build");
            stack.stop();
            stack.bring_up()
        });
    }

    /// Stops every process this app started, whole process groups, so no grandchild keeps a port.
    pub fn stop(&self) {
        let groups: Vec<(&str, i32)> = {
            let mut state = self.state.lock().unwrap();
            state.generation += 1;
            let mut groups: Vec<_> = state.services.drain(..).map(|s| (s.name, s.pgid)).collect();
            groups.extend(state.task.take().map(|pgid| ("build", pgid)));
            groups
        };
        if groups.is_empty() {
            return;
        }
        for (name, pgid) in &groups {
            self.log.line("desktop", &format!("stopping the {name}"));
            signal(*pgid, libc::SIGTERM);
        }
        let deadline = Instant::now() + STOP_GRACE;
        while Instant::now() < deadline && groups.iter().any(|(_, pgid)| alive(*pgid)) {
            thread::sleep(Duration::from_millis(100));
        }
        for (name, pgid) in groups.iter().filter(|(_, pgid)| alive(*pgid)) {
            self.log.line("desktop", &format!("the {name} did not stop in time; killing it"));
            signal(*pgid, libc::SIGKILL);
        }
    }

    fn exclusive(self: &Arc<Self>, phase: Phase, job: Job) {
        {
            let mut state = self.state.lock().unwrap();
            if state.busy {
                drop(state);
                self.log.line("desktop", "busy; try again when the current step ends");
                return;
            }
            state.busy = true;
            state.phase = phase;
        }
        (self.show)(Screen::Status);
        let stack = self.clone();
        thread::spawn(move || {
            let result = job(&stack);
            let mut state = stack.state.lock().unwrap();
            state.busy = false;
            match result {
                Ok(()) => {
                    state.phase = Phase::Running;
                    state.detail.clear();
                    drop(state);
                    (stack.show)(Screen::Assistant);
                }
                Err(message) => {
                    if state.phase != Phase::Failed {
                        state.phase = Phase::Failed;
                        state.detail = message.clone();
                    }
                    drop(state);
                    stack.log.line("desktop", &message);
                }
            }
        });
    }

    fn bring_up(self: &Arc<Self>) -> Result<(), String> {
        let generation = self.state.lock().unwrap().generation;
        self.step(Phase::Starting, "Reading the shell environment");
        let model_port = self.model_port();

        if !self.repo.join("Makefile").is_file() {
            return Err(format!(
                "No checkout of the repository at {}. Set repo_path in the app's config.toml.",
                self.repo.display()
            ));
        }
        if !self.repo.join(".model").is_file() {
            return Err(format!(
                "No model chosen. Run `make serve` once in {} to choose and fetch one, then choose Restart.",
                self.repo.display()
            ));
        }
        self.step(Phase::Starting, "Building the client if its sources changed");
        self.run("build", "make", &["desktop-client"])?;

        self.step(Phase::Starting, "Starting the model server");
        if model_up(model_port) {
            self.log.line("desktop", &format!("a model server already answers on :{model_port}; using it"));
        } else if port_open(model_port) {
            self.log
                .line("desktop", &format!(":{model_port} is in use; waiting for its model server to answer"));
            self.wait(generation, "model server", None, Some(REUSED_MODEL_SERVER_WAIT), || {
                model_up(model_port)
            })?;
        } else {
            self.serve(generation, "model server", "make", &["serve"], &self.repo)?;
            self.wait(generation, "model server", Some("model server"), None, || model_up(model_port))?;
        }

        self.step(Phase::Starting, "Starting the backend");
        if self.reused(generation, "backend", BACKEND_PORT, backend_up)? {
            self.log.line("desktop", &format!("a backend already answers on :{BACKEND_PORT}; using it"));
        } else {
            self.serve(generation, "backend", "make", &["assistant"], &self.repo)?;
            self.wait(generation, "backend", Some("backend"), None, backend_up)?;
        }

        self.step(Phase::Starting, "Starting the client");
        if self.reused(generation, "client", CLIENT_PORT, client_up)? {
            self.log.line("desktop", &format!("a client already answers on :{CLIENT_PORT}; using it"));
        } else {
            let port = CLIENT_PORT.to_string();
            let backend = format!("BACKEND_URL=http://127.0.0.1:{BACKEND_PORT}");
            let control = format!("DESKTOP_URL=http://127.0.0.1:{CONTROL_PORT}");
            let args = [&backend, &control, "npm", "run", "preview", "--", "--port", &port, "--strictPort"];
            self.serve(generation, "client", "env", &args, &self.repo.join("client"))?;
            self.wait(generation, "client", Some("client"), None, client_up)?;
        }
        Ok(())
    }

    /// Whether a service of ours already answers on its port. A port that is open but does not answer in time belongs
    /// to another program.
    fn reused(&self, generation: u64, label: &str, port: u16, up: fn() -> bool) -> Result<bool, String> {
        if !port_open(port) {
            return Ok(false);
        }
        self.wait(generation, label, None, Some(REUSED_SERVICE_WAIT), up).map(|()| true).map_err(|_| {
            format!(":{port} is held by a program that is not the {label}. Stop it, then choose Restart.")
        })
    }

    fn model_port(&self) -> u16 {
        let env = self.env();
        ["MODEL_PORT", "OMLX_PORT"]
            .iter()
            .find_map(|name| env.iter().find(|(key, _)| key == name)?.1.parse().ok())
            .unwrap_or(8000)
    }

    fn env(&self) -> &[(String, String)] {
        self.env.get_or_init(login_env)
    }

    fn step(&self, phase: Phase, detail: &str) {
        {
            let mut state = self.state.lock().unwrap();
            state.phase = phase;
            state.detail = detail.to_owned();
        }
        self.log.line("desktop", detail);
    }

    fn spawn(&self, name: &str, program: &str, args: &[&str], dir: &Path) -> Result<Child, String> {
        self.log.line("desktop", &format!("{program} {}", args.join(" ")));
        let mut child = Command::new(program)
            .args(args)
            .current_dir(dir)
            .env_clear()
            .envs(self.env().iter().cloned())
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .map_err(|e| format!("Could not start `{program}` for the {name}: {e}"))?;
        self.log.follow(name, child.stdout.take());
        self.log.follow(name, child.stderr.take());
        Ok(child)
    }

    /// Runs a command to its end: a build or an update. Stop ends it too.
    fn run(&self, name: &str, program: &str, args: &[&str]) -> Result<(), String> {
        let mut child = self.spawn(name, program, args, &self.repo)?;
        self.state.lock().unwrap().task = Some(child.id() as i32);
        let status = child.wait().map_err(|e| e.to_string())?;
        self.state.lock().unwrap().task = None;
        if status.success() {
            Ok(())
        } else {
            Err(format!("`{program} {}` failed ({status}). The log has the details.", args.join(" ")))
        }
    }

    /// Starts a long-running service and watches it: when it stops on its own, the others are stopped too.
    fn serve(
        self: &Arc<Self>,
        generation: u64,
        name: &'static str,
        program: &str,
        args: &[&str],
        dir: &Path,
    ) -> Result<(), String> {
        let mut child = self.spawn(name, program, args, dir)?;
        let pgid = child.id() as i32;
        {
            let mut state = self.state.lock().unwrap();
            if state.generation != generation {
                signal(pgid, libc::SIGTERM);
                return Err("Stopped.".into());
            }
            state.services.push(Service { name, pgid });
        }
        let stack = self.clone();
        thread::spawn(move || {
            let status = child.wait();
            stack.exited(generation, name, pgid, status);
        });
        Ok(())
    }

    fn exited(self: &Arc<Self>, generation: u64, name: &str, pgid: i32, status: io::Result<ExitStatus>) {
        let status = status.map_or_else(|e| e.to_string(), |s| s.to_string());
        let expected = {
            let mut state = self.state.lock().unwrap();
            let expected = state.generation != generation;
            if expected {
                state.services.retain(|s| s.pgid != pgid);
            } else {
                state.phase = Phase::Failed;
                state.detail = format!("The {name} stopped ({status}). The log has the details.");
            }
            expected
        };
        self.log.line(name, &format!("exited ({status})"));
        if !expected {
            self.stop();
            (self.show)(Screen::Status);
        }
    }

    fn wait(
        &self,
        generation: u64,
        label: &str,
        owned: Option<&str>,
        timeout: Option<Duration>,
        up: impl Fn() -> bool,
    ) -> Result<(), String> {
        let started = Instant::now();
        loop {
            if up() {
                self.log.line("desktop", &format!("the {label} answers"));
                return Ok(());
            }
            {
                let state = self.state.lock().unwrap();
                if state.generation != generation {
                    return Err(format!("The {label} stopped before it answered."));
                }
                if owned.is_some_and(|name| !state.services.iter().any(|s| s.name == name)) {
                    return Err(format!("The {label} stopped before it answered. The log has the details."));
                }
            }
            if let Some(timeout) = timeout
                && started.elapsed() > timeout
            {
                return Err(format!("The {label} did not answer in {} seconds.", timeout.as_secs()));
            }
            thread::sleep(Duration::from_secs(1));
        }
    }
}

struct Log {
    path: PathBuf,
    file: Mutex<File>,
    tail: Mutex<VecDeque<String>>,
}

impl Log {
    fn open(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let path = dir.join("stack.log");
        if fs::metadata(&path).is_ok_and(|m| m.len() > LOG_ROTATE_BYTES) {
            fs::rename(&path, dir.join("stack.log.1"))?;
        }
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self { path, file: Mutex::new(file), tail: Mutex::new(VecDeque::new()) })
    }

    fn line(&self, source: &str, text: &str) {
        let line = format!("{} [{source}] {text}", chrono::Local::now().format("%H:%M:%S"));
        let _ = writeln!(self.file.lock().unwrap(), "{line}");
        let mut tail = self.tail.lock().unwrap();
        if tail.len() == LOG_TAIL {
            tail.pop_front();
        }
        tail.push_back(line);
    }

    fn tail(&self) -> Vec<String> {
        self.tail.lock().unwrap().iter().cloned().collect()
    }

    fn follow(self: &Arc<Self>, source: &str, pipe: Option<impl Read + Send + 'static>) {
        let Some(pipe) = pipe else { return };
        let source = source.to_owned();
        let log = self.clone();
        thread::spawn(move || {
            for line in BufReader::new(pipe).split(b'\n').map_while(Result::ok) {
                log.line(&source, String::from_utf8_lossy(&line).trim_end());
            }
        });
    }
}

fn signal(pgid: i32, signal: i32) {
    unsafe {
        libc::kill(-pgid, signal);
    }
}

fn alive(pgid: i32) -> bool {
    unsafe { libc::kill(-pgid, 0) == 0 }
}

/// Whether the checkout's upstream branch has commits the checkout lacks. Err says why the fetch or the count failed
/// (offline, no upstream, a key that needs a passphrase).
fn behind_upstream(repo: &Path, env: &[(String, String)]) -> Result<bool, String> {
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(repo)
            .env_clear()
            .envs(env.iter().cloned())
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("could not run git: {e}"))?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
        } else {
            Err(format!(
                "`git {}` failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    };
    git(&["fetch", "--quiet"])?;
    let count = git(&["rev-list", "--count", "HEAD..@{upstream}"])?;
    count.parse::<u32>().map(|count| count > 0).map_err(|_| format!("unexpected count from git: {count:?}"))
}

fn port_open(port: u16) -> bool {
    TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(2)).is_ok()
}

/// The status of `GET path` on loopback, or None when nothing answers in time.
fn http_status(port: u16, path: &str) -> Option<u16> {
    let mut stream =
        TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(2)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok()?;
    write!(stream, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").ok()?;
    let mut head = [0u8; 12];
    stream.read_exact(&mut head).ok()?;
    std::str::from_utf8(&head).ok()?.strip_prefix("HTTP/1.")?.get(2..5)?.parse().ok()
}

/// The Makefile's MODEL_UP: any answer but 503, which llama-server sends while it loads the model. A 401 for a
/// missing API key counts as an answer.
fn model_up(port: u16) -> bool {
    http_status(port, "/v1/models").is_some_and(|code| code != 503)
}

fn backend_up() -> bool {
    http_status(BACKEND_PORT, "/sessions") == Some(200)
}

fn client_up() -> bool {
    http_status(CLIENT_PORT, "/") == Some(200)
}

/// Cheap enough for the status view to ask often: only a running stack is up, and after a failed step the stack may
/// still be serving, which a connect tells without a request to the backend.
fn assistant_up(phase: Phase) -> bool {
    match phase {
        Phase::Running => true,
        Phase::Starting => false,
        Phase::Updating | Phase::Failed => port_open(BACKEND_PORT) && port_open(CLIENT_PORT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, net::TcpListener};

    fn answer(response: &'static str) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 256];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(response.as_bytes());
        });
        port
    }

    #[test]
    fn reads_the_status_code() {
        let port = answer("HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\n\r\n");
        assert_eq!(http_status(port, "/v1/models"), Some(401));
    }

    #[test]
    fn reads_a_status_line_split_across_writes() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0u8; 256]);
            stream.write_all(b"HTTP/1.1 2").unwrap();
            stream.flush().unwrap();
            thread::sleep(Duration::from_millis(50));
            stream.write_all(b"00 OK\r\n\r\n").unwrap();
        });
        assert_eq!(http_status(port, "/"), Some(200));
    }

    #[test]
    fn a_loading_model_server_is_not_up() {
        assert!(!model_up(answer("HTTP/1.1 503 Service Unavailable\r\n\r\n")));
        assert!(model_up(answer("HTTP/1.1 401 Unauthorized\r\n\r\n")));
    }

    #[test]
    fn a_checkout_is_behind_once_its_upstream_has_a_new_commit() {
        let dir = env::temp_dir().join(format!("pa-desktop-update-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let env: Vec<_> = env::vars().collect();
        let git = |cwd: &Path, args: &[&str]| {
            let status = Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "init.defaultBranch=main"])
                .args(args)
                .current_dir(cwd)
                .output()
                .unwrap()
                .status;
            assert!(status.success(), "git {args:?}");
        };
        let (upstream, checkout) = (dir.join("upstream"), dir.join("checkout"));
        git(&dir, &["init", "--quiet", "upstream"]);
        git(&upstream, &["commit", "--quiet", "--allow-empty", "-m", "one"]);
        git(&dir, &["clone", "--quiet", "upstream", "checkout"]);
        assert_eq!(behind_upstream(&checkout, &env), Ok(false));

        git(&upstream, &["commit", "--quiet", "--allow-empty", "-m", "two"]);
        assert_eq!(behind_upstream(&checkout, &env), Ok(true));

        git(&checkout, &["pull", "--quiet", "--ff-only"]);
        assert_eq!(behind_upstream(&checkout, &env), Ok(false));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_checkout_without_an_upstream_says_why_it_cannot_check() {
        let dir = env::temp_dir().join(format!("pa-desktop-no-upstream-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(Command::new("git").args(["init", "--quiet"]).current_dir(&dir).status().unwrap().success());
        let env: Vec<_> = env::vars().collect();
        assert!(behind_upstream(&dir, &env).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_closed_port_does_not_answer() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert_eq!(http_status(port, "/"), None);
        assert!(!port_open(port));
    }
}
