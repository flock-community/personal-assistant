//! Started by the backend, which talks to it over stdio. stdout carries the protocol; logs go to stderr. With the
//! argument `consent` it runs the consent flow instead and writes two JSON lines: `url`, then `refresh_token` or
//! `error` (ADR 0088).

use std::collections::HashMap;
use std::process::ExitCode;

use pa_connector_gmail::config::{self, ConnectorConfig, REQUIRED_FOR_CONSENT, REQUIRED_FOR_SERVER};
use pa_connector_gmail::consent::Consent;
use pa_connector_gmail::gmail::GmailApi;
use pa_connector_gmail::http::HttpTransport;
use pa_connector_gmail::server;
use pa_connector_gmail::token::AccessTokenSource;
use serde_json::json;
use tokio::io::BufReader;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let env: HashMap<String, String> = std::env::vars().collect();
    let consent = std::env::args().nth(1).as_deref() == Some("consent");
    let required: &[&str] = if consent { &REQUIRED_FOR_CONSENT } else { &REQUIRED_FOR_SERVER };
    let missing = config::missing(&env, required);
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
    if consent {
        let announce = async |url: String| println!("{}", json!({ "url": url }));
        return match Consent::new(config, http).run(announce).await {
            Ok(token) => {
                println!("{}", json!({ "refresh_token": token }));
                ExitCode::SUCCESS
            }
            Err(failure) => {
                println!("{}", json!({ "error": failure }));
                ExitCode::FAILURE
            }
        };
    }
    let gmail =
        GmailApi::new(&config.gmail_base_url.clone(), AccessTokenSource::new(config, http.clone()), http);
    match server::serve(&gmail, BufReader::new(tokio::io::stdin()), tokio::io::stdout()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
