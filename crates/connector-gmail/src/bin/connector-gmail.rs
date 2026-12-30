//! Started by the backend, which talks to it over stdio. stdout carries the protocol; logs go to stderr. With the
//! argument `consent` it runs the consent flow instead and writes two JSON lines: `url`, then `refresh_token` or
//! `error` (ADR 0088). With an app password in place of the OAuth credentials it uses IMAP (ADR 0089), and with the
//! argument `login` it only tries that password and writes one JSON line: `ok` or `error`. With the variables of another
//! mail account it serves that account over IMAP and nothing of Gmail.

use std::collections::HashMap;
use std::process::ExitCode;

use pa_connector_gmail::config::{
    self, ConnectorConfig, ImapConfig, MailAccountConfig, REQUIRED_FOR_CONSENT, REQUIRED_FOR_IMAP,
    REQUIRED_FOR_MAIL_ACCOUNT, REQUIRED_FOR_SERVER,
};
use pa_connector_gmail::consent::Consent;
use pa_connector_gmail::gmail::GmailApi;
use pa_connector_gmail::http::HttpTransport;
use pa_connector_gmail::imap::ImapMailbox;
use pa_connector_gmail::imap_plain::PlainMailbox;
use pa_connector_gmail::server::{self, Mailbox};
use pa_connector_gmail::token::AccessTokenSource;
use serde_json::json;
use tokio::io::BufReader;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let env: HashMap<String, String> = std::env::vars().collect();
    let mode = std::env::args().nth(1);
    if REQUIRED_FOR_MAIL_ACCOUNT.iter().any(|name| env.contains_key(*name)) {
        return for_mail_account(&env).await;
    }
    if mode.as_deref() == Some("login") || env.contains_key("GMAIL_APP_PASSWORD") {
        return with_app_password(&env, mode.as_deref() == Some("login")).await;
    }
    let consent = mode.as_deref() == Some("consent");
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
    serve(&gmail).await
}

async fn with_app_password(env: &HashMap<String, String>, login: bool) -> ExitCode {
    let missing = config::missing(env, &REQUIRED_FOR_IMAP);
    if !missing.is_empty() {
        eprintln!("missing environment variables: {}", missing.join(", "));
        return ExitCode::from(2);
    }
    if REQUIRED_FOR_SERVER.iter().any(|name| env.contains_key(*name)) {
        eprintln!("the environment holds an app password and OAuth credentials; give one of the two");
        return ExitCode::from(2);
    }
    let gmail = match ImapConfig::from_env(env) {
        Ok(config) => ImapMailbox::new(config),
        Err(refusal) => {
            eprintln!("{refusal}");
            return ExitCode::from(2);
        }
    };
    if !login {
        return serve(&gmail).await;
    }
    match gmail.check().await {
        Ok(()) => {
            println!("{}", json!({ "ok": true }));
            ExitCode::SUCCESS
        }
        Err(failure) => {
            println!("{}", json!({ "error": failure.to_string() }));
            ExitCode::FAILURE
        }
    }
}

async fn for_mail_account(env: &HashMap<String, String>) -> ExitCode {
    if REQUIRED_FOR_SERVER.iter().chain(&REQUIRED_FOR_IMAP).any(|name| env.contains_key(*name)) {
        eprintln!("the environment holds a mail account and Gmail credentials; give one of the two");
        return ExitCode::from(2);
    }
    let missing = config::missing(env, &REQUIRED_FOR_MAIL_ACCOUNT);
    if !missing.is_empty() {
        eprintln!("missing environment variables: {}", missing.join(", "));
        return ExitCode::from(2);
    }
    match MailAccountConfig::from_env(env) {
        Ok(config) => serve(&PlainMailbox::new(config)).await,
        Err(refusal) => {
            eprintln!("{refusal}");
            ExitCode::from(2)
        }
    }
}

async fn serve(gmail: &impl Mailbox) -> ExitCode {
    match server::serve(gmail, BufReader::new(tokio::io::stdin()), tokio::io::stdout()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
