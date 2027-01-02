//! Configuration: a TOML file, every field optional, with environment overrides for what differs per machine.

use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail};
use pa_adapters::outbound::ableton::{AbletonSetup, Places};
use pa_adapters::outbound::model::{Engine, ModelServer};
use pa_adapters::outbound::model_download::HubToken;
use pa_application::harness::{ConnectorSwitches, Harness};
use pa_application::port::inbound::SecretStatus;
use pa_application::port::outbound::CatalogModel;
use pa_application::settings::{
    ApprovalSettings, AttachmentSettings, CalendarWrites, ContextParts, MailAssistSettings,
    MailInboxRunSettings, RecallSettings, RoundSettings, Settings, check_hours,
};
use pa_application::transcription::TranscriptionSettings;
use pa_domain::context::{Budget, OnboardingLength, Place, assistant_name};
use pa_domain::vault::{DEFAULT_WRITABLE_FOLDER, VaultChoice};
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub server: ServerConfig,
    pub assistant: AssistantConfig,
    pub database: DatabaseConfig,
    pub inference: InferenceConfig,
    pub transcription: TranscriptionConfig,
    pub place: PlaceConfig,
    pub onboarding: OnboardingConfig,
    pub context: ContextConfig,
    pub notebook: NotebookConfig,
    pub calendar: CalendarConfig,
    pub mail_assist: MailAssistSettings,
    pub mail_inbox_run: MailInboxRunSettings,
    pub rounds: RoundSettings,
    pub connectors: ConnectorsConfig,
    pub vault: VaultConfig,
    pub attachments: AttachmentSettings,
    pub approvals: ApprovalSettings,
    pub demo: DemoConfig,
    pub ableton: AbletonConfig,
}

/// Demo mode (ADR 0073): real inference over fixture data. Gmail, the calendar and the Todoist Extension answer from the
/// files in `fixtures`; the database, the Notebook and a copy of the fixture Vault are kept in `folder`. Off by default.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct DemoConfig {
    pub enabled: bool,
    pub fixtures: PathBuf,
    pub folder: PathBuf,
}

impl Default for DemoConfig {
    fn default() -> Self {
        Self { enabled: false, fixtures: "demo".into(), folder: ".demo".into() }
    }
}

/// Ableton Live on this machine (ADR 0098). Both are trusted local configuration: the backend starts the program
/// `program` names and writes its Remote Script into `user_library`. Blank, each is the place Live's installer uses.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct AbletonConfig {
    pub program: String,
    pub user_library: String,
}

/// The user's Vault (ADR 0037): their own folder of notes, off while `path` is blank. A Vault the user saves in the
/// client takes the place of this one. `writable_folder` is the folder inside it the assistant writes in.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct VaultConfig {
    /// The switch of the Features page (ADR 0069): off, no Vault is in use and the chosen folder stays.
    pub enabled: bool,
    pub path: String,
    pub writable_folder: String,
}

impl Default for VaultConfig {
    fn default() -> Self {
        Self { enabled: true, path: String::new(), writable_folder: DEFAULT_WRITABLE_FOLDER.into() }
    }
}

/// The folder the model keeps the Notebook's pages in (ADR 0025). On macOS and Linux the default is
/// `~/vaults/assistant`; set `path = ""` or `NOTEBOOK_PATH=` empty to turn the Notebook off.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct NotebookConfig {
    pub path: String,
}

impl Default for NotebookConfig {
    fn default() -> Self {
        #[cfg(unix)]
        let path = "~/vaults/assistant".into();
        #[cfg(not(unix))]
        let path = String::new();
        Self { path }
    }
}

/// The user's Calendars (ADR 0077). `days` is how far ahead the calendar block reads. `ics_url` is the address from
/// `CALENDAR_ICS_URL`, which the ICS Extension adopts once; it is a credential, so it is never in a file or a log.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct CalendarConfig {
    /// The switch of the Features page (ADR 0069): off, nothing reads the calendar.
    pub enabled: bool,
    pub days: u32,
    /// What the assistant may do to the Events of the Local Calendars (ADR 0095).
    pub create_events: bool,
    pub change_events: bool,
    pub delete_events: bool,
    #[serde(skip)]
    pub ics_url: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ConnectorsConfig {
    pub gmail: GmailConfig,
    pub web_search: WebSearchConfig,
    /// The section of the Todoist Extension; another task Extension adds its own next to it.
    pub todoist: pa_extension_todoist::TodoistConfig,
    /// Read by an earlier version and ignored now (ADR 0093), so a file that still has it starts the backend.
    pub jira: toml::Table,
}

