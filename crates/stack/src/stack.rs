use std::{
    collections::VecDeque,
    convert::Infallible,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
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

use crate::{
    client,
    first_run::{self, Choice, Layout, Machine},
    login_env::login_env,
};

pub const BACKEND_PORT: u16 = 18080;
pub const CLIENT_PORT: u16 = 14173;
/// The app's control endpoint, which `vite preview` proxies at `/desktop`, so a browser reaches Update and Restart too.
pub const CONTROL_PORT: u16 = 14174;
const LOG_TAIL: usize = 500;
const LOG_ROTATE_BYTES: u64 = 10 * 1024 * 1024;
const STOP_GRACE: Duration = Duration::from_secs(10);
/// oMLX and llama-server free the model's memory as they stop, which can take longer than the backend.
const MODEL_STOP_GRACE: Duration = Duration::from_secs(30);
const MODEL_SERVER: &str = "model server";
const EMBEDDING_SERVER: &str = "embedding server";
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
    /// A packaged app waits for the user to choose the model to download.
    Setup,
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
    /// Whether the app asks if the model server keeps running after it quits.
    quit_question: bool,
    choice: Option<Choice>,
    /// The bytes on disk and in all of the file being downloaded.
    progress: Option<(u64, u64)>,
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
    asking_to_quit: bool,
    choice: Option<Choice>,
    progress: Option<(u64, u64)>,
}

/// Where the stack's programs come from.
pub enum Source {
    /// A checkout of the repository, run with make, npm and git (ADR 0029).
    Checkout(PathBuf),
    /// A packaged app (ADR 0079): the backend in `bin` beside the app's own binary, the built client in `client`, and
    /// the app's config.toml, whose `model` names the model to serve. It is read at each start.
    Packaged { bin: PathBuf, client: PathBuf, config: PathBuf, updater: Updater },
}

/// The packaged app's Tauri updater, which the desktop app hands in so `pa-stack` needs no Tauri (ADR 0082).
pub struct Updater {
    /// Whether the release offers a newer version.
    pub check: Box<dyn Fn() -> Result<bool, String> + Send + Sync>,
    /// Downloads and installs the newer version and relaunches the app into it; returns only when that fails.
    pub install: Box<dyn Fn() -> Result<Infallible, String> + Send + Sync>,
}

pub struct Stack {
    source: Source,
    env: OnceLock<Vec<(String, String)>>,
    log: Arc<Log>,
    show: Box<dyn Fn(Screen) + Send + Sync>,
    state: Mutex<State>,
    update_available: AtomicBool,
}

type Job = fn(&Arc<Stack>) -> Result<(), String>;

