//! whisper.cpp's `whisper-server` on this machine, started on demand and installed from Settings (ADR 0068). This is
//! the one module besides the Connector process that starts programs: the server itself, and for the install
//! Homebrew or `git` and `cmake`, and `curl`. Those reach the network on their own, outside the Egress Allowlist; only
//! the install starts them. The server's own origin is on the allowlist, for the health probe.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use pa_application::port::outbound::{
    BlockedCallLog, InstallRefusal, InstallState, NotReady, SpeechServer, SpeechServerState, SpeechStatus,
    StoreError,
};
use pa_application::transcription::{SPEECH_MODELS, SpeechModel};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

use super::super::egress::{Egress, GuardedClient};

/// The whisper.cpp release the install builds on Linux. Homebrew installs its own current release on macOS.
pub const WHISPER_CPP_TAG: &str = "v1.9.5";

/// How long a server may take to load its model. large-v3-turbo loads in about two seconds on an M-series Mac.
const LOAD_TIMEOUT: Duration = Duration::from_secs(120);
const PROBE_EVERY: Duration = Duration::from_millis(250);

/// The file in the models folder that holds the process id of the server the backend started, so the next start
/// stops a server that a crash of the backend left running.
const PID_FILE: &str = "whisper-server.pid";

#[derive(Clone, Debug)]
pub struct WhisperProcessConfig {
    /// The address the server answers at, such as `http://127.0.0.1:8002`. On loopback the backend starts the
    /// server on that port; elsewhere it only uses a server that answers.
    pub base_url: String,
    /// A Whisper language code such as `nl`, or `auto`.
    pub language: String,
    /// Where the models are kept, and on Linux the build of whisper.cpp.
    pub models_dir: PathBuf,
    /// The `whisper-server` program, when the configuration names one. Otherwise it is looked up.
    pub program: Option<PathBuf>,
    /// The folders the programs are looked up in: the backend's `PATH`, then the Homebrew folders.
    pub search_path: Vec<PathBuf>,
}

struct Ours {
    child: Child,
    model: &'static str,
}

pub struct WhisperProcess {
    config: WhisperProcessConfig,
    host: Option<String>,
    port: u16,
    probe: GuardedClient,
    health: String,
    running: tokio::sync::Mutex<Option<Ours>>,
    /// What the server the backend started is doing, for a status read that does not wait for a start.
    shown: Arc<Mutex<SpeechServerState>>,
    install: Arc<Mutex<InstallState>>,
    installing: Arc<AtomicBool>,
}

impl WhisperProcess {
    /// Stops a server that an earlier run of the backend started and left running.
    pub fn new(config: WhisperProcessConfig, blocked: Arc<dyn BlockedCallLog>) -> Result<Self, String> {
        let base = config.base_url.trim().trim_end_matches('/').to_string();
        let url =
            address_of(&base).ok_or_else(|| "transcription.base_url is not an http address".to_string())?;
        let probe = Egress::allowing([base.as_str()], blocked)
            .client(|builder| {
                builder.connect_timeout(Duration::from_millis(500)).timeout(Duration::from_secs(2))
            })
            .map_err(|_| "could not build the HTTP client".to_string())?;
        let process = Self {
            host: url.loopback.then(|| url.host.clone()),
            port: url.port,
            probe,
            health: format!("{base}/health"),
            running: tokio::sync::Mutex::new(None),
            shown: Arc::new(Mutex::new(SpeechServerState::Stopped)),
            install: Arc::new(Mutex::new(InstallState::Idle)),
            installing: Arc::new(AtomicBool::new(false)),
            config,
        };
        process.stop_left_over();
        Ok(process)
    }

    fn pid_file(&self) -> PathBuf {
        self.config.models_dir.join(PID_FILE)
    }

    fn stop_left_over(&self) {
        let Ok(text) = std::fs::read_to_string(self.pid_file()) else { return };
        let _ = std::fs::remove_file(self.pid_file());
        let Ok(pid) = text.trim().parse::<u32>() else { return };
        // The id may since belong to another program: only a whisper-server is stopped.
        let command = std::process::Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", "comm="])
            .stderr(Stdio::null())
            .output();
        if command.is_ok_and(|out| String::from_utf8_lossy(&out.stdout).trim().ends_with("whisper-server")) {
            tracing::info!(pid, "stopping the whisper-server an earlier run left running");
            let _ = std::process::Command::new("kill").arg(pid.to_string()).status();
        }
    }

