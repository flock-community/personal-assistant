//! The one-time consent flow (ADR 0022). Prints the refresh token for the user to paste into `.env` as
//! GMAIL_REFRESH_TOKEN. Writes no files.

use std::collections::HashMap;
use std::process::ExitCode;

use pa_connector_gmail::config::{self, ConnectorConfig, REQUIRED_FOR_CONSENT};
use pa_connector_gmail::consent::Consent;
use pa_connector_gmail::http::HttpTransport;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let env: HashMap<String, String> = std::env::vars().collect();
    let missing = config::missing(&env, &REQUIRED_FOR_CONSENT);
    if !missing.is_empty() {
        eprintln!("missing environment variables: {}", missing.join(", "));
        eprintln!("Load your .env first: set -a; source .env; set +a");
        return ExitCode::from(2);
    }
    let config = match ConnectorConfig::from_env(&env) {
        Ok(config) => config,
        Err(refusal) => {
            eprintln!("{refusal}");
            return ExitCode::from(2);
        }
    };
    let announce = async |url: String| {
        println!(
            "Open this URL in your browser and grant access to read your mail and change its labels:\n\n{url}\n\nWaiting for the redirect..."
        );
    };
    match Consent::new(config, HttpTransport::new()).run(announce).await {
        Ok(token) => {
            println!("\nAdd this line to your .env file:\n\nGMAIL_REFRESH_TOKEN={token}");
            ExitCode::SUCCESS
        }
        Err(failure) => {
            eprintln!("{failure}");
            ExitCode::FAILURE
        }
    }
}