impl Stack {
    pub fn new(
        source: Source,
        log_dir: &Path,
        show: Box<dyn Fn(Screen) + Send + Sync>,
    ) -> io::Result<Arc<Self>> {
        Ok(Arc::new(Self {
            source,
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
                asking_to_quit: false,
                choice: None,
                progress: None,
            }),
            update_available: AtomicBool::new(false),
        }))
    }

    pub fn status(&self) -> Status {
        let (phase, detail, quit_question, choice, progress) = {
            let state = self.state.lock().unwrap();
            (state.phase, state.detail.clone(), state.asking_to_quit, state.choice.clone(), state.progress)
        };
        Status {
            phase,
            detail,
            log: self.log.tail(),
            log_path: self.log.path.clone(),
            assistant_up: assistant_up(phase),
            quit_question,
            choice,
            progress,
        }
    }

    /// Whether this app started the model server, or took over one it left running, so quitting would stop it.
    pub fn owns_model_server(&self) -> bool {
        self.state.lock().unwrap().services.iter().any(|s| s.name == MODEL_SERVER)
    }

    /// Shows the question whether the model server keeps running after the app quits.
    pub fn ask_to_quit(&self) {
        self.state.lock().unwrap().asking_to_quit = true;
        (self.show)(Screen::Status);
    }

    pub fn cancel_quit(&self) {
        self.state.lock().unwrap().asking_to_quit = false;
    }

    /// Stops the stack as the app quits. A model server that keeps running is left alone, and its process group is
    /// written down so the next start takes it over.
    pub fn quit(&self, keep_model_server: bool) {
        if keep_model_server {
            let kept = {
                let mut state = self.state.lock().unwrap();
                let position = state.services.iter().position(|s| s.name == MODEL_SERVER);
                position.map(|position| state.services.remove(position).pgid)
            };
            if let Some(pgid) = kept {
                self.log.line("desktop", "leaving the model server running");
                if let Err(e) = fs::write(self.kept_path(), pgid.to_string()) {
                    self.log
                        .line("desktop", &format!("could not note the model server for the next start: {e}"));
                }
            }
        }
        self.stop();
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

    /// Fetches the upstream, or asks the Tauri updater of a packaged app, unless a step is running (an update may be
    /// pulling).
    pub fn check_for_updates(&self) -> Check {
        if self.busy().is_some() {
            return Check::Busy;
        }
        self.log.line("desktop", "checking for updates");
        let behind = match &self.source {
            Source::Checkout(repo) => behind_upstream(repo, self.env()),
            Source::Packaged { updater, .. } => (updater.check)(),
        };
        match behind {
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

    /// Writes each log line to stderr too, for a runner without a status view.
    pub fn echo_log(&self) {
        self.log.echo.store(true, Ordering::Relaxed);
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

    /// Writes the model a first run downloads into the app's config.toml, and starts the stack, which downloads it.
    pub fn choose_model(self: &Arc<Self>, name: &str) -> Result<(), String> {
        let Source::Packaged { config, .. } = &self.source else {
            return Err("A checkout chooses its model with `make serve`.".into());
        };
        let model =
            first_run::model(name).ok_or_else(|| format!("{name} is not a model the app can download"))?;
        write_config(config, "model", model.name.into())?;
        self.log.line("desktop", &format!("chose {name}"));
        self.restart();
        Ok(())
    }

    pub fn update(self: &Arc<Self>) {
        self.exclusive(Phase::Updating, |stack| match &stack.source {
            Source::Checkout(_) => {
                stack.step(Phase::Updating, "Pulling the latest sources and building them");
                stack.run("update", "make", &["desktop-update"])?;
                stack.update_available.store(false, Ordering::Relaxed);
                stack.step(Phase::Updating, "Restarting with the new build");
                stack.stop();
                stack.bring_up()
            }
            // The model server keeps running, as on a relaunch, and the new version takes it over.
            Source::Packaged { updater, .. } => {
                stack.step(Phase::Updating, "Stopping the assistant");
                stack.quit(true);
                // ponytail: one step for the download; the status shows no bytes until a user waits on a slow line.
                stack.step(
                    Phase::Updating,
                    "Downloading and installing the new version; the app relaunches after",
                );
                let Err(reason) = (updater.install)();
                stack.bring_up()?;
                Err(format!("Could not install the update: {reason}"))
            }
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
        let grace =
            if groups.iter().any(|(name, _)| *name == MODEL_SERVER) { MODEL_STOP_GRACE } else { STOP_GRACE };
        let deadline = Instant::now() + grace;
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
                    if !matches!(state.phase, Phase::Failed | Phase::Setup) {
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
        let generation = {
            let mut state = self.state.lock().unwrap();
            state.choice = None;
            state.generation
        };
        self.step(Phase::Starting, "Reading the shell environment");
        let model_port = self.model_port();

        let model = match &self.source {
            Source::Checkout(repo) => {
                if !repo.join("Makefile").is_file() {
                    return Err(format!(
                        "No checkout of the repository at {}. Set repo_path in the app's config.toml.",
                        repo.display()
                    ));
                }
                if !repo.join(".model").is_file() {
                    return Err(format!(
                        "No model chosen. Run `make serve` once in {} to choose and fetch one, then choose Restart.",
                        repo.display()
                    ));
                }
                self.step(Phase::Starting, "Building the client if its sources changed");
                self.run("build", "make", &["desktop-client"])?;
                fs::read_to_string(repo.join(".model")).unwrap_or_default().trim().to_owned()
            }
            Source::Packaged { config, .. } => {
                match read_config(config).get("model").and_then(|m| m.as_str()) {
                    Some(model) => model.to_owned(),
                    None if model_up(model_port) => {
                        return Err(format!(
                            "A model server answers on :{model_port}. Set `model` in the app's config.toml to the \
                             model it serves, then choose Restart."
                        ));
                    }
                    None => return Err(self.offer_models()),
                }
            }
        };

        self.step(Phase::Starting, "Starting the model server");
        let started = Instant::now();
        let loading = || {
            self.detail(&format!("Loading {model} in the model server ({} s)", started.elapsed().as_secs()));
            model_up(model_port)
        };
        if let Some(pgid) = self.kept_model_server(model_port) {
            self.log.line("desktop", &format!("taking over the model server left running on :{model_port}"));
            self.state.lock().unwrap().services.push(Service { name: MODEL_SERVER, pgid });
            let from = fs::metadata(self.model_log_path()).map_or(0, |meta| meta.len());
            self.log.follow_file(MODEL_SERVER, self.model_log_path(), from, pgid);
            self.wait(generation, MODEL_SERVER, None, Some(REUSED_MODEL_SERVER_WAIT), loading)?;
        } else if model_up(model_port) {
            self.log.line("desktop", &format!("a model server already answers on :{model_port}; using it"));
        } else if port_open(model_port) {
            let by = held_by(model_port);
            self.log.line(
                "desktop",
                &format!(":{model_port} is held by {by}; waiting for it to answer as a model server"),
            );
            self.wait(generation, MODEL_SERVER, None, Some(REUSED_MODEL_SERVER_WAIT), || {
                self.detail(&format!(
                    "Waiting for {by} on :{model_port} to answer as a model server ({} s)",
                    started.elapsed().as_secs()
                ));
                model_up(model_port)
            })
            .map_err(|e| format!("{e} :{model_port} is held by {by}. Stop it, then choose Restart."))?;
        } else {
            match &self.source {
                Source::Checkout(repo) => {
                    self.serve(generation, MODEL_SERVER, "make", &["serve"], repo)?;
                }
                Source::Packaged { .. } => {
                    let entry = first_run::model(&model).ok_or_else(|| {
                        format!(
                            "No model server answers on :{model_port}, and the app cannot download {model}. Start \
                             llama-server there, or remove `model` from the app's config.toml, then choose Restart."
                        )
                    })?;
                    self.serve_models(generation, entry, model_port)?;
                }
            }
            self.wait(generation, MODEL_SERVER, Some(MODEL_SERVER), None, loading)?;
            if let Source::Packaged { .. } = &self.source {
                self.wait(generation, EMBEDDING_SERVER, None, Some(REUSED_SERVICE_WAIT), || {
                    http_status(first_run::EMBED_PORT, "/health") == Some(200)
                })?;
            }
        }

        self.step(Phase::Starting, "Starting the backend");
        if self.reused(generation, "backend", BACKEND_PORT, backend_up)? {
            self.log.line("desktop", &format!("a backend already answers on :{BACKEND_PORT}; using it"));
        } else {
            match &self.source {
                Source::Checkout(repo) => {
                    self.serve(generation, "backend", "make", &["assistant"], repo)?;
                }
                Source::Packaged { bin, .. } => {
                    let data = self.data_dir();
                    fs::create_dir_all(&data)
                        .map_err(|e| format!("Could not create {}: {e}", data.display()))?;
                    let config = xdg(self.env(), "XDG_CONFIG_HOME", ".config");
                    let mut args = packaged_backend_env(&data, &config, model_port, &model);
                    args.push(bin.join("personal-assistant").display().to_string());
                    let args: Vec<&str> = args.iter().map(String::as_str).collect();
                    self.serve(generation, "backend", "env", &args, &data)?;
                }
            }
            self.wait(generation, "backend", Some("backend"), None, backend_up)?;
        }

        self.step(Phase::Starting, "Starting the client");
        if self.reused(generation, "client", CLIENT_PORT, client_up)? {
            self.log.line("desktop", &format!("a client already answers on :{CLIENT_PORT}; using it"));
            return Ok(());
        }
        match &self.source {
            Source::Checkout(repo) => {
                let port = CLIENT_PORT.to_string();
                let backend = format!("BACKEND_URL=http://127.0.0.1:{BACKEND_PORT}");
                let control = format!("DESKTOP_URL=http://127.0.0.1:{CONTROL_PORT}");
                let args =
                    [&backend, &control, "npm", "run", "preview", "--", "--port", &port, "--strictPort"];
                self.serve(generation, "client", "env", &args, &repo.join("client"))?;
                self.wait(generation, "client", Some("client"), None, client_up)
            }
            // Served by this process for as long as it runs, so a restart finds it answering and reuses it.
            Source::Packaged { client, .. } => {
                client::serve(client.clone())
                    .map_err(|e| format!("Could not serve the client on :{CLIENT_PORT}: {e}"))?;
                self.wait(generation, "client", None, Some(REUSED_SERVICE_WAIT), client_up)
            }
        }
    }

    /// Whether a service of ours already answers on its port. A port that is open but does not answer in time belongs
    /// to another program.
    fn reused(&self, generation: u64, label: &str, port: u16, up: fn() -> bool) -> Result<bool, String> {
        if !port_open(port) {
            return Ok(false);
        }
        self.wait(generation, label, None, Some(REUSED_SERVICE_WAIT), up).map(|()| true).map_err(|_| {
            format!(
                ":{port} is held by {}, which is not the {label}. Stop it, then choose Restart.",
                held_by(port)
            )
        })
    }

    /// Shows the models a first run can download, with the one that fits this machine chosen.
    fn offer_models(&self) -> String {
        let choice = Choice::for_machine(&Machine::detect());
        let mut state = self.state.lock().unwrap();
        state.phase = Phase::Setup;
        state.detail = "Choose the model to download. The assistant runs it on this machine.".into();
        state.choice = Some(choice);
        "no model chosen yet".into()
    }

    fn data_dir(&self) -> PathBuf {
        xdg(self.env(), "XDG_DATA_HOME", ".local/share")
    }

    /// Downloads what the model still needs, then starts llama-server in router mode as `make run` does, and the
    /// embedding server in its process group, so both stop, and keep running, together.
    fn serve_models(
        self: &Arc<Self>,
        generation: u64,
        model: &'static first_run::Model,
        port: u16,
    ) -> Result<(), String> {
        let layout = Layout { data: self.data_dir() };
        let machine = Machine::detect();
        for missing in layout.missing(model, &machine) {
            self.step(Phase::Starting, &format!("Downloading {}", missing.label));
            let total = missing.bytes();
            let progress = |done: u64| {
                let mut state = self.state.lock().unwrap();
                state.progress = Some((done, total));
                state.detail = format!(
                    "Downloading {}: {:.1} of {:.1} GB",
                    missing.label,
                    done as f64 / 1e9,
                    total as f64 / 1e9
                );
            };
            let fetched =
                missing.fetch(self.env(), &progress, &|pgid| self.state.lock().unwrap().task = pgid);
            self.state.lock().unwrap().progress = None;
            fetched?;
            if self.state.lock().unwrap().generation != generation {
                return Err("Stopped.".into());
            }
        }
        self.step(Phase::Starting, "Starting the model server");
        let router = layout.router_dir();
        let preset = router.join("models.ini");
        fs::create_dir_all(router.join("cache"))
            .and_then(|()| fs::write(&preset, first_run::router_preset(&layout, model, &machine)))
            .map_err(|e| format!("Could not write {}: {e}", preset.display()))?;
        let server = layout.llama_server().display().to_string();
        let cache = format!("LLAMA_CACHE={}", router.join("cache").display());
        let router_args = first_run::router_args(&preset, port);
        let args: Vec<&str> = first_run::OFFLINE_ENV
            .into_iter()
            .chain([cache.as_str(), &server])
            .chain(router_args.iter().map(String::as_str))
            .collect();
        let pgid = self.serve(generation, MODEL_SERVER, "env", &args, &router)?;
        if port_open(first_run::EMBED_PORT) {
            self.log.line("desktop", &format!("something answers on :{}; using it", first_run::EMBED_PORT));
            return Ok(());
        }
        let embedding_args = first_run::embedding_args(&layout);
        let args: Vec<&str> = first_run::OFFLINE_ENV
            .into_iter()
            .chain([server.as_str()])
            .chain(embedding_args.iter().map(String::as_str))
            .collect();
        let mut embedding = self.spawn(EMBEDDING_SERVER, "env", &args, &router, pgid)?;
        let log = self.log.clone();
        thread::spawn(move || {
            let status = embedding.wait().map_or_else(|e| e.to_string(), |s| s.to_string());
            log.line(EMBEDDING_SERVER, &format!("exited ({status})"));
        });
        Ok(())
    }

    fn model_port(&self) -> u16 {
        let env = self.env();
        ["MODEL_PORT", "OMLX_PORT"]
            .iter()
            .find_map(|name| env.iter().find(|(key, _)| key == name)?.1.parse().ok())
            .unwrap_or(8000)
    }

    fn model_log_path(&self) -> PathBuf {
        self.log.path.with_file_name("model-server.log")
    }

    fn kept_path(&self) -> PathBuf {
        self.log.path.with_file_name("model-server.pgid")
    }

    /// The process group of the model server an earlier quit left running, when it still holds the model port. The
    /// noted number alone is not trusted: after a reboot it may belong to another program, which Stop would then end.
    fn kept_model_server(&self, port: u16) -> Option<i32> {
        let noted = fs::read_to_string(self.kept_path()).ok();
        let _ = fs::remove_file(self.kept_path());
        let pgid: i32 = noted?.trim().parse().ok()?;
        let (pid, _) = holder(port)?;
        (unsafe { libc::getpgid(pid) } == pgid).then_some(pgid)
    }

    fn env(&self) -> &[(String, String)] {
        self.env.get_or_init(login_env)
    }

    fn step(&self, phase: Phase, detail: &str) {
        self.state.lock().unwrap().phase = phase;
        self.detail(detail);
        self.log.line("desktop", detail);
    }

    /// Changes what the status view says, without a line in the log.
    fn detail(&self, detail: &str) {
        self.state.lock().unwrap().detail = detail.to_owned();
    }

    /// Starts `program` in process group `group`, or in a group of its own for 0.
    fn spawn(
        &self,
        name: &str,
        program: &str,
        args: &[&str],
        dir: &Path,
        group: i32,
    ) -> Result<Child, String> {
        self.log.line("desktop", &format!("{program} {}", args.join(" ")));
        let mut command = Command::new(program);
        command
            .args(args)
            .current_dir(dir)
            .env_clear()
            .envs(self.env().iter().cloned())
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .process_group(group);
        // A model server that keeps running outlives the app, so it writes to a file: a pipe would break at the quit.
        if name == MODEL_SERVER || name == EMBEDDING_SERVER {
            let path = self.log.path.with_file_name(format!("{}.log", name.replace(' ', "-")));
            let opened =
                rotate(&path).and_then(|()| OpenOptions::new().create(true).append(true).open(&path));
            let file = opened.map_err(|e| format!("Could not open {}: {e}", path.display()))?;
            let from = file.metadata().map_or(0, |meta| meta.len());
            command.stdout(file.try_clone().map_err(|e| e.to_string())?).stderr(file);
            let child =
                command.spawn().map_err(|e| format!("Could not start `{program}` for the {name}: {e}"))?;
            self.log.follow_file(name, path, from, child.id() as i32);
            return Ok(child);
        }
        let mut child = command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Could not start `{program}` for the {name}: {e}"))?;
        self.log.follow(name, child.stdout.take());
        self.log.follow(name, child.stderr.take());
        Ok(child)
    }

    /// Runs a command to its end: a build or an update. Stop ends it too.
    fn run(&self, name: &str, program: &str, args: &[&str]) -> Result<(), String> {
        let Source::Checkout(repo) = &self.source else {
            return Err(format!("A packaged app does not run `{program}`."));
        };
        let mut child = self.spawn(name, program, args, repo, 0)?;
        self.state.lock().unwrap().task = Some(child.id() as i32);
        let status = child.wait().map_err(|e| e.to_string())?;
        self.state.lock().unwrap().task = None;
        if status.success() {
            Ok(())
        } else {
            Err(format!("`{program} {}` failed ({status}). The log has the details.", args.join(" ")))
        }
    }

    /// Starts a long-running service and watches it: when it stops on its own, the others are stopped too. Returns
    /// its process group.
    fn serve(
        self: &Arc<Self>,
        generation: u64,
        name: &'static str,
        program: &str,
        args: &[&str],
        dir: &Path,
    ) -> Result<i32, String> {
        let mut child = self.spawn(name, program, args, dir, 0)?;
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
        Ok(pgid)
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
    echo: AtomicBool,
}

impl Log {
    fn open(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let path = dir.join("stack.log");
        rotate(&path)?;
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self {
            path,
            file: Mutex::new(file),
            tail: Mutex::new(VecDeque::new()),
            echo: AtomicBool::new(false),
        })
    }

    fn line(&self, source: &str, text: &str) {
        let line = format!("{} [{source}] {text}", chrono::Local::now().format("%H:%M:%S"));
        let _ = writeln!(self.file.lock().unwrap(), "{line}");
        if self.echo.load(Ordering::Relaxed) {
            eprintln!("{line}");
        }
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

    /// Follows the lines a process group writes to a file from offset `from`, until the group ends.
    fn follow_file(self: &Arc<Self>, source: &str, path: PathBuf, from: u64, pgid: i32) {
        let Ok(mut file) = File::open(&path) else { return };
        if file.seek(SeekFrom::Start(from)).is_err() {
            return;
        }
        let source = source.to_owned();
        let log = self.clone();
        thread::spawn(move || {
            let mut reader = BufReader::new(file);
            let mut line = Vec::new();
            loop {
                match reader.read_until(b'\n', &mut line) {
                    Ok(_) if line.ends_with(b"\n") => {
                        log.line(&source, String::from_utf8_lossy(&line).trim_end());
                        line.clear();
                    }
                    Ok(0) | Err(_) if !alive(pgid) => return,
                    _ => thread::sleep(Duration::from_millis(300)),
                }
            }
        });
    }
}

/// Moves a log past LOG_ROTATE_BYTES aside to `<name>.1`.
fn rotate(path: &Path) -> io::Result<()> {
    if fs::metadata(path).is_ok_and(|m| m.len() > LOG_ROTATE_BYTES) {
        let mut aside = path.as_os_str().to_owned();
        aside.push(".1");
        fs::rename(path, aside)?;
    }
    Ok(())
}

fn signal(pgid: i32, signal: i32) {
    unsafe {
        libc::kill(-pgid, signal);
    }
}

fn alive(pgid: i32) -> bool {
    unsafe { libc::kill(-pgid, 0) == 0 }
}

/// The app's config.toml as a table; empty when it is missing or does not parse.
fn read_config(path: &Path) -> toml::Table {
    fs::read_to_string(path).ok().and_then(|text| toml::from_str(&text).ok()).unwrap_or_default()
}

/// Writes one key into the app's config.toml, beside what it holds. A file that does not parse is left as it is.
pub fn write_config(path: &Path, key: &str, value: toml::Value) -> Result<(), String> {
    let mut table = match fs::read_to_string(path) {
        Ok(text) => toml::from_str::<toml::Table>(&text)
            .map_err(|e| format!("{} does not parse: {e}", path.display()))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => toml::Table::new(),
        Err(e) => return Err(e.to_string()),
    };
    table.insert(key.into(), value);
    let text = toml::to_string(&table).map_err(|e| e.to_string())?;
    fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))
        .and_then(|()| fs::write(path, text))
        .map_err(|e| e.to_string())
}

/// `personal-assistant` in an XDG folder: `$<name>`, else `~/<default>`.
fn xdg(env: &[(String, String)], name: &str, default: &str) -> PathBuf {
    let var = |name: &str| env.iter().find(|(key, value)| key == name && !value.is_empty()).map(|(_, v)| v);
    var(name)
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(var("HOME").map_or("/", String::as_str)).join(default))
        .join("personal-assistant")
}

/// The environment `make assistant` gives the backend on Linux, in the same XDG folders, so a packaged app and a
/// checkout share the user's data. The backend creates the key file when it is missing. Web search is off: SearXNG
/// needs Docker (ADR 0079).
fn packaged_backend_env(data: &Path, config: &Path, model_port: u16, model: &str) -> Vec<String> {
    vec![
        format!("PA_PORT={BACKEND_PORT}"),
        format!("PA_DB_PATH={}", data.join("personal-assistant.db").display()),
        "PA_DB_ENCRYPTION=key-file".into(),
        format!("PA_DB_KEY_FILE={}", config.join("database.key").display()),
        "PA_ENGINE=llama-cpp".into(),
        format!("PA_MODEL_URL=http://127.0.0.1:{model_port}"),
        format!("PA_MODEL={model}"),
        "PA_EMBEDDING_URL=http://127.0.0.1:8001".into(),
        "PA_WEB_SEARCH_ENABLED=false".into(),
    ]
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

/// The pid and command of the program that listens on a loopback port, as lsof reports them.
fn holder(port: u16) -> Option<(i32, String)> {
    let output = Command::new("lsof")
        .args(["-nP", &format!("-iTCP@127.0.0.1:{port}"), "-sTCP:LISTEN", "-Fpc"])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let pid = text.lines().find_map(|line| line.strip_prefix('p'))?.parse().ok()?;
    let command = text.lines().find_map(|line| line.strip_prefix('c')).unwrap_or("a program");
    Some((pid, command.to_owned()))
}

/// The holder of a port for a message: "omlx (pid 4021)", or "a program" when lsof is missing or cannot tell.
fn held_by(port: u16) -> String {
    holder(port).map_or_else(|| "a program".to_owned(), |(pid, command)| format!("{command} (pid {pid})"))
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
        Phase::Starting | Phase::Setup => false,
        Phase::Updating | Phase::Failed => port_open(BACKEND_PORT) && port_open(CLIENT_PORT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, net::TcpListener};

    /// Reads the whole request first: closing with unread bytes resets the connection before the reply is read.
    fn read_request(stream: &TcpStream) {
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        while reader.read_line(&mut line).is_ok_and(|n| n > 0) && line != "\r\n" {
            line.clear();
        }
    }

    fn answer(response: &'static str) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            read_request(&stream);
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
            read_request(&stream);
            stream.write_all(b"HTTP/1.1 2").unwrap();
            stream.flush().unwrap();
            thread::sleep(Duration::from_millis(50));
            stream.write_all(b"00 OK\r\n\r\n").unwrap();
        });
        assert_eq!(http_status(port, "/"), Some(200));
    }

    #[test]
    fn a_packaged_backend_keeps_its_data_in_the_xdg_folders() {
        let env = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect()
        };
        let home = env(&[("HOME", "/home/u"), ("XDG_DATA_HOME", "")]);
        assert_eq!(
            xdg(&home, "XDG_DATA_HOME", ".local/share"),
            Path::new("/home/u/.local/share/personal-assistant")
        );
        let set = env(&[("HOME", "/home/u"), ("XDG_CONFIG_HOME", "/cfg")]);
        assert_eq!(xdg(&set, "XDG_CONFIG_HOME", ".config"), Path::new("/cfg/personal-assistant"));

        let backend = packaged_backend_env(Path::new("/d"), Path::new("/c"), 8000, "gemma");
        assert!(backend.contains(&"PA_DB_PATH=/d/personal-assistant.db".to_owned()), "{backend:?}");
        assert!(backend.contains(&"PA_DB_KEY_FILE=/c/database.key".to_owned()), "{backend:?}");
        assert!(backend.contains(&"PA_MODEL=gemma".to_owned()), "{backend:?}");
    }

    #[test]
    fn a_loading_model_server_is_not_up() {
        assert!(!model_up(answer("HTTP/1.1 503 Service Unavailable\r\n\r\n")));
        assert!(model_up(answer("HTTP/1.1 401 Unauthorized\r\n\r\n")));
    }

    #[test]
    fn a_packaged_app_asks_its_updater() {
        let dir = env::temp_dir().join(format!("pa-desktop-updater-{}", std::process::id()));
        let packaged = |check: fn() -> Result<bool, String>| {
            let updater = Updater { check: Box::new(check), install: Box::new(|| Err("unused".into())) };
            let source = Source::Packaged {
                bin: dir.clone(),
                client: dir.clone(),
                config: dir.join("config.toml"),
                updater,
            };
            Stack::new(source, &dir, Box::new(|_| {})).unwrap()
        };
        let offered = packaged(|| Ok(true));
        assert_eq!(offered.check_for_updates(), Check::Available);
        assert!(offered.update_available());
        assert_eq!(packaged(|| Ok(false)).check_for_updates(), Check::Current);
        assert_eq!(packaged(|| Err("no network".into())).check_for_updates(), Check::Failed);
        let _ = fs::remove_dir_all(&dir);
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
    fn names_the_program_that_holds_a_port() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert_eq!(holder(port).map(|(pid, _)| pid), Some(std::process::id() as i32));
        drop(listener);
        assert_eq!(holder(port), None);
    }

    #[test]
    fn follows_a_file_until_its_writer_ends() {
        let dir = env::temp_dir().join(format!("pa-desktop-follow-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let log = Arc::new(Log::open(&dir).unwrap());
        let path = dir.join("model-server.log");
        fs::write(&path, "from before\n").unwrap();
        let file = OpenOptions::new().append(true).open(&path).unwrap();
        let mut writer = Command::new("sh")
            .args(["-c", "echo one; printf 'tw'; sleep 0.5; echo o"])
            .stdout(file)
            .process_group(0)
            .spawn()
            .unwrap();
        log.follow_file("model server", path, "from before\n".len() as u64, writer.id() as i32);
        writer.wait().unwrap();
        thread::sleep(Duration::from_secs(1));
        let lines: Vec<_> =
            log.tail().iter().map(|line| line.split_once(' ').unwrap().1.to_owned()).collect();
        assert_eq!(lines, ["[model server] one", "[model server] two"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_closed_port_does_not_answer() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert_eq!(http_status(port, "/"), None);
        assert!(!port_open(port));
    }
}