    fn model_file(&self, model: &SpeechModel) -> PathBuf {
        self.config.models_dir.join(model.file_name())
    }

    /// On disk with the size the list gives it.
    fn installed(&self, model: &SpeechModel) -> bool {
        std::fs::metadata(self.model_file(model)).is_ok_and(|m| m.is_file() && m.len() == model.bytes)
    }

    fn build_dir(&self) -> PathBuf {
        self.config.models_dir.join(format!("whisper.cpp-{WHISPER_CPP_TAG}"))
    }

    fn program(&self) -> Option<PathBuf> {
        if let Some(program) = &self.config.program {
            return executable(program).then(|| program.clone());
        }
        find(&self.config.search_path, "whisper-server").or_else(|| {
            let built = self.build_dir().join("build/bin/whisper-server");
            executable(&built).then_some(built)
        })
    }

    fn installer(&self) -> Option<String> {
        self.host.as_ref()?;
        let have = |name| find(&self.config.search_path, name).is_some();
        if cfg!(target_os = "macos") {
            have("brew").then(|| "Homebrew".into())
        } else if cfg!(target_os = "linux") {
            (have("git") && have("cmake") && (have("c++") || have("g++") || have("clang++")))
                .then(|| format!("a build of whisper.cpp {WHISPER_CPP_TAG}"))
        } else {
            None
        }
    }

    /// Whether anything answers at the server's address. A server that loads its model does not listen yet.
    async fn answers(&self) -> bool {
        let Ok(request) = self.probe.get(&self.health) else { return false };
        request.send().await.is_ok()
    }

    async fn healthy(&self) -> bool {
        let Ok(request) = self.probe.get(&self.health) else { return false };
        request.send().await.is_ok_and(|response| response.status().is_success())
    }

    fn show(&self, state: SpeechServerState) {
        *self.shown.lock().expect("whisper state") = state;
    }

    async fn kill(&self, ours: &mut Ours) {
        let _ = ours.child.kill().await;
        let _ = std::fs::remove_file(self.pid_file());
        tracing::info!(model = ours.model, "whisper-server stopped");
    }

    async fn start(&self, model: &'static SpeechModel) -> Result<Ours, NotReady> {
        let host = self
            .host
            .as_ref()
            .ok_or_else(|| NotReady::Failed("No Whisper server answers at transcription.base_url".into()))?;
        let program =
            self.program().ok_or_else(|| NotReady::NotInstalled("whisper-server is not installed".into()))?;
        if !self.installed(model) {
            return Err(NotReady::NotInstalled(format!("The model {} is not installed", model.name)));
        }
        let child = Command::new(&program)
            .arg("-m")
            .arg(self.model_file(model))
            .args(["--host", host, "--port", &self.port.to_string(), "-l", &self.config.language])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| NotReady::Failed("whisper-server did not start".into()))?;
        if let Some(pid) = child.id() {
            let _ = std::fs::write(self.pid_file(), pid.to_string());
        }
        tracing::info!(model = model.name, "whisper-server started");
        let mut ours = Ours { child, model: model.name };
        self.show(SpeechServerState::Loading { model: model.name.into() });
        let deadline = tokio::time::Instant::now() + LOAD_TIMEOUT;
        loop {
            if !matches!(ours.child.try_wait(), Ok(None)) {
                let _ = std::fs::remove_file(self.pid_file());
                return Err(NotReady::Failed("whisper-server stopped while it loaded the model".into()));
            }
            if self.healthy().await {
                return Ok(ours);
            }
            if tokio::time::Instant::now() >= deadline {
                self.kill(&mut ours).await;
                return Err(NotReady::Failed("whisper-server did not load the model in time".into()));
            }
            tokio::time::sleep(PROBE_EVERY).await;
        }
    }
}