/// The web search Connector (ADR 0054), off by default: a SearXNG instance at `url`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct WebSearchConfig {
    pub enabled: bool,
    pub url: String,
}

impl Default for WebSearchConfig {
    fn default() -> Self {
        Self { enabled: false, url: "http://127.0.0.1:8888".into() }
    }
}

/// The Gmail Connector (ADR 0021, ADR 0022), off by default. `command` is trusted local configuration: the backend runs
/// the program it names, with the credentials in its environment. Unset, it is the `connector-gmail` the workspace
/// builds next to the backend's own binary. The credentials come from the environment only.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct GmailConfig {
    pub enabled: bool,
    pub command: Option<PathBuf>,
}

impl GmailConfig {
    pub fn program(&self) -> PathBuf {
        self.command.clone().unwrap_or_else(|| {
            let here = std::env::current_exe().ok();
            here.as_deref().and_then(Path::parent).unwrap_or(Path::new(".")).join("connector-gmail")
        })
    }
}

impl Default for CalendarConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            days: 7,
            create_events: true,
            change_events: true,
            delete_events: true,
            ics_url: String::new(),
        }
    }
}

/// The credentials of the Gmail Connector, passed to its process and nothing else.
pub const GMAIL_CREDENTIALS: [&str; 3] = ["GMAIL_CLIENT_ID", "GMAIL_CLIENT_SECRET", "GMAIL_REFRESH_TOKEN"];
/// The other way in (ADR 0089). They come from the storage of the Feature only, never from the environment.
pub const GMAIL_APP_PASSWORD: [&str; 2] = ["GMAIL_ADDRESS", "GMAIL_APP_PASSWORD"];
/// For tests and the demo: unset, the Connector talks to Google.
pub const GMAIL_URLS: [&str; 3] = ["GMAIL_API_BASE_URL", "GMAIL_OAUTH_BASE_URL", "GMAIL_IMAP_URL"];

/// The credentials Gmail lacks to run. None with an app password.
pub fn missing_gmail_credentials(environment: &dyn Environment) -> Vec<&'static str> {
    if GMAIL_APP_PASSWORD.iter().all(|name| environment.var(name).is_some()) {
        return Vec::new();
    }
    GMAIL_CREDENTIALS.into_iter().filter(|name| environment.var(name).is_none()).collect()
}

/// The backend has no authentication, so it listens on loopback only by default. The phone reaches it through a
/// proxy on this machine (threat model: a network attacker).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    pub host: IpAddr,
    pub port: u16,
    /// The origins whose pages may post to the API and open the reply stream, besides the server's own: the dev
    /// server and `vite preview` of the React client on any port, and the tailnet name a proxy fronts them with.
    /// Patterns as `pa_adapters::inbound::origin` reads them: `*` in the host, `[*]` or `[5173,4173]` as the port.
    pub trusted_origins: Vec<String>,
}

/// `encryption` is off for development data. The user's own assistant keeps its key in the Keychain on macOS and in
/// `key_file` elsewhere (ADR 0030).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct DatabaseConfig {
    pub path: PathBuf,
    pub encryption: Encryption,
    pub key_file: String,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Encryption {
    #[default]
    Off,
    Keychain,
    KeyFile,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct InferenceConfig {
    /// `llama-cpp` (ADR 0005) or `omlx`.
    pub engine: String,
    pub base_url: String,
    pub embedding_base_url: String,
    pub model: Option<String>,
    pub embedding_model: Option<String>,
    pub enable_thinking: bool,
}

/// Speech to text for voice notes and the composer's microphone (ADR 0056, ADR 0068, ADR 0061): a whisper.cpp
/// `whisper-server` on this machine, which the backend starts when there is speech to transcribe and stops when it was
/// idle for `idle_minutes`. While none can run, or with an empty `base_url`, the backend refuses a voice note so the
/// phone keeps it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct TranscriptionConfig {
    pub base_url: String,
    /// A Whisper language code such as `nl` or `en`, or `auto`.
    pub language: String,
    pub enabled: bool,
    /// One of `pa_application::transcription::SPEECH_MODELS`.
    pub model: String,
    pub idle_minutes: u32,
    /// Where the models are kept; `~` is the home folder. `make whisper` keeps them there too.
    pub models_dir: String,
    /// The `whisper-server` program. Empty: looked up on `PATH`, in the Homebrew folders and in the Linux build.
    pub program: String,
}

