//! Ableton Live on this machine (ADR 0077): the Remote Script the Feature installs, the loopback link to it, the start
//! of Live, and the `ableton` Connector the model prepares a set through. The link reaches 127.0.0.1 only, so nothing
//! here leaves the machine.

use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use pa_application::port::outbound::{Connector, ConnectorError};
use pa_domain::ableton::{
    DESIGN_BRIEF, DevicePlan, MAX_EFFECTS, MAX_NAME_CHARS, MAX_SETTINGS, MAX_TEMPO, MAX_TRACKS,
    MAX_VALUE_CHARS, MIN_TEMPO, SetPlan, Setting, TrackPlan, tempo_text,
};
use pa_domain::connector::{ApprovalChoice, ConnectorTool, ToolKind};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

/// The port the Remote Script listens on. The script names it too.
pub const DEFAULT_PORT: u16 = 19745;
/// The name Live lists the Remote Script under, as a Control Surface: the name of its folder.
pub const CONTROL_SURFACE: &str = "PersonalAssistant";

const SCRIPT: &str = include_str!("ableton/remote_script.py");
const MAX_REPLY_BYTES: u64 = 1_000_000;
const PING_WAIT: Duration = Duration::from_millis(1500);
const COMMAND_WAIT: Duration = Duration::from_secs(30);
/// A track comes with its devices in one command, and Live takes a moment to load each.
const TRACK_WAIT: Duration = Duration::from_secs(60);

/// The `VERSION` of the Remote Script this build ships. A Live that started before an update still runs an older one.
fn shipped_version() -> u64 {
    SCRIPT
        .lines()
        .find_map(|line| line.strip_prefix("VERSION = "))
        .and_then(|version| version.trim().parse().ok())
        .unwrap_or_default()
}

/// Where Live is on this machine. Each is None when it was neither configured nor found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbletonSetup {
    /// Live's program: an `.exe`, or an `.app` on macOS.
    pub program: Option<PathBuf>,
    pub user_library: Option<PathBuf>,
    pub port: u16,
}

/// The folders of this machine that Live is looked for in, from the environment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    pub home: Option<PathBuf>,
    /// `%ProgramData%` on Windows.
    pub program_data: Option<PathBuf>,
    /// `/Applications` on macOS.
    pub applications: Option<PathBuf>,
}

impl AbletonSetup {
    /// The configured paths, and for an empty one the place Live's installer uses, when it exists.
    pub fn find(program: &str, user_library: &str, places: &Places) -> Self {
        let configured = |path: &str| (!path.trim().is_empty()).then(|| PathBuf::from(path.trim()));
        Self {
            program: configured(program).or_else(|| find_program(places)),
            user_library: configured(user_library).or_else(|| find_user_library(places)),
            port: DEFAULT_PORT,
        }
    }
}

fn folders(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    found.sort();
    found
}

/// The 12 of `Ableton Live 12 Suite.exe` or `Ableton Live 12 Suite.app`.
fn live_version(program: &Path) -> u32 {
    let name = program.file_stem().unwrap_or_default().to_string_lossy().to_string();
    name.split_whitespace()
        .find_map(|word| word.split('.').next().and_then(|number| number.parse().ok()))
        .unwrap_or_default()
}

/// The newest Live the installer put on this machine, a full edition before a trial.
fn find_program(places: &Places) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    if let Some(program_data) = &places.program_data {
        for folder in folders(&program_data.join("Ableton")) {
            let name = folder.file_name().unwrap_or_default().to_string_lossy().to_string();
            let program = folder.join("Program").join(format!("Ableton {name}.exe"));
            if name.starts_with("Live ") && program.is_file() {
                found.push(program);
            }
        }
    }
    if let Some(applications) = &places.applications {
        found.extend(folders(applications).into_iter().filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
            name.starts_with("Ableton Live") && name.ends_with(".app")
        }));
    }
    let trial = |path: &PathBuf| path.to_string_lossy().contains("Trial");
    found.sort_by_key(|path| (!trial(path), live_version(path), path.clone()));
    found.pop()
}

fn find_user_library(places: &Places) -> Option<PathBuf> {
    let home = places.home.as_ref()?;
    ["Documents", "Music"]
        .into_iter()
        .map(|folder| home.join(folder).join("Ableton").join("User Library"))
        .find(|path| path.is_dir())
}

