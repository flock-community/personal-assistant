use pa_app::config::{Config, ProcessEnvironment};
use tracing_subscriber::EnvFilter;

// Debug lines carry ids, counts and timings only (threat model, logging requirement 1).
const DEFAULT_LOG: &str = "info,pa_application=debug,pa_adapters=debug,pa_web=debug,pa_app=debug";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG)))
        .init();
    let environment = ProcessEnvironment;
    let config = Config::load(&environment)?;
    let app = pa_app::compose(&config, &environment)?;
    pa_app::start_background_work(&app.services)?;
    pa_app::watch_calendars(app.services.clone(), app.calendar_sync.clone());
    let listener = tokio::net::TcpListener::bind((config.server.host, config.server.port)).await?;
    tracing::info!(address = %listener.local_addr()?, "listening");
    topcoat::serve(listener, app.router).await?;
    Ok(())
}
