//! The composition root: configuration, wiring of the ports to their adapters, and start-up.

mod calendars;
pub mod config;
mod extensions;
mod features;

use std::path::Path;
use std::sync::Arc;

use anyhow::Context as _;
use pa_adapters::inbound::origin::TrustedOrigins;
use pa_adapters::inbound::{Inbound, ReplyStreamHub, http};
use pa_adapters::outbound::calendar::{self as ics, GuardedGet, IcsExtension};
use pa_adapters::outbound::connector::{
    ConnectorProcess, GmailConnector, GmailCredentials, GmailSignIn, MAIL_ACCOUNTS, MailAccounts,
    WebSearchConnector,
};
use pa_adapters::outbound::demo::{self, Demo};
use pa_adapters::outbound::documents::DocumentText;
use pa_adapters::outbound::model::{EstimatedTokenCounter, ModelServerGateway};
use pa_adapters::outbound::model_download::HubDownloads;
use pa_adapters::outbound::notebook::NotebookDirectory;
#[cfg(target_os = "macos")]
use pa_adapters::outbound::persistence::Keychain;
use pa_adapters::outbound::persistence::{KeyFile, SqliteStore};
use pa_adapters::outbound::transcription::{WhisperProcess, WhisperProcessConfig, WhisperServer};
use pa_adapters::outbound::vault::VaultDirectory;
use pa_application::harness::Harness;
use pa_application::port::inbound::HarnessSettings;
use pa_application::port::inbound::{Consolidation, Notebook};
use pa_application::port::outbound::{
    BlockedCallLog, CalendarExtension, Connector, ConnectorSignIn, ExtensionStorage, MailAccountSetup,
    ModelDownloads, NoModelDownloads, NoSpeechServer, NoTranscriber, NotebookFolder,
    RegisteredCalendarExtension, SpeechServer, SystemClock, Transcriber,
};
use pa_application::port::outbound::{ExtensionStore, HarnessStore};
use pa_application::service::{CalendarSync, HarnessStart, Ports, Services, StoredCalendars};
use pa_feature_agents::AgentsFeature;
use pa_feature_mcp::McpServers;
use topcoat::router::Router;

use config::{Config, Encryption, Environment, WithGmail, missing_gmail_credentials};

pub struct App {
    pub router: Router,
    pub services: Arc<Services>,
    /// The Sync of the calendar Extensions (ADR 0077); `watch_calendars` runs it.
    pub calendar_sync: Arc<CalendarSync>,
}