/// The Remote Script in Live's User Library, compared with the one this build ships.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptState {
    Missing,
    /// An older one is there: an install replaces it, and Live loads the new one when it starts again.
    Outdated,
    Current,
}

/// Why Live did not do what the link asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LinkError {
    /// Nothing listens on the port, or it did not answer in time: Live is not running, or the Control Surface is not
    /// chosen.
    NotAnswering,
    /// Live answered that it could not do it.
    Failed,
}

/// A Live that answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answering {
    /// Live's version, such as "12.0.25".
    pub live: String,
    /// It runs an older Remote Script than this build ships, loaded before an update: it does not know the commands
    /// of this build until Live starts again.
    pub script_outdated: bool,
}

/// Live on this machine, as the Connector and the Feature share it.
pub struct AbletonLive {
    setup: AbletonSetup,
    on: AtomicBool,
    /// The Live this backend started still runs, so it is not started again. A Live the user closed can be.
    started: Arc<AtomicBool>,
    /// How long `prepare` waits for a Live it started.
    start_wait: Duration,
    answered: AtomicBool,
    first_answer: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl AbletonLive {
    pub fn new(setup: AbletonSetup, on: bool) -> Self {
        Self {
            setup,
            on: AtomicBool::new(on),
            started: Arc::new(AtomicBool::new(false)),
            start_wait: Duration::from_secs(180),
            answered: AtomicBool::new(false),
            first_answer: OnceLock::new(),
        }
    }

    /// What to do the first time Live answers, whoever asked: the Feature keeps that it is set up. A second hook is
    /// ignored.
    pub fn on_first_answer(&self, hook: Box<dyn Fn() + Send + Sync>) {
        let _ = self.first_answer.set(hook);
    }

    /// Forgets that Live answered, so its next answer counts as the first again.
    pub fn forget_answer(&self) {
        self.answered.store(false, Ordering::Relaxed);
    }

    #[must_use]
    pub fn with_start_wait(mut self, wait: Duration) -> Self {
        self.start_wait = wait;
        self
    }

    pub fn setup(&self) -> &AbletonSetup {
        &self.setup
    }

    /// The user's switch. Off, the Connector offers no tools.
    pub fn on(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    pub fn set_on(&self, on: bool) {
        self.on.store(on, Ordering::Relaxed);
    }

    fn script_file(&self) -> Option<PathBuf> {
        let library = self.setup.user_library.as_ref()?;
        Some(library.join("Remote Scripts").join(CONTROL_SURFACE).join("__init__.py"))
    }

    pub fn script(&self) -> ScriptState {
        let Some(installed) = self.script_file().and_then(|file| std::fs::read_to_string(file).ok()) else {
            return ScriptState::Missing;
        };
        if installed.replace("\r\n", "\n") == SCRIPT.replace("\r\n", "\n") {
            ScriptState::Current
        } else {
            ScriptState::Outdated
        }
    }

    /// Writes the Remote Script into Live's User Library, over an older one.
    pub fn install_script(&self) -> Result<(), &'static str> {
        let file = self.script_file().ok_or("Live's User Library was not found.")?;
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, SCRIPT));
        written.map_err(|_| "The Remote Script could not be written into Live's User Library.")
    }

    /// Removes the folder of the Remote Script. Live keeps the one it loaded until it is closed.
    pub fn remove_script(&self) -> Result<(), &'static str> {
        let Some(folder) = self.script_file().and_then(|file| file.parent().map(Path::to_path_buf)) else {
            return Ok(());
        };
        if !folder.exists() {
            return Ok(());
        }
        std::fs::remove_dir_all(folder)
            .map_err(|_| "The Remote Script could not be removed from Live's User Library.")
    }

    /// The Live that answers. None while none does.
    pub async fn answers(&self) -> Option<Answering> {
        let reply = self.request(&json!({"cmd": "ping"}), PING_WAIT).await.ok()?;
        let live = reply["live"].as_str()?.to_string();
        if !self.answered.swap(true, Ordering::Relaxed)
            && let Some(hook) = self.first_answer.get()
        {
            hook();
        }
        Some(Answering {
            live,
            script_outdated: reply["script"].as_u64().unwrap_or_default() < shipped_version(),
        })
    }

    /// Starts Live and does not wait for it. While the Live it started still runs, it is not started again.
    pub fn start(&self) -> Result<(), &'static str> {
        let program = self.setup.program.as_ref().ok_or("Live's program was not found on this machine.")?;
        if self.started.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        let mut command = if program.extension().is_some_and(|extension| extension == "app") {
            let mut open = tokio::process::Command::new("open");
            open.arg("-a").arg(program);
            open
        } else {
            tokio::process::Command::new(program)
        };
        let spawned = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        let Ok(mut child) = spawned else {
            self.started.store(false, Ordering::SeqCst);
            return Err("Live could not be started.");
        };
        let started = self.started.clone();
        tokio::spawn(async move {
            let _ = child.wait().await;
            started.store(false, Ordering::SeqCst);
        });
        tracing::info!("started Ableton Live");
        Ok(())
    }

    async fn request(&self, request: &Value, wait: Duration) -> Result<Value, LinkError> {
        let exchange = async {
            let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, self.setup.port)).await?;
            stream.write_all(format!("{request}\n").as_bytes()).await?;
            let mut line = String::new();
            BufReader::new(stream).take(MAX_REPLY_BYTES).read_line(&mut line).await?;
            Ok::<_, std::io::Error>(line)
        };
        let line = match tokio::time::timeout(wait, exchange).await {
            Ok(Ok(line)) => line,
            _ => return Err(LinkError::NotAnswering),
        };
        let mut reply: Value = serde_json::from_str(&line).map_err(|_| LinkError::NotAnswering)?;
        if reply["ok"] == json!(true) { Ok(reply["result"].take()) } else { Err(LinkError::Failed) }
    }

    /// Live's library and the open set, in one command.
    async fn library(&self) -> Result<Library, LinkError> {
        let reply = self.request(&json!({"cmd": "library"}), COMMAND_WAIT).await?;
        let names = |key: &str| -> Vec<String> {
            reply[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|name| name.as_str().map(str::to_string))
                .collect()
        };
        Ok(Library {
            tempo: reply["tempo"].as_f64().unwrap_or_default(),
            tracks: names("tracks"),
            instruments: names("instruments"),
            drums: names("drums"),
            effects: names("audio_effects"),
        })
    }
}