impl Default for TranscriptionConfig {
    fn default() -> Self {
        let settings = TranscriptionSettings::default();
        Self {
            base_url: "http://127.0.0.1:8002".into(),
            language: "auto".into(),
            enabled: settings.enabled,
            model: settings.model,
            idle_minutes: settings.idle_minutes,
            models_dir: "~/models/whisper".into(),
            program: String::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct PlaceConfig {
    pub location: String,
    pub zone: String,
}

/// The assistant's name until the user gives another in the client or a Session (ADR 0055).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct AssistantConfig {
    pub name: String,
}

impl Default for AssistantConfig {
    fn default() -> Self {
        Self { name: Settings::default().assistant_name }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct OnboardingConfig {
    pub user_messages: u32,
    pub minutes: u32,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ContextConfig {
    pub window: usize,
    pub reply: usize,
    pub framing: usize,
    pub preferences: usize,
    pub backstory: usize,
    pub thread: usize,
    pub recalled: usize,
    pub session_state: usize,
    pub min_turns: usize,
    pub drop_block: usize,
    pub part5_floor: usize,
    pub chunk: usize,
    /// The cap of the calendar block (ADR 0023); part 5 keeps it when no calendar is configured.
    pub calendar: usize,
    /// The cap of the block of recently changed notes (ADR 0037); part 5 keeps it while no Vault is in use.
    pub vault: usize,
    /// A Connector result stored with the Session is cut to this many tokens (ADR 0021).
    pub connector_result: usize,
    pub recall: RecallConfig,
    pub parts: PartsConfig,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct RecallConfig {
    pub limit: usize,
    pub min_score: f64,
    pub max_distance: f64,
    pub window_turns: usize,
    pub choose: bool,
    pub candidates: usize,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct PartsConfig {
    pub backstory: bool,
    pub recalled: bool,
    pub session_state: bool,
    pub thread_summaries: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 8090,
            trusted_origins: ["http://localhost:[*]", "http://127.0.0.1:[*]", "https://*.ts.net"]
                .map(String::from)
                .to_vec(),
        }
    }
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self { path: PathBuf::from("dev.db"), encryption: Encryption::Off, key_file: String::new() }
    }
}

impl Default for InferenceConfig {
    fn default() -> Self {
        Self {
            engine: "llama-cpp".into(),
            base_url: "http://127.0.0.1:8000".into(),
            embedding_base_url: "http://127.0.0.1:8001".into(),
            model: None,
            embedding_model: None,
            enable_thinking: false,
        }
    }
}

impl Default for PlaceConfig {
    fn default() -> Self {
        let place = Settings::default().place;
        Self { location: place.location, zone: place.zone.name().into() }
    }
}

impl Default for OnboardingConfig {
    fn default() -> Self {
        let length = Settings::default().onboarding;
        Self { user_messages: length.user_messages, minutes: length.minutes }
    }
}

impl Default for ContextConfig {
    fn default() -> Self {
        let Settings { budget: b, .. } = Settings::default();
        Self {
            window: b.window,
            reply: b.reply,
            framing: b.framing,
            preferences: b.preferences,
            backstory: b.backstory,
            thread: b.thread,
            recalled: b.recalled,
            session_state: b.session_state,
            min_turns: b.min_turns,
            drop_block: b.drop_block,
            part5_floor: b.part5_floor,
            chunk: b.chunk,
            calendar: b.calendar,
            vault: b.vault,
            connector_result: b.connector_result,
            recall: RecallConfig::default(),
            parts: PartsConfig::default(),
        }
    }
}

impl Default for RecallConfig {
    fn default() -> Self {
        let r = Settings::default().recall;
        Self {
            limit: r.limit,
            min_score: r.min_score,
            max_distance: r.max_distance,
            window_turns: r.window_turns,
            choose: r.choose,
            candidates: r.candidates,
        }
    }
}

impl Default for PartsConfig {
    fn default() -> Self {
        Self { backstory: true, recalled: true, session_state: true, thread_summaries: true }
    }
}

/// Where the overrides come from: the process environment in use, a map in tests.
pub trait Environment {
    fn var(&self, name: &str) -> Option<String>;
}

/// `environment`, with the Gmail credentials Gmail runs with in the place of its own: the user can store them on the
/// Features page (ADR 0088).
pub struct WithGmail<'a> {
    pub environment: &'a dyn Environment,
    pub credentials: std::collections::HashMap<String, String>,
}

impl Environment for WithGmail<'_> {
    fn var(&self, name: &str) -> Option<String> {
        if GMAIL_CREDENTIALS.contains(&name) || GMAIL_APP_PASSWORD.contains(&name) {
            return self.credentials.get(name).cloned();
        }
        self.environment.var(name)
    }
}

pub struct ProcessEnvironment;

impl Environment for ProcessEnvironment {
    fn var(&self, name: &str) -> Option<String> {
        std::env::var(name).ok().filter(|value| !value.is_empty())
    }
}

impl Config {
    /// The file at `PA_CONFIG`, or `config.toml` when it exists, or the defaults; then the environment overrides.
    pub fn load(environment: &dyn Environment) -> anyhow::Result<Self> {
        let path = environment.var("PA_CONFIG").map(PathBuf::from);
        let file = match &path {
            Some(path) => {
                Some(std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?)
            }
            None => std::fs::read_to_string("config.toml").ok(),
        };
        let mut config = match file {
            Some(text) => Config::parse(&text)?,
            None => Config::default(),
        };
        if !config.connectors.jira.is_empty()
            || ["PA_JIRA_URL", "PA_JIRA_EMAIL"].iter().any(|name| environment.var(name).is_some())
        {
            tracing::warn!(
                "[connectors.jira], PA_JIRA_URL and PA_JIRA_EMAIL are no longer read. Set up Jira on the Features page."
            );
        }
        config.apply(environment)?;
        Ok(config)
    }

    pub fn parse(text: &str) -> anyhow::Result<Self> {
        toml::from_str(text).context("parsing the configuration")
    }

    fn apply(&mut self, environment: &dyn Environment) -> anyhow::Result<()> {
        if let Some(host) = environment.var("PA_HOST") {
            self.server.host = host.parse().context("PA_HOST is not an IP address")?;
        }
        if let Some(port) = environment.var("PA_PORT") {
            self.server.port = port.parse().context("PA_PORT is not a port")?;
        }
        if let Some(path) = environment.var("PA_DB_PATH") {
            self.database.path = PathBuf::from(path);
        }
        if let Some(encryption) = environment.var("PA_DB_ENCRYPTION") {
            self.database.encryption = match encryption.as_str() {
                "off" => Encryption::Off,
                "keychain" => Encryption::Keychain,
                "key-file" => Encryption::KeyFile,
                other => bail!("PA_DB_ENCRYPTION is {other}; use off, keychain or key-file"),
            };
        }
        if let Some(path) = environment.var("PA_DB_KEY_FILE") {
            self.database.key_file = path;
        }
        if let Some(engine) = environment.var("PA_ENGINE") {
            self.inference.engine = engine;
        }
        if let Some(url) = environment.var("PA_MODEL_URL") {
            self.inference.base_url = url;
        }
        if let Some(url) = environment.var("PA_EMBEDDING_URL") {
            self.inference.embedding_base_url = url;
        }
        if let Some(model) = environment.var("PA_MODEL") {
            self.inference.model = Some(model);
        }
        if let Some(model) = environment.var("PA_EMBEDDING_MODEL") {
            self.inference.embedding_model = Some(model);
        }
        if let Some(url) = environment.var("PA_TRANSCRIPTION_URL") {
            self.transcription.base_url = url;
        }
        if let Some(path) = environment.var("NOTEBOOK_PATH") {
            self.notebook.path = path;
        }
        if let Some(enabled) = environment.var("PA_GMAIL_ENABLED") {
            self.connectors.gmail.enabled = enabled == "true";
        }
        if let Some(enabled) = environment.var("PA_WEB_SEARCH_ENABLED") {
            self.connectors.web_search.enabled = enabled == "true";
        }
        if let Some(url) = environment.var("PA_SEARXNG_URL") {
            self.connectors.web_search.url = url;
        }
        if let Some(path) = environment.var("PA_VAULT_PATH") {
            self.vault.path = path;
        }
        if let Some(enabled) = environment.var("PA_DEMO") {
            self.demo.enabled = enabled == "true";
        }
        self.calendar.ics_url = environment.var("CALENDAR_ICS_URL").unwrap_or_default();
        *self = self.with_demo();
        Ok(())
    }

    /// In demo mode (ADR 0073), this configuration with every place that can hold the user's data moved into the demo
    /// folder: the database (plain), the Notebook and the Vault. The calendar address and speech to text are
    /// switched off. Set after the environment overrides, so no `PA_DB_PATH`, `NOTEBOOK_PATH` or `PA_VAULT_PATH` reaches past
    /// it. Out of demo mode, the configuration as it is.
    pub fn with_demo(&self) -> Config {
        let mut config = self.clone();
        if !config.demo.enabled {
            return config;
        }
        // The Vault takes an absolute path only; the folder is relative to the directory the backend runs in.
        let folder = std::path::absolute(&config.demo.folder).unwrap_or_else(|_| config.demo.folder.clone());
        config.database.path = folder.join("demo.db");
        config.database.encryption = Encryption::Off;
        config.database.key_file = String::new();
        config.notebook.path = folder.join("notebook").display().to_string();
        config.vault.path = folder.join("vault").display().to_string();
        config.calendar.ics_url = String::new();
        config.transcription.base_url = String::new();
        config
    }

    /// The model server, with its API key from the environment so the key never lands in a file.
    pub fn model_server(&self, environment: &dyn Environment) -> anyhow::Result<ModelServer> {
        let engine = match self.inference.engine.as_str() {
            "llama-cpp" => Engine::LlamaCpp,
            "omlx" => Engine::Omlx,
            other => bail!("unknown inference engine {other}; use llama-cpp or omlx"),
        };
        let key_variable = if engine == Engine::Omlx { "OMLX_API_KEY" } else { "LLAMA_API_KEY" };
        Ok(ModelServer {
            engine,
            base_url: self.inference.base_url.clone(),
            embedding_base_url: self.inference.embedding_base_url.clone(),
            model: self.inference.model.clone(),
            embedding_model: self.inference.embedding_model.clone(),
            api_key: environment.var(key_variable),
            enable_thinking: self.inference.enable_thinking,
        })
    }

    /// The Notebook folder, with `~` expanded, or None when the Notebook is off.
    pub fn notebook_folder(&self, environment: &dyn Environment) -> Option<PathBuf> {
        expand_home(&self.notebook.path, environment)
    }

    /// The file that holds the database key under `key-file`, with `~` expanded.
    pub fn key_file(&self, environment: &dyn Environment) -> anyhow::Result<PathBuf> {
        expand_home(&self.database.key_file, environment)
            .context("database.encryption is key-file, but database.key_file (PA_DB_KEY_FILE) is not set")
    }

    /// The environment of the Gmail Connector process when it is enabled: the credentials, the optional base URLs and a
    /// minimal PATH. Nothing else of this process's environment goes along. Fails when a credential is blank or the
    /// Connector program is not there.
    pub fn gmail_environment(
        &self,
        environment: &dyn Environment,
    ) -> anyhow::Result<Option<std::collections::HashMap<String, String>>> {
        let gmail = &self.connectors.gmail;
        // In demo mode the demo mailbox takes its place: no process, no credentials (ADR 0073).
        if !gmail.enabled || self.demo.enabled {
            return Ok(None);
        }
        let program = gmail.program();
        if !program.is_file() {
            bail!(
                "connectors.gmail.enabled is true, but the Connector is not installed at {}; build it with cargo build --bin connector-gmail",
                program.display()
            );
        }
        let blank = missing_gmail_credentials(environment);
        if !blank.is_empty() {
            bail!("connectors.gmail.enabled is true, but {} is not set", blank.join(", "));
        }
        Ok(Some(self.gmail_sign_in_environment(environment)))
    }

    /// What the sign-in to Gmail runs with (ADR 0088): the credentials and base URLs of the environment, and a minimal
    /// PATH.
    pub fn gmail_sign_in_environment(
        &self,
        environment: &dyn Environment,
    ) -> std::collections::HashMap<String, String> {
        let mut variables: std::collections::HashMap<String, String> = GMAIL_CREDENTIALS
            .into_iter()
            .chain(GMAIL_APP_PASSWORD)
            .chain(GMAIL_URLS)
            .filter_map(|name| environment.var(name).map(|value| (name.to_string(), value)))
            .collect();
        variables.insert("PATH".into(), "/usr/bin:/bin".into());
        variables
    }

    /// The SearXNG address of the web search Connector when it is enabled.
    pub fn web_search_url(&self) -> Option<&str> {
        let search = &self.connectors.web_search;
        search.enabled.then_some(search.url.as_str())
    }

    /// The application settings; fails on a budget without room for the current Message or an unknown time zone.
    pub fn settings(&self) -> anyhow::Result<Settings> {
        let c = &self.context;
        let budget = Budget {
            window: c.window,
            reply: c.reply,
            framing: c.framing,
            preferences: c.preferences,
            backstory: c.backstory,
            thread: c.thread,
            recalled: c.recalled,
            session_state: c.session_state,
            min_turns: c.min_turns,
            drop_block: c.drop_block,
            part5_floor: c.part5_floor,
            chunk: c.chunk,
            connector_result: c.connector_result,
            calendar: c.calendar,
            vault: c.vault,
        }
        .checked()?;
        Ok(Settings {
            budget,
            onboarding: OnboardingLength {
                user_messages: self.onboarding.user_messages,
                minutes: self.onboarding.minutes,
            },
            place: Place::new(self.place.location.clone(), &self.place.zone).map_err(anyhow::Error::msg)?,
            recall: RecallSettings {
                limit: c.recall.limit,
                min_score: c.recall.min_score,
                max_distance: c.recall.max_distance,
                window_turns: c.recall.window_turns,
                choose: c.recall.choose,
                candidates: c.recall.candidates,
            },
            parts: ContextParts {
                backstory: c.parts.backstory,
                recalled: c.parts.recalled,
                session_state: c.parts.session_state,
                thread_summaries: c.parts.thread_summaries,
            },
            calendar_enabled: self.calendar.enabled,
            calendar_days: self.calendar.days,
            calendar_writes: CalendarWrites {
                create: self.calendar.create_events,
                change: self.calendar.change_events,
                delete: self.calendar.delete_events,
            },
            mail_assist: self.mail_assist,
            mail_inbox_run: {
                if let Err(reason) = check_hours(&self.mail_inbox_run.hours) {
                    anyhow::bail!("mail_inbox_run.hours {reason}");
                }
                self.mail_inbox_run.clone()
            },
            rounds: self.rounds,
            assistant_name: assistant_name(&self.assistant.name)
                .context("assistant.name must be 1 to 40 characters on one line")?,
            vault: self.vault_choice(),
            vault_enabled: self.vault.enabled,
            attachments: self.attachments,
            transcription: {
                let t = &self.transcription;
                if pa_application::transcription::speech_model(&t.model).is_none() {
                    bail!("transcription.model {} is not a Whisper model the backend knows", t.model);
                }
                if t.idle_minutes > 1440 {
                    bail!("transcription.idle_minutes must be from 0 to 1440");
                }
                TranscriptionSettings {
                    enabled: t.enabled,
                    model: t.model.clone(),
                    idle_minutes: t.idle_minutes,
                }
            },
            approvals: self.approvals,
        })
    }

    /// The folder the Whisper models are kept in, or None when `transcription.models_dir` is blank or names `~`
    /// without a home folder.
    pub fn speech_models_dir(&self, environment: &dyn Environment) -> Option<PathBuf> {
        expand_home(&self.transcription.models_dir, environment)
    }

    /// Where Live is on this machine: the configured paths, or the ones Live's installer uses, when they exist.
    pub fn ableton_setup(&self, environment: &dyn Environment) -> AbletonSetup {
        let folder = |name: &str| environment.var(name).map(PathBuf::from);
        let places = Places {
            home: folder("USERPROFILE").or_else(|| folder("HOME")),
            program_data: folder("ProgramData"),
            applications: cfg!(target_os = "macos").then(|| PathBuf::from("/Applications")),
        };
        AbletonSetup::find(&self.ableton.program, &self.ableton.user_library, &places)
    }

    /// The folder of the chat models and the ones the user can download into it (ADR 0092), as the Makefile hands them
    /// over in `PA_MODEL_DIR` and `PA_MODEL_CATALOG`. None when the backend was not started by it.
    pub fn model_catalog(
        environment: &dyn Environment,
    ) -> anyhow::Result<Option<(PathBuf, Vec<CatalogModel>)>> {
        let (Some(dir), Some(catalog)) =
            (environment.var("PA_MODEL_DIR"), environment.var("PA_MODEL_CATALOG"))
        else {
            return Ok(None);
        };
        let models = catalog
            .split(';')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(|entry| match entry.split('|').map(str::trim).collect::<Vec<_>>()[..] {
                [name, repo, size, files, note, fits] if !name.is_empty() && !repo.is_empty() => {
                    Ok(CatalogModel {
                        name: name.into(),
                        repo: repo.into(),
                        size: size.into(),
                        files: files.split_whitespace().map(Into::into).collect(),
                        note: note.into(),
                        fits: fits.into(),
                    })
                }
                _ => bail!(
                    "PA_MODEL_CATALOG has an entry that is not name|repository|size|files|note|fits: {entry}"
                ),
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(expand_home(&dir, environment).map(|dir| (dir, models)))
    }

    /// The configured Vault, or None when `vault.path` is blank.
    pub fn vault_choice(&self) -> Option<VaultChoice> {
        let choice = VaultChoice::new(&self.vault.path, Some(&self.vault.writable_folder));
        (!choice.is_off()).then_some(choice)
    }
}

impl Config {
    /// The Harness Settings of this configuration: the defaults the user's saved values lie over (ADR 0036).
    pub fn harness(&self) -> anyhow::Result<Harness> {
        Ok(Harness {
            settings: self.settings()?,
            enable_thinking: self.inference.enable_thinking,
            connectors: ConnectorSwitches {
                gmail: self.connectors.gmail.enabled,
                web_search: self.connectors.web_search.enabled,
            },
        })
    }

    /// This configuration with the values of `harness` in place of its own.
    pub fn with_harness(&self, harness: &Harness) -> Config {
        let mut config = self.clone();
        let s = &harness.settings;
        let b = s.budget;
        let c = &mut config.context;
        (c.window, c.reply, c.framing, c.preferences, c.backstory, c.thread, c.recalled, c.session_state) =
            (b.window, b.reply, b.framing, b.preferences, b.backstory, b.thread, b.recalled, b.session_state);
        (c.min_turns, c.drop_block, c.part5_floor, c.chunk, c.calendar, c.vault, c.connector_result) =
            (b.min_turns, b.drop_block, b.part5_floor, b.chunk, b.calendar, b.vault, b.connector_result);
        c.recall = RecallConfig {
            limit: s.recall.limit,
            min_score: s.recall.min_score,
            max_distance: s.recall.max_distance,
            window_turns: s.recall.window_turns,
            choose: s.recall.choose,
            candidates: s.recall.candidates,
        };
        c.parts = PartsConfig {
            backstory: s.parts.backstory,
            recalled: s.parts.recalled,
            session_state: s.parts.session_state,
            thread_summaries: s.parts.thread_summaries,
        };
        config.onboarding =
            OnboardingConfig { user_messages: s.onboarding.user_messages, minutes: s.onboarding.minutes };
        config.place = PlaceConfig { location: s.place.location.clone(), zone: s.place.zone.name().into() };
        config.calendar.enabled = s.calendar_enabled;
        config.calendar.days = s.calendar_days;
        config.calendar.create_events = s.calendar_writes.create;
        config.calendar.change_events = s.calendar_writes.change;
        config.calendar.delete_events = s.calendar_writes.delete;
        config.vault.enabled = s.vault_enabled;
        config.mail_assist = s.mail_assist;
        config.mail_inbox_run = s.mail_inbox_run.clone();
        config.rounds = s.rounds;
        config.attachments = s.attachments;
        config.transcription.enabled = s.transcription.enabled;
        config.transcription.model = s.transcription.model.clone();
        config.transcription.idle_minutes = s.transcription.idle_minutes;
        config.approvals = s.approvals;
        config.inference.enable_thinking = harness.enable_thinking;
        config.connectors.gmail.enabled = harness.connectors.gmail;
        config.connectors.web_search.enabled = harness.connectors.web_search;
        config
    }

    /// The configuration the client shows and never changes (ADR 0036). The server and database sections are left
    /// out, and so is every secret.
    pub fn fixed(&self, environment: &dyn Environment) -> Vec<(&'static str, Option<String>)> {
        let mut fixed = vec![
            ("inference.engine", Some(self.inference.engine.clone())),
            ("inference.base_url", Some(self.inference.base_url.clone())),
            ("inference.embedding_base_url", Some(self.inference.embedding_base_url.clone())),
            ("inference.model", self.inference.model.clone()),
            ("inference.embedding_model", self.inference.embedding_model.clone()),
            ("notebook.path", self.notebook_folder(environment).map(|path| path.display().to_string())),
            ("connectors.web_search.url", Some(self.connectors.web_search.url.clone())),
            ("transcription.base_url", Some(self.transcription.base_url.clone())),
            ("transcription.language", Some(self.transcription.language.clone())),
            (
                "transcription.models_dir",
                self.speech_models_dir(environment).map(|path| path.display().to_string()),
            ),
        ];
        fixed.extend(
            crate::extensions::shipped(self)
                .into_iter()
                .flat_map(|e| e.settings)
                .map(|(key, value)| (key, Some(value))),
        );
        fixed
    }

    /// Whether each secret is set, and where it comes from. Only presence is read here: no value leaves this function,
    /// and the database key is never read for it.
    pub fn secrets(&self, environment: &dyn Environment) -> Vec<SecretStatus> {
        let demo = self.demo.enabled;
        let set = |name: &str| environment.var(name).is_some();
        let demo_source = |file: &str| format!("demo mode: {}", self.demo.fixtures.join(file).display());
        let model_key = if self.inference.engine == "omlx" { "OMLX_API_KEY" } else { "LLAMA_API_KEY" };
        let mut secrets = vec![SecretStatus {
            name: "Model server API key".into(),
            source: model_key.into(),
            set: set(model_key),
        }];
        secrets.extend(GMAIL_CREDENTIALS.map(|name| {
            SecretStatus {
                name: match name {
                    "GMAIL_CLIENT_ID" => "Gmail client id",
                    "GMAIL_CLIENT_SECRET" => "Gmail client secret",
                    _ => "Gmail refresh token",
                }
                .into(),
                source: if demo { demo_source("mail.json") } else { name.into() },
                set: demo || set(name),
            }
        }));
        secrets.push(SecretStatus {
            name: "Gmail app password".into(),
            source: if demo { demo_source("mail.json") } else { "the Features page".into() },
            set: demo || set(GMAIL_APP_PASSWORD[1]),
        });
        let (source, encrypted) = match self.database.encryption {
            Encryption::Off => ("none: database.encryption is off", false),
            Encryption::KeyFile => ("the file PA_DB_KEY_FILE (database.key_file) names", true),
            Encryption::Keychain => ("the macOS login Keychain", true),
        };
        secrets.push(SecretStatus { name: "Database key".into(), source: source.into(), set: encrypted });
        secrets
    }
}

/// The user's login at Hugging Face (ADR 0092), from the places its `hf` program uses.
pub fn hub_token(environment: &dyn Environment) -> HubToken {
    let path = |name: &str| environment.var(name).and_then(|path| expand_home(&path, environment));
    let file = path("HF_TOKEN_PATH")
        .or_else(|| path("HF_HOME").map(|home| home.join("token")))
        .or_else(|| path("XDG_CACHE_HOME").map(|cache| cache.join("huggingface/token")))
        .or_else(|| expand_home("~/.cache/huggingface/token", environment));
    HubToken { value: environment.var("HF_TOKEN"), file }
}

fn expand_home(path: &str, environment: &dyn Environment) -> Option<PathBuf> {
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    match (path.strip_prefix('~'), environment.var("HOME")) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
            Some(PathBuf::from(home).join(rest.trim_start_matches('/')))
        }
        (Some(_), None) => None,
        _ => Some(PathBuf::from(path)),
    }
}
