//! Configuration: a TOML file, every field optional, with environment overrides for what differs per machine.

use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;

use anyhow::{Context as _, bail};
use pa_adapters::outbound::model::{Engine, ModelServer};
use pa_application::settings::{ContextParts, RecallSettings, Settings};
use pa_domain::context::{Budget, OnboardingLength, Place};
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub inference: InferenceConfig,
    pub place: PlaceConfig,
    pub onboarding: OnboardingConfig,
    pub context: ContextConfig,
}

/// The backend has no authentication, so it listens on loopback only by default. The phone reaches it through a
/// proxy on this machine (threat model: a network attacker).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    pub host: IpAddr,
    pub port: u16,
    /// The origins whose pages may post to the API and open the reply stream, besides the server's own: the dev
    /// server and `vite preview` of the React client, and the tailnet name a proxy fronts them with.
    pub trusted_origins: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct DatabaseConfig {
    pub path: PathBuf,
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

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct PlaceConfig {
    pub location: String,
    pub zone: String,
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
            port: 8080,
            trusted_origins: [5173, 4173]
                .iter()
                .flat_map(|port| [format!("http://localhost:{port}"), format!("http://127.0.0.1:{port}")])
                .collect(),
        }
    }
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self { path: PathBuf::from("personal-assistant.db") }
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
        if let Some(engine) = environment.var("PA_ENGINE") {
            self.inference.engine = engine;
        }
        if let Some(url) = environment.var("PA_MODEL_URL") {
            self.inference.base_url = url;
        }
        if let Some(url) = environment.var("PA_EMBEDDING_URL") {
            self.inference.embedding_base_url = url;
        }
        Ok(())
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
            },
            parts: ContextParts {
                backstory: c.parts.backstory,
                recalled: c.parts.recalled,
                session_state: c.parts.session_state,
                thread_summaries: c.parts.thread_summaries,
            },
            calendar_days: 7,
        })
    }
}