/// Wires every port to its adapter and builds the router: the JSON API, the reply stream and the pages.
pub fn compose(configured: &Config, environment: &dyn Environment) -> anyhow::Result<App> {
    // Demo mode keeps every path that can hold the user's data in the demo folder, whoever built the configuration.
    let configured = &configured.with_demo();
    if configured.demo.enabled {
        tracing::info!(folder = %configured.demo.folder.display(), "demo mode: fixture mail, calendar and tasks");
        demo::prepare_folder(&configured.demo.fixtures, &configured.demo.folder)
            .map_err(anyhow::Error::msg)?;
    }
    let store = open_store(configured, environment)
        .with_context(|| format!("opening the database at {}", configured.database.path.display()))?;
    let gmail_storage = ExtensionStorage::new(Arc::new(store.clone()), features::GMAIL);
    let credentials = GmailCredentials::resolve(|name| environment.var(name), &gmail_storage)?.variables();
    let with_stored = WithGmail { environment, credentials };
    let defaults = configured.harness()?;
    let saved = Harness::with_overrides(&defaults, &store.overrides()?);
    let running = startable(configured, &with_stored, &defaults, &saved);
    let config = &configured.with_harness(&running);
    let model =
        Arc::new(ModelServerGateway::new(config.model_server(environment)?, Arc::new(store.clone()))?);
    let streams = Arc::new(ReplyStreamHub::default());
    let settings = config.settings()?;
    let demo = match config.demo.enabled {
        true => Some(
            Demo::load(&config.demo.fixtures, settings.place.zone, chrono::Utc::now())
                .map_err(anyhow::Error::msg)?,
        ),
        false => None,
    };
    let (demo_mailbox, demo_calendar, demo_tasks) = match demo {
        Some(Demo { mailbox, calendar, tasks }) => (Some(mailbox), Some(calendar), Some(tasks)),
        None => (None, None, None),
    };
    // The calendar Extensions (ADR 0077): the ICS addresses, or the demo's fixture calendar in their place.
    let ics_storage = ExtensionStorage::new(Arc::new(store.clone()), ics::ID);
    let calendar_client: Arc<dyn CalendarExtension> = match demo_calendar {
        Some(calendar) => Arc::new(calendar),
        None => {
            ics::adopt_address(&ics_storage, &config.calendar.ics_url)?;
            let fetch = Arc::new(GuardedGet::new(Arc::new(store.clone())));
            Arc::new(IcsExtension::new(ics_storage.clone(), settings.place.zone, fetch))
        }
    };
    let calendar_extensions =
        vec![RegisteredCalendarExtension { description: ics::description(), client: calendar_client }];
    let (transcriber, speech): (Arc<dyn Transcriber>, Arc<dyn SpeechServer>) =
        match (config.transcription.base_url.trim(), config.speech_models_dir(environment)) {
            ("", _) | (_, None) => (Arc::new(NoTranscriber), Arc::new(NoSpeechServer)),
            (url, Some(models_dir)) => {
                let language = &config.transcription.language;
                let program = config.transcription.program.trim();
                let process = WhisperProcessConfig {
                    base_url: url.to_string(),
                    language: language.clone(),
                    models_dir,
                    program: (!program.is_empty()).then(|| program.into()),
                    search_path: search_path(environment),
                };
                (
                    Arc::new(
                        WhisperServer::new(url, language, Arc::new(store.clone()))
                            .map_err(anyhow::Error::msg)?,
                    ),
                    Arc::new(
                        WhisperProcess::new(process, Arc::new(store.clone())).map_err(anyhow::Error::msg)?,
                    ),
                )
            }
        };
    let model_downloads: Arc<dyn ModelDownloads> = match Config::model_catalog(environment)? {
        Some((dir, catalog)) => Arc::new(HubDownloads::new(
            catalog,
            dir,
            search_path(environment),
            config::hub_token(environment),
        )),
        None => Arc::new(NoModelDownloads),
    };
    let mut connectors: Vec<Arc<dyn Connector>> = Vec::new();
    let mut gmail = None;
    if let Some(mailbox) = demo_mailbox.filter(|_| config.connectors.gmail.enabled) {
        connectors.push(Arc::new(mailbox));
    } else if let Some(variables) = config.gmail_environment(&with_stored)? {
        let command = config.connectors.gmail.program().canonicalize()?.to_string_lossy().to_string();
        let process = ConnectorProcess::new(vec![command], variables, std::time::Duration::from_secs(30));
        let running = Arc::new(GmailConnector::new(process));
        connectors.push(running.clone());
        gmail = Some(running);
    }
    let program = config.connectors.gmail.program();
    let program = program.canonicalize().unwrap_or(program).to_string_lossy().to_string();
    let mail_accounts = (!config.demo.enabled).then(|| {
        let storage = ExtensionStorage::new(Arc::new(store.clone()), MAIL_ACCOUNTS);
        let test_server = environment.var("MAIL_IMAP_URL");
        let store = Arc::new(store.clone());
        Arc::new(MailAccounts::start(program.clone(), test_server, storage, store.clone(), store))
    });
    connectors.extend(mail_accounts.iter().flat_map(|accounts| accounts.connectors()));
    let gmail_sign_in = (!config.demo.enabled).then(|| {
        Arc::new(GmailSignIn::new(
            program,
            config.gmail_sign_in_environment(environment),
            gmail_storage.clone(),
            gmail,
        )) as Arc<dyn ConnectorSignIn>
    });
    if let Some(url) = config.web_search_url() {
        let search = WebSearchConnector::new(url, Arc::new(store.clone())).map_err(anyhow::Error::msg)?;
        connectors.push(Arc::new(search));
    }
    let notebook_path = config.notebook_folder(environment);
    let notebook: Option<Arc<dyn NotebookFolder>> = notebook_path.clone().map(|path| {
        let dir = NotebookDirectory::new(path);
        if let Err(e) = dir.prepare() {
            tracing::warn!(error = %e, "could not prepare Notebook folder; will be created on first write");
        }
        Arc::new(dir) as Arc<dyn NotebookFolder>
    });
    // The Notebook may lie inside the Vault; its pages reach the model through Recall only (ADR 0008).
    let vault = VaultDirectory::new(notebook_path, environment.var("HOME").map(Into::into));
    let blocked: Arc<dyn BlockedCallLog> = Arc::new(store.clone());
    let extension_storage: Arc<dyn ExtensionStore> = Arc::new(store.clone());
    let task_extensions = extensions::registered(config, &extension_storage, &blocked, demo_tasks)?;
    let mcp_servers = Arc::new(McpServers::new(
        ExtensionStorage::new(extension_storage.clone(), pa_feature_mcp::ID),
        Arc::new(store.clone()),
        blocked.clone(),
        config.database.encryption != Encryption::Off,
    )?);
    // The working copies are kept apart from the database and the user's folders, and are removed when an agent is done.
    let copies = match environment.var("HOME") {
        _ if config.demo.enabled => std::path::absolute(config.demo.folder.join("agents"))?,
        Some(home) => Path::new(&home).join(".cache/personal-assistant/agents"),
        None => std::env::temp_dir().join("personal-assistant-agents"),
    };
    let agents = Arc::new(AgentsFeature::new(
        ExtensionStorage::new(extension_storage.clone(), pa_feature_agents::ID),
        search_path(environment),
        |name| environment.var(name),
        copies,
    )?);
    let ports = Ports {
        sessions: Arc::new(store.clone()),
        session_states: Arc::new(store.clone()),
        facts: Arc::new(store.clone()),
        threads: Arc::new(store.clone()),
        relations: Arc::new(store.clone()),
        tasks: Arc::new(store.clone()),
        summaries: Arc::new(store.clone()),
        transactions: Arc::new(store.clone()),
        approvals: Arc::new(store.clone()),
        disclosures: Arc::new(store.clone()),
        blocked: Arc::new(store.clone()),
        mail_assist: Arc::new(store.clone()),
        mail_inbox_runs: Arc::new(store.clone()),
        rounds: Arc::new(store.clone()),
        briefs: Arc::new(store.clone()),
        matters: Arc::new(store.clone()),
        decision_sources: Vec::new(),
        assistant_name: Arc::new(store.clone()),
        modes: Arc::new(store.clone()),
        harness: Arc::new(store.clone()),
        pages: Arc::new(store.clone()),
        personal_data: Arc::new(store.clone()),
        attachments: Arc::new(store.clone()),
        documents: Arc::new(DocumentText),
        model: model.clone(),
        streams: streams.clone(),
        clock: Arc::new(SystemClock),
        calendar: Arc::new(StoredCalendars::new(Arc::new(store.clone()), true)),
        calendars: Arc::new(store.clone()),
        transcriber,
        speech,
        model_downloads,
        connectors,
        added_connectors: mcp_servers.clone(),
        delegations: Arc::new(store.clone()),
        agents: agents.clone(),
        notebook,
        vault: Arc::new(vault),
        vault_settings: Arc::new(store.clone()),
        task_extensions,
        sync: Arc::new(store.clone()),
        extension_storage,
    };
    let calendar_store = ports.calendars.clone();
    let start = HarnessStart {
        defaults,
        saved,
        running,
        fixed: configured.fixed(environment),
        secrets: configured.secrets(&with_stored),
    };
    let calendar_sync =
        Arc::new(CalendarSync::new(calendar_store, Arc::new(SystemClock), calendar_extensions));
    let services = Arc::new(Services::with_harness(ports, start, Arc::new(EstimatedTokenCounter))?);
    services.harness.on_thinking_changed(Arc::new(move |on| model.set_thinking(on)));
    let trusted = TrustedOrigins::new(&config.server.trusted_origins)?;
    let mail_accounts = mail_accounts.map(|accounts| accounts as Arc<dyn MailAccountSetup>);
    let features =
        Arc::new(features::registry(config, &services, gmail_sign_in, mail_accounts, mcp_servers, agents));
    let addresses = Arc::new(calendars::IcsAddresses::new(ics_storage, calendar_sync.clone()));
    let builder = trusted
        .guard(Router::builder())
        .with(Inbound::over(&services, streams).with_features(features).with_calendar_addresses(addresses));
    let router = pa_web::pages(http::routes(builder)).build();
    Ok(App { router, services, calendar_sync })
}