#[async_trait]
impl SpeechServer for WhisperProcess {
    async fn status(&self) -> SpeechStatus {
        let ours = match self.running.try_lock() {
            Ok(mut running) => {
                let alive = running.as_mut().is_some_and(|ours| matches!(ours.child.try_wait(), Ok(None)));
                if !alive && running.take().is_some() {
                    self.show(SpeechServerState::Stopped);
                }
                alive
            }
            // A start or a stop holds it.
            Err(_) => true,
        };
        let server = if ours {
            self.shown.lock().expect("whisper state").clone()
        } else if self.answers().await {
            SpeechServerState::Elsewhere
        } else {
            SpeechServerState::Stopped
        };
        SpeechStatus {
            configured: true,
            program: self.program().map(|path| path.display().to_string()),
            installer: self.installer(),
            installed: SPEECH_MODELS
                .iter()
                .filter(|model| self.installed(model))
                .map(|model| model.name.to_string())
                .collect(),
            server,
            install: self.install.lock().expect("install state").clone(),
        }
    }

    async fn ready(&self, model: &'static SpeechModel) -> Result<(), NotReady> {
        let mut running = self.running.lock().await;
        if let Some(mut ours) = running.take() {
            if matches!(ours.child.try_wait(), Ok(None)) {
                if ours.model == model.name {
                    *running = Some(ours);
                    return Ok(());
                }
                // The user chose another model since.
                self.kill(&mut ours).await;
            }
            self.show(SpeechServerState::Stopped);
        }
        if self.answers().await {
            return Ok(());
        }
        match self.start(model).await {
            Ok(ours) => {
                self.show(SpeechServerState::Running { model: model.name.into() });
                *running = Some(ours);
                Ok(())
            }
            Err(not_ready) => {
                self.show(SpeechServerState::Stopped);
                Err(not_ready)
            }
        }
    }

    async fn stop(&self) {
        let mut running = self.running.lock().await;
        if let Some(mut ours) = running.take() {
            self.kill(&mut ours).await;
            self.show(SpeechServerState::Stopped);
        }
    }

    fn install(&self, model: &'static SpeechModel) -> Result<(), InstallRefusal> {
        if self.host.is_none() {
            return Err(InstallRefusal::NotConfigured);
        }
        if self.installing.swap(true, Ordering::SeqCst) {
            return Err(InstallRefusal::Running);
        }
        let job = Install {
            search_path: self.config.search_path.clone(),
            build_dir: self.build_dir(),
            models_dir: self.config.models_dir.clone(),
            state: self.install.clone(),
            need_program: self.program().is_none(),
            need_model: !self.installed(model),
            model,
        };
        let installing = self.installing.clone();
        let state = self.install.clone();
        tokio::spawn(async move {
            let outcome = job.run().await;
            *state.lock().expect("install state") = match outcome {
                Ok(()) => InstallState::Idle,
                Err(problem) => {
                    tracing::warn!(problem, "the Whisper install stopped");
                    InstallState::Failed(problem)
                }
            };
            installing.store(false, Ordering::SeqCst);
        });
        Ok(())
    }

    async fn remove(&self, model: &'static SpeechModel) -> Result<(), StoreError> {
        let mut running = self.running.lock().await;
        if let Some(mut ours) = running.take_if(|ours| ours.model == model.name) {
            self.kill(&mut ours).await;
            self.show(SpeechServerState::Stopped);
        }
        match std::fs::remove_file(self.model_file(model)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(StoreError("could not delete the model file".into()))
            }
            _ => Ok(()),
        }
    }
}

/// One install in the background: the program, then the model.
struct Install {
    search_path: Vec<PathBuf>,
    build_dir: PathBuf,
    models_dir: PathBuf,
    state: Arc<Mutex<InstallState>>,
    need_program: bool,
    need_model: bool,
    model: &'static SpeechModel,
}

impl Install {
    fn set(&self, state: InstallState) {
        *self.state.lock().expect("install state") = state;
    }

    fn tool(&self, name: &str) -> Result<PathBuf, String> {
        find(&self.search_path, name).ok_or_else(|| format!("{name} is not installed"))
    }

    async fn run(&self) -> Result<(), String> {
        std::fs::create_dir_all(&self.models_dir)
            .map_err(|_| format!("could not create the folder {}", self.models_dir.display()))?;
        if self.need_program {
            self.set(InstallState::Program);
            self.program().await?;
            let found = find(&self.search_path, "whisper-server").is_some()
                || executable(&self.build_dir.join("build/bin/whisper-server"));
            if !found {
                return Err("The install finished, and whisper-server is still not found".into());
            }
        }
        if self.need_model {
            self.download().await?;
        }
        Ok(())
    }

