//! The composition root: configuration, wiring of the ports to their adapters, and start-up.

pub mod config;
pub mod vault;

use std::sync::Arc;

use anyhow::Context as _;
use pa_adapters::inbound::origin::TrustedOrigins;
use pa_adapters::inbound::{Inbound, ReplyStreamHub, http};
use pa_adapters::outbound::calendar::{HttpGet, IcsCalendar};
use pa_adapters::outbound::connector::{ConnectorProcess, GmailConnector};
use pa_adapters::outbound::model::{EstimatedTokenCounter, ModelServerGateway};
use pa_adapters::outbound::notebook::NotebookDirectory;
use pa_adapters::outbound::persistence::SqliteStore;
use pa_application::port::inbound::{Consolidation, Notebook};
use pa_application::port::outbound::{Calendar, Connector, NotebookFolder, SystemClock};
use pa_application::service::{Ports, Services};
use tokio::sync::Notify;
use topcoat::router::Router;

use config::{Config, Environment};

pub struct App {
    pub router: Router,
    pub services: Arc<Services>,
    /// Notified to stop serving: the Lock button, the idle lock.
    pub shutdown: Arc<Notify>,
}

/// Wires every port to its adapter and builds the router: the JSON API, the reply stream and the pages.
pub fn compose(config: &Config, environment: &dyn Environment) -> anyhow::Result<App> {
    compose_with(config, environment, None)
}

/// [`compose`] with the passphrase of an encrypted database. `OpenError` is in the error chain when it did not open.
pub fn compose_with(
    config: &Config,
    environment: &dyn Environment,
    passphrase: Option<&str>,
) -> anyhow::Result<App> {
    let path = &config.database.path;
    let store = match (config.database.encrypted, passphrase) {
        (true, Some(passphrase)) => SqliteStore::open_encrypted(path, passphrase)?,
        (true, None) => anyhow::bail!("the database is encrypted: it needs its passphrase"),
        (false, _) => {
            SqliteStore::open(path).with_context(|| format!("opening the database at {}", path.display()))?
        }
    };
    let model = ModelServerGateway::new(config.model_server(environment)?)?;
    let streams = Arc::new(ReplyStreamHub::default());
    let settings = config.settings()?;
    let calendar: Arc<dyn Calendar> = Arc::new(IcsCalendar::new(
        &config.calendar.ics_url,
        settings.place.zone,
        Arc::new(HttpGet::new().map_err(anyhow::Error::msg)?),
    )?);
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
        summaries: Arc::new(store.clone()),
        transactions: Arc::new(store.clone()),
        approvals: Arc::new(store.clone()),
        disclosures: Arc::new(store.clone()),
        pages: Arc::new(store),
        model: Arc::new(model),
        streams: streams.clone(),
        clock: Arc::new(SystemClock),
        calendar,
        connectors,
        notebook,
    };
    let services = Arc::new(Services::new(ports, settings, Arc::new(EstimatedTokenCounter))?);
    let trusted = TrustedOrigins::new(&config.server.trusted_origins)?;
    let shutdown = Arc::new(Notify::new());
    let mut builder = trusted.guard(Router::builder()).app_context(Inbound::over(&services, streams));
    if config.database.encrypted {
        let activity = Arc::new(vault::Activity::new());
        builder = vault::locking(builder, activity.clone(), shutdown.clone());
        vault::stop_when_idle(activity, shutdown.clone(), config.database.idle_lock_minutes);
    }
    let router = pa_web::pages(http::routes(builder)).build();
    Ok(App { router, services, shutdown })
}

/// ADR 0015, Restart: queues the Extraction of every reply that has none and the turns of the Approvals answered
/// before the stop (ADR 0020), before the server takes batches; then writes the pending Thread summaries, embeds the
/// Facts without an embedding and updates the Notebook in the background.
pub fn start_background_work(services: &Arc<Services>) -> anyhow::Result<()> {
    let pending = services.replies.resume_pending_extractions()?;
    tracing::info!(pending, "queued pending extractions");
    let services = services.clone();
    tokio::spawn(async move {
        services.consolidation.write_pending_summaries().await;
        let embedded = services.backfill.embed_missing().await;
        services.notebook.update().await;
        tracing::info!(embedded, "start-up work done");
    });
    Ok(())
}