/// What Live's browser offers, by the names it lists, and the tempo and the track names of the open set. A drum kit is
/// a file, listed with its extension.
#[derive(Default)]
struct Library {
    tempo: f64,
    tracks: Vec<String>,
    instruments: Vec<String>,
    drums: Vec<String>,
    effects: Vec<String>,
}

fn kit_name(file: &str) -> &str {
    file.strip_suffix(".adg").unwrap_or(file)
}

fn held<'a>(names: &'a [String], wanted: &str, shown: fn(&str) -> &str) -> Option<&'a String> {
    names.iter().find(|name| shown(name).eq_ignore_ascii_case(wanted))
}

impl Library {
    /// The browser path of an instrument or a drum kit, by the name the model was shown.
    fn instrument(&self, name: &str) -> Option<Value> {
        held(&self.instruments, name, |n| n)
            .map(|found| json!(["instruments", found]))
            .or_else(|| held(&self.drums, name, kit_name).map(|found| json!(["drums", found])))
    }

    fn effect(&self, name: &str) -> Option<Value> {
        held(&self.effects, name, |n| n).map(|found| json!(["audio_effects", found]))
    }
}

fn failed(text: &str) -> ConnectorError {
    ConnectorError(text.into())
}

const SCRIPT_OUTDATED: &str = "The Live that runs has an older Remote Script than this build ships, so nothing was changed. Ask the user to close Live and start it again; when the Features page offers an update of the Remote Script, they install that first.";

/// A device of a plan: its name, or an object with its name and settings, each a parameter with its value.
#[derive(Deserialize)]
#[serde(untagged, expecting = "a device is a name, or an object with a name and settings")]
enum DeviceArguments {
    Name(String),
    Device(DeviceObject),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeviceObject {
    name: String,
    settings: Option<BTreeMap<String, SettingValue>>,
}

#[derive(Deserialize)]
#[serde(untagged, expecting = "the value of a setting is a text, such as 5 ms, or a number")]
enum SettingValue {
    Text(String),
    Number(serde_json::Number),
}

impl From<DeviceArguments> for DevicePlan {
    fn from(device: DeviceArguments) -> Self {
        match device {
            DeviceArguments::Name(name) => DevicePlan::plain(name),
            DeviceArguments::Device(device) => DevicePlan {
                name: device.name,
                settings: device
                    .settings
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(parameter, value)| Setting {
                        parameter,
                        value: match value {
                            SettingValue::Text(text) => text,
                            SettingValue::Number(number) => number.to_string(),
                        },
                    })
                    .collect(),
            },
        }
    }
}