    async fn program(&self) -> Result<(), String> {
        if cfg!(target_os = "macos") {
            let brew = self.tool("brew").map_err(|_| {
                "Homebrew is not installed. Install it from brew.sh, or install whisper.cpp yourself"
                    .to_string()
            })?;
            return self.command(&brew, &["install", "whisper-cpp"]).await;
        }
        if !cfg!(target_os = "linux") {
            return Err("The install runs on macOS and Linux only".into());
        }
        let git = self.tool("git")?;
        let cmake = self.tool("cmake")?;
        let source = self.build_dir.display().to_string();
        if !self.build_dir.join("CMakeLists.txt").exists() {
            let _ = std::fs::remove_dir_all(&self.build_dir);
            let clone = ["clone", "--depth", "1", "--branch", WHISPER_CPP_TAG];
            let url = "https://github.com/ggml-org/whisper.cpp";
            self.command(&git, &[&clone[..], &[url, &source]].concat()).await?;
        }
        let build = format!("{source}/build");
        self.command(&cmake, &["-S", &source, "-B", &build, "-DCMAKE_BUILD_TYPE=Release"]).await?;
        self.command(&cmake, &["--build", &build, "--target", "whisper-server", "-j"]).await
    }

    /// Runs `program` with the search path as its `PATH`. A failure names the program and its last line of errors.
    async fn command(&self, program: &Path, args: &[&str]) -> Result<(), String> {
        let name = program.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let path = std::env::join_paths(&self.search_path)
            .map_err(|_| "the search path holds a colon".to_string())?;
        let mut child = Command::new(program)
            .args(args)
            .env("PATH", path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| format!("{name} did not start"))?;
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

    async fn download(&self) -> Result<(), String> {
        let model = self.model;
        let total = model.bytes;
        let show = |done| self.set(InstallState::Model { model: model.name.into(), done, total });
        show(0);
        let curl = self.tool("curl")?;
        let file = self.models_dir.join(model.file_name());
        let part = self.models_dir.join(format!("{}.part", model.file_name()));
        let _ = std::fs::remove_file(&part);
        let target = part.display().to_string();
        let url = model.url();
        let args = ["-L", "--fail", "--silent", "--show-error", "-o", &target, &url];
        let download = self.command(&curl, &args);
        tokio::pin!(download);
        let mut tick = tokio::time::interval(Duration::from_millis(500));
        let outcome = loop {
            tokio::select! {
                outcome = &mut download => break outcome,
                _ = tick.tick() => show(std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0)),
            }
        };
        if let Err(problem) = outcome {
            let _ = std::fs::remove_file(&part);
            return Err(problem);
        }
        show(total);
        let checked = part.clone();
        let matches = tokio::task::spawn_blocking(move || sha256_of(&checked))
            .await
            .ok()
            .flatten()
            .is_some_and(|(bytes, digest)| bytes == model.bytes && digest == model.sha256);
        if !matches {
            let _ = std::fs::remove_file(&part);
            return Err(format!("The download of {} does not match its checksum", model.name));
        }
        std::fs::rename(&part, &file).map_err(|_| format!("could not keep the model {}", model.name))
    }
}

/// The size and the SHA-256 in lowercase hex of a file.
fn sha256_of(path: &Path) -> Option<(u64, String)> {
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

fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn find(search_path: &[PathBuf], name: &str) -> Option<PathBuf> {
    search_path.iter().map(|dir| dir.join(name)).find(|path| executable(path))
}

struct Address {
    host: String,
    port: u16,
    loopback: bool,
}

/// The host and port of an `http://` address, and whether the host is loopback.
fn address_of(base: &str) -> Option<Address> {
    let rest = base.strip_prefix("http://")?;
    let authority = rest.split('/').next()?;
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !host.ends_with(':') => (host, port.parse().ok()?),
        _ => (authority, 80),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']').to_string();
    let loopback = matches!(host.as_str(), "127.0.0.1" | "localhost" | "::1");
    Some(Address { host, port, loopback })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_is_started_only_for_a_loopback_address_on_its_port() {
        let local = address_of("http://127.0.0.1:8002").unwrap();
        assert_eq!((local.host.as_str(), local.port, local.loopback), ("127.0.0.1", 8002, true));
        assert!(!address_of("http://studio.tailnet.ts.net:8002").unwrap().loopback);
        assert!(address_of("https://127.0.0.1:8002").is_none());
    }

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