/// Where the backend looks for `whisper-server`, the programs of its install (ADR 0068) and `curl` (ADR 0092): its `PATH`, then the
/// Homebrew folders, which the `PATH` of a program that launchd started leaves out.
fn search_path(environment: &dyn Environment) -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> =
        environment.var("PATH").map(|path| std::env::split_paths(&path).collect()).unwrap_or_default();
    for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
        if !dirs.iter().any(|known| known == std::path::Path::new(dir)) {
            dirs.push(dir.into());
        }
    }
    dirs
}

/// `saved`, less a Connector that cannot start. Without its program a Connector turned on in the configuration stops the
/// start, but one switched on in the client must not (ADR 0036). Without its credentials Gmail stays off whoever turned
/// it on, because the user enters them on the Features page (ADR 0088).
fn startable(config: &Config, environment: &dyn Environment, defaults: &Harness, saved: &Harness) -> Harness {
    let mut running = saved.clone();
    let no_credentials = !config.demo.enabled && !missing_gmail_credentials(environment).is_empty();
    if saved.connectors.gmail && no_credentials {
        tracing::warn!("Gmail is switched on and not connected, so it stays off");
        running.connectors.gmail = false;
    } else if saved.connectors.gmail && !defaults.connectors.gmail {
        let wanted = config.with_harness(saved);
        if let Err(e) = wanted.gmail_environment(environment) {
            tracing::warn!(error = %e, "the Gmail Connector switched on in the client stays off");
            running.connectors.gmail = false;
        }
    }
    running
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
/// that work is tried again every minute (ADR 0052).
pub fn start_background_work(services: &Arc<Services>) -> anyhow::Result<()> {
    let pending = services.replies.resume_pending_extractions()?;
    tracing::info!(pending, "queued pending extractions");
    let services_for_agents = services.clone();
    let services_for_watch = services.clone();
    let services_for_mail = services.clone();
    let services_for_rounds = services.clone();
    let services_for_sync = services.clone();
    let services_for_transcription = services.clone();
    let services = services.clone();
    tokio::spawn(async move {
        services.consolidation.write_pending_summaries().await;
        let embedded = services.backfill.embed_missing().await;
        services.notebook.update().await;
        tracing::info!(embedded, "start-up work done");
    });
    tokio::spawn(async move {
        if let Err(error) = services_for_agents.delegations.recover().await {
            tracing::warn!(%error, "the work an agent had under way could not be closed");
        }
    });
    watch_memory(services_for_watch);
    watch_mail(services_for_mail);
    watch_rounds(services_for_rounds);
    watch_sync(services_for_sync);
    watch_transcription(services_for_transcription);
    Ok(())
}

/// How often the work a refusal for memory left waiting is tried again while the refusal stands (ADR 0052). A model
/// server with no memory refuses at once, so a try is cheap.
const MEMORY_RETRY: std::time::Duration = std::time::Duration::from_secs(60);

/// The mail-assist task (ADR 0038): the sweeper and the prefetch, each when due. The first wake is one interval after
/// the start, so it does not compete with the start-up work. The interval is read again on each round. Each does nothing
/// without a mail account, so accounts that are switched on later need no restart.
fn watch_mail(services: Arc<Services>) {
    tokio::spawn(async move {
        loop {
            let minutes = u64::from(services.mail_assist.wake_minutes());
            tokio::time::sleep(std::time::Duration::from_secs(60 * minutes)).await;
            services.mail_assist.wake().await;
            // After the prefetch, one after the other, so the two never overlap (ADR 0074).
            pa_application::port::inbound::MailInboxRuns::wake(&*services.mail_inbox_runs).await;
        }
    });
}

/// How often the Round task looks whether a Round may start (ADR 0040), and how long it waits after the start, so
/// it does not compete with the start-up work.
const ROUND_TICK: std::time::Duration = std::time::Duration::from_secs(60);
const ROUND_FIRST_WAKE: std::time::Duration = std::time::Duration::from_secs(180);

/// The Round task (ADR 0040). Each wake checks the gate, so a switch saved in the client applies at the next tick.
fn watch_rounds(services: Arc<Services>) {
    tokio::spawn(async move {
        tokio::time::sleep(ROUND_FIRST_WAKE).await;
        let mut tick = tokio::time::interval(ROUND_TICK);
        loop {
            tick.tick().await;
            services.rounds.wake().await;
            // After the Rounds, one after the other, so the two never ask the model at once (ADR 0102).
            services.matters.wake().await;
        }
    });
}

/// How often the calendar Extensions are read (ADR 0077).
const CALENDAR_SYNC: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// The Sync of the calendar Extensions: at the start, then every five minutes, while the calendar's switch on the
/// Features page is on (ADR 0069).
pub fn watch_calendars(services: Arc<Services>, sync: Arc<CalendarSync>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(CALENDAR_SYNC);
        loop {
            tick.tick().await;
            if services.harness.view().await.saved.settings.calendar_enabled {
                sync.run().await;
            }
        }
    });
}

/// How often the Sync task looks whether a Sync is due. The interval itself is the Extension's setting (ADR 0047).
const SYNC_TICK: std::time::Duration = std::time::Duration::from_secs(30);

/// The Sync task of each task Extension (ADR 0047). With no token or while not connected, a wake reads nothing.
fn watch_sync(services: Arc<Services>) {
    for sync in services.sync.services() {
        let sync = sync.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(SYNC_TICK);
            loop {
                tokio::select! {
                    _ = tick.tick() => sync.run_if_due().await,
                    () = sync.woken() => sync.run().await,
                }
            }
        });
    }
}

/// How often the backend looks whether the Whisper server it started has been idle long enough to stop (ADR 0068).
const TRANSCRIPTION_TICK: std::time::Duration = std::time::Duration::from_secs(30);

/// Stops the Whisper server once it was idle for `transcription.idle_minutes`, or once the user switched
/// transcription off, so its memory goes back to the chat model (ADR 0068).
fn watch_transcription(services: Arc<Services>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(TRANSCRIPTION_TICK);
        loop {
            tick.tick().await;
            services.transcription.stop_when_idle().await;
        }
    });
}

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
