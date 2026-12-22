use std::collections::HashMap;

use url::{Host, Url};

pub const DEFAULT_GMAIL_BASE_URL: &str = "https://gmail.googleapis.com";
pub const DEFAULT_OAUTH_BASE_URL: &str = "https://oauth2.googleapis.com";

pub const REQUIRED_FOR_SERVER: [&str; 3] = ["GMAIL_CLIENT_ID", "GMAIL_CLIENT_SECRET", "GMAIL_REFRESH_TOKEN"];
pub const REQUIRED_FOR_CONSENT: [&str; 2] = ["GMAIL_CLIENT_ID", "GMAIL_CLIENT_SECRET"];

/// The one IMAP server the Connector reaches, over TLS (ADR 0089).
pub const IMAP_HOST: &str = "imap.gmail.com";
pub const IMAP_PORT: u16 = 993;

pub const REQUIRED_FOR_IMAP: [&str; 2] = ["GMAIL_ADDRESS", "GMAIL_APP_PASSWORD"];

/// What the app password way needs. No Debug: it holds the password.
#[derive(Clone)]
pub struct ImapConfig {
    pub address: String,
    pub password: String,
    /// The port of a fake server on this machine, reached without TLS. None: [`IMAP_HOST`].
    pub loopback_port: Option<u16>,
}

impl ImapConfig {
    /// Fails, naming the variable and never repeating its value.
    pub fn from_env(env: &HashMap<String, String>) -> Result<Self, String> {
        let value = |name: &str| env.get(name).map(|v| v.trim().to_string()).unwrap_or_default();
        let loopback_port = match value("GMAIL_IMAP_URL").as_str() {
            "" => None,
            url => Some(
                url.strip_prefix("imap://127.0.0.1:")
                    .and_then(|port| port.parse().ok())
                    .ok_or("GMAIL_IMAP_URL must be imap://127.0.0.1 with a port; it is for tests only")?,
            ),
        };
        Ok(Self { address: value("GMAIL_ADDRESS"), password: value("GMAIL_APP_PASSWORD"), loopback_port })
    }
}

/// What the Connector needs, from the environment only: whoever starts the process loads the git-ignored `.env`.
/// The base URLs are for the fakes of tests and the demo; unset, the Connector talks to Google.
#[derive(Clone, Debug, PartialEq)]
pub struct ConnectorConfig {
    pub client_id: String,
    pub client_secret: String,
    pub refresh_token: String,
    pub gmail_base_url: String,
    pub oauth_base_url: String,
}

impl ConnectorConfig {
    /// Fails, naming the variable and never repeating its value, on a base URL that is not https, or plain http for
    /// another host than this machine.
    pub fn from_env(env: &HashMap<String, String>) -> Result<Self, String> {
        let value = |name: &str| env.get(name).cloned().unwrap_or_default();
        let url = |name: &str, default: &str| {
            let given = value(name);
            let url = if given.trim().is_empty() { default.to_string() } else { given };
            require_secure(&url, name).map(|()| url)
        };
        Ok(Self {
            client_id: value("GMAIL_CLIENT_ID"),
            client_secret: value("GMAIL_CLIENT_SECRET"),
            refresh_token: value("GMAIL_REFRESH_TOKEN"),
            gmail_base_url: url("GMAIL_API_BASE_URL", DEFAULT_GMAIL_BASE_URL)?,
            oauth_base_url: url("GMAIL_OAUTH_BASE_URL", DEFAULT_OAUTH_BASE_URL)?,
        })
    }

    pub fn token_url(&self) -> String {
        format!("{}/token", self.oauth_base_url.trim_end_matches('/'))
    }
}

/// The names of `names` that are unset or blank. Names only: a value is never echoed.
pub fn missing<'a>(env: &HashMap<String, String>, names: &[&'a str]) -> Vec<&'a str> {
    names.iter().copied().filter(|name| env.get(*name).is_none_or(|v| v.trim().is_empty())).collect()
}

fn require_secure(url: &str, variable: &str) -> Result<(), String> {
    let accepted = Url::parse(url).is_ok_and(|url| {
        let local = matches!(url.host(), Some(Host::Domain("localhost")))
            || url.host() == Some(Host::Ipv4([127, 0, 0, 1].into()));
        url.scheme() == "https" || (url.scheme() == "http" && local)
    });
    if accepted {
        Ok(())
    } else {
        Err(format!("{variable} must be an https URL, or http only for 127.0.0.1 or localhost"))
    }
}
