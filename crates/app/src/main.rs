use std::sync::Arc;

use pa_app::config::{Config, Environment, ProcessEnvironment};
use tokio::sync::Notify;
use tracing_subscriber::EnvFilter;

// Debug lines carry ids, counts and timings only (threat model, logging requirement 1).
const DEFAULT_LOG: &str = "info,pa_application=debug,pa_adapters=debug,pa_web=debug,pa_app=debug";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG)))
        .init();
    let environment: Arc<dyn Environment + Send + Sync> = Arc::new(ProcessEnvironment);
    let config = Config::load(&*environment)?;
    if let Some(command) = std::env::args().nth(1) {
        return match (command.as_str(), std::env::args().nth(2)) {
            ("import", Some(plain)) => pa_app::vault::import(&config, std::path::Path::new(&plain)),
            _ => anyhow::bail!("usage: personal-assistant [import <plain database>]"),
        };
    }
    // An encrypted database is opened by the passphrase typed on the unlock page, which serves until then.
    let app = if config.database.encrypted {
        pa_app::vault::unlock(&config, environment.clone()).await?
    } else {
        pa_app::compose(&config, &*environment)?
    };
    pa_app::start_background_work(&app.services)?;
    let listener = tokio::net::TcpListener::bind((config.server.host, config.server.port)).await?;
    tracing::info!(address = %listener.local_addr()?, "listening");
    topcoat::serve_until(listener, app.router, stop(app.shutdown)).await?;
    Ok(())
}

/// Ctrl+C, SIGTERM (what `docker stop` sends), or the app asking to stop: the Lock button, the idle lock.
async fn stop(requested: Arc<Notify>) {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
        () = requested.notified() => {}
    }
}