/// A track without a name or an instrument is read, and refused by the check of the plan with a sentence that says so.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TrackArguments {
    #[serde(default)]
    name: String,
    instrument: Option<DeviceArguments>,
    effects: Option<Vec<DeviceArguments>>,
}

/// The arguments of `prepare`. A key the plan does not have, such as a misspelt one, is refused: what it held would be
/// lost without a word, and the user would allow a plan that is not the one the model meant.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanArguments {
    tempo: Option<f64>,
    tracks: Vec<TrackArguments>,
}

/// The Set plan in the arguments of `prepare`.
fn plan(arguments: &str) -> Result<SetPlan, ConnectorError> {
    let arguments: PlanArguments = serde_json::from_str(arguments)
        .map_err(|why| failed(&format!("The arguments are not a plan of a set: {why}.")))?;
    let tracks = arguments
        .tracks
        .into_iter()
        .map(|track| TrackPlan {
            name: track.name,
            instrument: track.instrument.map_or_else(|| DevicePlan::plain(""), Into::into),
            effects: track.effects.unwrap_or_default().into_iter().map(Into::into).collect(),
        })
        .collect();
    SetPlan::checked(arguments.tempo, tracks).map_err(|why| failed(&why))
}

/// A loaded device in the result: its name, and each setting as the parameter Live set and the value it shows now,
/// such as `Drift: Env 1 Attack 5.00 ms`.
fn applied(name: &str, reply: &Value) -> String {
    let set: Vec<String> = reply["applied"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|setting| {
            let parameter = setting["parameter"].as_str().unwrap_or_default();
            format!("{parameter} {}", setting["shows"].as_str().unwrap_or_default().trim())
        })
        .collect();
    if set.is_empty() { name.to_string() } else { format!("{name}: {}", set.join(", ")) }
}

