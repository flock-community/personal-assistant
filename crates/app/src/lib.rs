//! The composition root: configuration, wiring of the ports to their adapters, and start-up.

pub mod config;

use std::path::Path;
use std::sync::Arc;

use anyhow::Context as _;
use pa_adapters::inbound::origin::TrustedOrigins;
use pa_adapters::inbound::{Inbound, ReplyStreamHub, http};
use pa_adapters::outbound::calendar::{HttpGet, IcsCalendar};
use pa_adapters::outbound::connector::{ConnectorProcess, GmailConnector};
use pa_adapters::outbound::model::{EstimatedTokenCounter, ModelServerGateway};
use pa_adapters::outbound::notebook::NotebookDirectory;
#[cfg(target_os = "macos")]
use pa_adapters::outbound::persistence::Keychain;
use pa_adapters::outbound::persistence::{KeyFile, SqliteStore};
use pa_adapters::outbound::transcription::WhisperServer;
use pa_application::port::inbound::{Consolidation, Notebook};
use pa_application::port::outbound::{
    Calendar, Connector, NoTranscriber, NotebookFolder, SystemClock, Transcriber,
};
use pa_application::service::{Ports, Services};
use topcoat::router::Router;

use config::{Config, Encryption, Environment};

pub struct App {
    pub router: Router,
    pub services: Arc<Services>,
}

/// Wires every port to its adapter and builds the router: the JSON API, the reply stream and the pages.
pub fn compose(config: &Config, environment: &dyn Environment) -> anyhow::Result<App> {
    let store = open_store(config, environment)
        .with_context(|| format!("opening the database at {}", config.database.path.display()))?;
    let model = ModelServerGateway::new(config.model_server(environment)?, Arc::new(store.clone()))?;
    let streams = Arc::new(ReplyStreamHub::default());
    let settings = config.settings()?;
    let calendar: Arc<dyn Calendar> = Arc::new(IcsCalendar::new(
        &config.calendar.ics_url,
        settings.place.zone,
        Arc::new(
            HttpGet::new(&config.calendar.ics_url, Arc::new(store.clone())).map_err(anyhow::Error::msg)?,
        ),
    )?);
    let transcriber: Arc<dyn Transcriber> = match config.transcription.base_url.trim() {
        "" => Arc::new(NoTranscriber),
        url => Arc::new(
            WhisperServer::new(url, &config.transcription.language, Arc::new(store.clone()))
                .map_err(anyhow::Error::msg)?,
        ),
    };
    let mut connectors: Vec<Arc<dyn Connector>> = Vec::new();
    if let Some(variables) = config.gmail_environment(environment)? {
        let command = config.connectors.gmail.program().canonicalize()?.to_string_lossy().to_string();
        let process = ConnectorProcess::new(vec![command], variables, std::time::Duration::from_secs(30));
        connectors.push(Arc::new(GmailConnector::new(process)));
    }
    let notebook: Option<Arc<dyn NotebookFolder>> = config.notebook_folder(environment).map(|path| {
        let dir = NotebookDirectory::new(path);
        if let Err(e) = dir.prepare() {
            tracing::warn!(error = %e, "could not prepare Notebook folder; will be created on first write");
        }
        Arc::new(dir) as Arc<dyn NotebookFolder>
    });
    let ports = Ports {
        sessions: Arc::new(store.clone()),
        session_states: Arc::new(store.clone()),
        facts: Arc::new(store.clone()),
        threads: Arc::new(store.clone()),
        relations: Arc::new(store.clone()),
        summaries: Arc::new(store.clone()),
        transactions: Arc::new(store.clone()),
        approvals: Arc::new(store.clone()),
        disclosures: Arc::new(store.clone()),
        blocked: Arc::new(store.clone()),
        pages: Arc::new(store),
        model: Arc::new(model),
        streams: streams.clone(),
        clock: Arc::new(SystemClock),
        calendar,
        transcriber,
        connectors,
        notebook,
    };
    let services = Arc::new(Services::new(ports, settings, Arc::new(EstimatedTokenCounter))?);
    let trusted = TrustedOrigins::new(&config.server.trusted_origins)?;
    let builder = trusted.guard(Router::builder()).app_context(Inbound::over(&services, streams));
    let router = pa_web::pages(http::routes(builder)).build();
    Ok(App { router, services })
}

/// Development data is plain; the user's own database is encrypted with a key kept apart from it (ADR 0030).
fn open_store(config: &Config, environment: &dyn Environment) -> anyhow::Result<SqliteStore> {
    let path = &config.database.path;
    Ok(match config.database.encryption {
        Encryption::Off => SqliteStore::open(path)?,
        Encryption::KeyFile => {
            SqliteStore::open_encrypted(path, &KeyFile::new(config.key_file(environment)?))?
        }
        Encryption::Keychain => open_with_keychain(path)?,
    })
}

#[cfg(target_os = "macos")]
fn open_with_keychain(path: &Path) -> anyhow::Result<SqliteStore> {
    Ok(SqliteStore::open_encrypted(path, &Keychain)?)
}

#[cfg(not(target_os = "macos"))]
fn open_with_keychain(_: &Path) -> anyhow::Result<SqliteStore> {
    anyhow::bail!("database.encryption = \"keychain\" needs macOS; use key-file with database.key_file")
}

/// ADR 0015, Restart: queues the Extraction of every reply that has none and the turns of the Approvals answered
/// before the stop (ADR 0020), before the server takes batches; then writes the pending Thread summaries, embeds the
/// Facts without an embedding and updates the Notebook in the background. While the model server refuses for memory,
/// that work is tried again every minute (ADR 0028).
pub fn start_background_work(services: &Arc<Services>) -> anyhow::Result<()> {
    let pending = services.replies.resume_pending_extractions()?;
    tracing::info!(pending, "queued pending extractions");
    let services_for_watch = services.clone();
    let services = services.clone();
    tokio::spawn(async move {
        services.consolidation.write_pending_summaries().await;
        let embedded = services.backfill.embed_missing().await;
        services.notebook.update().await;
        tracing::info!(embedded, "start-up work done");
    });
    watch_memory(services_for_watch);
    Ok(())
}

/// How often the work a refusal for memory left waiting is tried again while the refusal stands (ADR 0028). A model
/// server with no memory refuses at once, so a try is cheap.
const MEMORY_RETRY: std::time::Duration = std::time::Duration::from_secs(60);

fn watch_memory(services: Arc<Services>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(MEMORY_RETRY);
        tick.tick().await;
        loop {
            tick.tick().await;
            if services.memory.refused() {
                services.backlog.run_in_background();
            }
        }
    });
}
