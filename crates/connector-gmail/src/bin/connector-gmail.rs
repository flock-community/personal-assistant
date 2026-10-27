//! Started by the backend, which talks to it over stdio. stdout carries the protocol; logs go to stderr.

use std::collections::HashMap;
use std::process::ExitCode;

use pa_connector_gmail::config::{self, ConnectorConfig, REQUIRED_FOR_SERVER};
use pa_connector_gmail::gmail::GmailApi;
use pa_connector_gmail::http::HttpTransport;
use pa_connector_gmail::server;
use pa_connector_gmail::token::AccessTokenSource;
use tokio::io::BufReader;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let env: HashMap<String, String> = std::env::vars().collect();
    let missing = config::missing(&env, &REQUIRED_FOR_SERVER);
    if !missing.is_empty() {
        eprintln!("missing environment variables: {}", missing.join(", "));
        return ExitCode::from(2);
    }
    let config = match ConnectorConfig::from_env(&env) {
        Ok(config) => config,
        Err(refusal) => {
            eprintln!("{refusal}");
            return ExitCode::from(2);
        }
    };
    let http = HttpTransport::new();
    let gmail =
        GmailApi::new(&config.gmail_base_url.clone(), AccessTokenSource::new(config, http.clone()), http);
    match server::serve(&gmail, BufReader::new(tokio::io::stdin()), tokio::io::stdout()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