/// The settings Live could not make on a loaded device, with the names of the device's parameters for the model to
/// tell the user what it has.
fn not_set(name: &str, track: &str, reply: &Value) -> Option<String> {
    let unknown: Vec<&str> = reply["unknown"].as_array()?.iter().filter_map(Value::as_str).collect();
    if unknown.is_empty() {
        return None;
    }
    let parameters: Vec<&str> =
        reply["parameters"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    Some(format!(
        "{} on {name} of {track}, which has {}",
        unknown.join(", "),
        if parameters.is_empty() { "no such parameter".to_string() } else { parameters.join(", ") }
    ))
}

/// What `prepare` did so far, for its result and for the sentence of a failure midway.
#[derive(Default)]
struct Report {
    done: Vec<String>,
    left_out: Vec<String>,
    not_loaded: Vec<String>,
    unset: Vec<String>,
}

impl Report {
    /// What was left out or not set, each as a sentence after a space. Empty when the plan went in whole.
    fn shortfalls(&self) -> String {
        let mut text = String::new();
        if !self.left_out.is_empty() {
            text.push_str(&format!(
                " Left out, because Live's library does not hold them: {}.",
                self.left_out.join("; ")
            ));
        }
        if !self.not_loaded.is_empty() {
            text.push_str(&format!(" Live could not load: {}.", self.not_loaded.join("; ")));
        }
        if !self.unset.is_empty() {
            text.push_str(&format!(" Not set: {}.", self.unset.join("; ")));
        }
        text
    }

    /// Why `prepare` stopped at a step, with what is in the set by then, so the model plans only the rest.
    fn stopped(&self, why: LinkError, in_doubt: &str) -> ConnectorError {
        let why = match why {
            LinkError::NotAnswering => "Live stopped answering while the set was prepared.",
            LinkError::Failed => "Live could not do a step of the plan.",
        };
        let before = if self.done.is_empty() {
            "Nothing was added before that.".to_string()
        } else {
            format!("Added before that: {}.", self.done.join("; "))
        };
        failed(&format!("{why} {before}{} {in_doubt}, and nothing after it was added.", self.shortfalls()))
    }

    /// Adds what Live answered for a track: the devices it loaded with what their settings show, and the ones it did not.
    fn track(&mut self, track: &TrackPlan, sent: &[&DevicePlan], reply: &Value) {
        let mut loaded = Vec::new();
        for (at, device) in sent.iter().enumerate() {
            let answer = &reply["devices"][at];
            let place = format!("{} on {}", device.name, track.name);
            if answer["loaded"] == json!(true) {
                loaded.push(applied(&device.name, answer));
                self.unset.extend(not_set(&device.name, &track.name, answer));
            } else if answer["error"] == json!("not-found") {
                self.left_out.push(place);
            } else {
                self.not_loaded.push(place);
            }
        }
        self.done.push(if loaded.is_empty() {
            format!("track {} (empty)", track.name)
        } else {
            // A device with settings lists them after commas, so the devices are kept apart by semicolons then.
            let between = if loaded.iter().any(|device| device.contains(':')) { "; " } else { ", " };
            format!("track {} ({})", track.name, loaded.join(between))
        });
    }
}

/// The `ableton` Connector (ADR 0077): one Lookup that reads what Live can load, and one Outward Act that prepares a
/// set. Live is on this machine, so the Lookup asks nothing; the Outward Act asks Once, with the plan shown.
pub struct AbletonConnector {
    live: Arc<AbletonLive>,
    /// One set is prepared at a time, so the tracks of two plans do not mix.
    preparing: tokio::sync::Mutex<()>,
}

/// What `ableton_library` says while Live does not answer: with no library to read, the model plans with devices that
/// come with every edition of Live, and `ableton_prepare` leaves out and reports any it could not load.
const NOT_ANSWERING: &str = "Live does not answer, so its library could not be read. ableton_prepare starts Live, and leaves out and reports any device its library does not hold. Until then, these are devices that come with Live.\n\nInstruments: Drift, Operator, Simpler, Sampler, Wavetable, Analog, Electric, Tension, Collision\n\nDrum kits, each the instrument of a drum track: Drum Rack\n\nAudio effects: Reverb, Delay, Echo, Compressor, Glue Compressor, Saturator, EQ Eight, EQ Three, Auto Filter, Chorus-Ensemble, Phaser-Flanger, Grain Delay, Redux, Erosion, Utility";

/// Ends what `ableton_library` returns: a small model tends to write its plan in the reply and ask whether to go on,
/// while the Approval of `ableton_prepare` is where the user says yes.
const NEXT_STEP: &str = "\n\nNext step: when the user asked you to set up or prepare a set, call ableton_prepare now, with your plan as its arguments. Do not write the plan in your reply and do not ask whether to go ahead: the user sees the plan in the Approval of that call, can change it there, and says yes or no there. When the user asked for ideas instead, such as which instrument or effect to use, answer with a few options from the lists above and say why each fits; call ableton_prepare once they want a plan.";

impl AbletonConnector {
    pub fn new(live: Arc<AbletonLive>) -> Self {
        Self { live, preparing: tokio::sync::Mutex::new(()) }
    }

    async fn read_library(&self) -> Result<String, ConnectorError> {
        let Some(answering) = self.live.answers().await else {
            return Ok(format!("{NOT_ANSWERING}\n\n{DESIGN_BRIEF}") + NEXT_STEP);
        };
        if answering.script_outdated {
            return Err(failed(SCRIPT_OUTDATED));
        }
        let library = self.live.library().await.map_err(|why| {
            failed(match why {
                LinkError::NotAnswering => "Live stopped answering while its library was read.",
                LinkError::Failed => "Live could not list its library.",
            })
        })?;
        let kits: Vec<&str> = library.drums.iter().map(|kit| kit_name(kit)).collect();
        Ok(format!(
            "Live {} answers.\nThe open set: {} BPM, {} tracks ({}).\n\nInstruments: {}\n\nDrum kits, each the instrument of a drum track: {}\n\nAudio effects: {}\n\n{}",
            answering.live,
            tempo_text(library.tempo),
            library.tracks.len(),
            library.tracks.join(", "),
            library.instruments.join(", "),
            kits.join(", "),
            library.effects.join(", "),
            DESIGN_BRIEF,
        ) + NEXT_STEP)
    }

    /// Waits for a Live that answers with the Remote Script of this build, starting Live first when none answers.
    /// True when it had to be started.
    async fn running(&self) -> Result<bool, ConnectorError> {
        let mut answering = self.live.answers().await;
        let started = answering.is_none();
        if started {
            self.live.start().map_err(|_| {
                failed("Live is not running, and its program was not found on this machine. Ask the user to start Live.")
            })?;
            let deadline = Instant::now() + self.live.start_wait;
            while answering.is_none() && Instant::now() < deadline {
                tokio::time::sleep(Duration::from_secs(2).min(self.live.start_wait)).await;
                answering = self.live.answers().await;
            }
        }
        match answering {
            Some(answering) if answering.script_outdated => Err(failed(SCRIPT_OUTDATED)),
            Some(_) => Ok(started),
            None => Err(failed(
                "Live was started but does not answer. Nothing was changed. Either Live is still starting or updating itself, or PersonalAssistant is not chosen as a Control Surface in Live's settings.",
            )),
        }
    }

    async fn prepare(&self, arguments: &str) -> Result<String, ConnectorError> {
        let plan = plan(arguments)?;
        let _one_at_a_time = self.preparing.lock().await;
        let started = self.running().await?;
        let mut report = Report::default();
        let library =
            self.live.library().await.map_err(|why| report.stopped(why, "Its library could not be read"))?;
        if let Some(tempo) = plan.tempo {
            self.live
                .request(&json!({"cmd": "set_tempo", "bpm": tempo}), COMMAND_WAIT)
                .await
                .map_err(|why| report.stopped(why, "The tempo may or may not be set"))?;
            report.done.push(format!("tempo {} BPM", tempo_text(tempo)));
        }
        for track in &plan.tracks {
            // A device the library does not hold is not asked for; Live gets the others, in the order of the plan.
            let mut sent = Vec::new();
            let mut devices = Vec::new();
            let planned = std::iter::once((&track.instrument, library.instrument(&track.instrument.name)))
                .chain(track.effects.iter().map(|effect| (effect, library.effect(&effect.name))));
            for (device, path) in planned {
                let Some(path) = path else {
                    report.left_out.push(format!("{} on {}", device.name, track.name));
                    continue;
                };
                let mut load = json!({"path": path});
                if !device.settings.is_empty() {
                    let pairs: Vec<[&str; 2]> =
                        device.settings.iter().map(|s| [s.parameter.as_str(), s.value.as_str()]).collect();
                    load["settings"] = json!(pairs);
                }
                sent.push(device);
                devices.push(load);
            }
            let add = json!({"cmd": "add_track", "name": track.name, "devices": devices});
            let reply = self.live.request(&add, TRACK_WAIT).await.map_err(|why| {
                report.stopped(why, &format!("The track {} may or may not be in the set", track.name))
            })?;
            report.track(track, &sent, &reply);
        }
        Ok(format!(
            "{} Added to the open set: {}.{}",
            if started { "Live was started." } else { "Live was running." },
            report.done.join("; "),
            report.shortfalls()
        ))
    }
}

/// The tools of the Connector. Their limits are the ones the plan is checked against.
fn tools() -> Vec<ConnectorTool> {
    let (min_tempo, max_tempo) = (tempo_text(MIN_TEMPO), tempo_text(MAX_TEMPO));
    let device = |what: &str| {
        json!({
            "type": "object",
            "properties": {
                "name": {"type": "string", "description": format!("{what}, by the name ableton_library listed")},
                "settings": {
                    "type": "object",
                    "additionalProperties": {"type": "string"},
                    "description": format!("At most {MAX_SETTINGS} parameters of the device as Live shows them, each with its value and unit, such as {{\"Attack\": \"5 ms\", \"Release\": \"1.2 s\", \"Dry/Wet\": \"25 %\"}}"),
                },
            },
            "required": ["name"],
        })
    };
    let schema = json!({
        "type": "object",
        "properties": {
            "tempo": {
                "type": "number",
                "description": format!("Beats a minute, {min_tempo} to {max_tempo}. Leave it out to keep the tempo of the set."),
            },
            "tracks": {
                "type": "array",
                "description": format!("1 to {MAX_TRACKS} tracks, in order"),
                "items": {
                    "type": "object",
                    "properties": {
                        "name": {"type": "string", "description": "The name of the track, such as Drums or Bass"},
                        "instrument": device("An instrument or a drum kit"),
                        "effects": {
                            "type": "array",
                            "items": device("An audio effect"),
                            "description": format!("At most {MAX_EFFECTS} audio effects after the instrument, in order"),
                        },
                    },
                    "required": ["name", "instrument"],
                },
            },
        },
        "required": ["tracks"],
    });
    vec![
        ConnectorTool {
            name: "library".into(),
            description: "Call this first, every time the user asks to set up, prepare or get Ableton Live ready for making music, and every time they ask which instruments, drum kits or effects to use or want to brainstorm a set. It needs no permission: call it instead of offering to. It reads what the Live on this machine can load: its instruments, drum kits and audio effects, the tempo and the tracks of the set that is open, and how to design a set from them. You do not know what this Live holds until this tool answered in this turn, so never name devices from memory and never say you checked without this call. It asks the user nothing. While Live is not running it returns devices that come with Live. After it answers, call ableton_prepare in the same turn.".into(),
            parameters_schema: r#"{"type":"object","properties":{}}"#.into(),
            kind: ToolKind::Lookup,
            choices: Vec::new(),
            editable: false,
        },
        ConnectorTool {
            name: "prepare".into(),
            description: format!("Prepare a set in Ableton Live so the user can start making music. Call it with your plan instead of describing the plan in a reply and asking whether to go ahead: this call shows the user the exact plan in an Approval, and that Approval is how they say yes or no. Limits: it only adds to the set that is open in Live and removes nothing; it sets the tempo and adds at most {MAX_TRACKS} MIDI tracks, each with one instrument and at most {MAX_EFFECTS} audio effects, and sets the parameters you give each device; it writes no notes or clips and does not save the set. The user is asked to approve the exact plan before anything happens, and may change it in the Approval: when the result says so, the arguments of the call are what the user allowed, so describe those. It starts Live when Live is not running, which can take a minute. Design the plan yourself for what the user asked, with device names that ableton_library listed. Say that the set is prepared only when the result of this call says so."),
            parameters_schema: schema.to_string(),
            kind: ToolKind::OutwardAct,
            choices: vec![ApprovalChoice::Once],
            editable: true,
        },
    ]
}

#[async_trait]
impl Connector for AbletonConnector {
    fn name(&self) -> &str {
        "ableton"
    }

    fn enabled(&self) -> bool {
        self.live.on()
    }

    fn within_custody(&self) -> bool {
        true
    }

    fn tools(&self) -> Vec<ConnectorTool> {
        tools()
    }

    fn preview(&self, tool: &str, arguments: &str) -> Result<Option<String>, ConnectorError> {
        match tool {
            "prepare" => Ok(Some(plan(arguments)?.describe())),
            _ => Ok(None),
        }
    }

    /// The names the user can pick from when they change a plan in its Approval: Live's instruments, drum kits and
    /// audio effects, or empty lists while Live does not answer or runs an older Remote Script. The limits go with them, so the editor keeps to them.
    async fn editor(&self, tool: &str) -> Option<String> {
        if tool != "prepare" {
            return None;
        }
        let library = match self.live.answers().await {
            Some(answering) if !answering.script_outdated => self.live.library().await.ok(),
            _ => None,
        };
        let live = library.is_some();
        let library = library.unwrap_or_default();
        let kits: Vec<&str> = library.drums.iter().map(|kit| kit_name(kit)).collect();
        Some(
            json!({
                "kind": "ableton-set",
                "live": live,
                "instruments": library.instruments,
                "drums": kits,
                "effects": library.effects,
                "maxTracks": MAX_TRACKS,
                "maxEffects": MAX_EFFECTS,
                "maxNameChars": MAX_NAME_CHARS,
                "maxSettings": MAX_SETTINGS,
                "maxValueChars": MAX_VALUE_CHARS,
                "minTempo": MIN_TEMPO,
                "maxTempo": MAX_TEMPO,
            })
            .to_string(),
        )
    }

    async fn call(&self, tool: &str, arguments: &str) -> Result<String, ConnectorError> {
        match tool {
            "library" => self.read_library().await,
            "prepare" => self.prepare(arguments).await,
            _ => Err(failed("That is not a tool of this Connector")),
        }
    }
}
