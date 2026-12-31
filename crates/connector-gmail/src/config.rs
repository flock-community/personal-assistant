use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use url::{Host, Url};

pub const DEFAULT_GMAIL_BASE_URL: &str = "https://gmail.googleapis.com";
pub const DEFAULT_OAUTH_BASE_URL: &str = "https://oauth2.googleapis.com";

pub const REQUIRED_FOR_SERVER: [&str; 3] = ["GMAIL_CLIENT_ID", "GMAIL_CLIENT_SECRET", "GMAIL_REFRESH_TOKEN"];
pub const REQUIRED_FOR_CONSENT: [&str; 2] = ["GMAIL_CLIENT_ID", "GMAIL_CLIENT_SECRET"];

/// The IMAP server of the app password way, over TLS (ADR 0089). A mail account has a server of its own.
pub const IMAP_HOST: &str = "imap.gmail.com";
pub const IMAP_PORT: u16 = 993;

pub const REQUIRED_FOR_IMAP: [&str; 2] = ["GMAIL_ADDRESS", "GMAIL_APP_PASSWORD"];

/// What one mail account the user added needs. One of these in the environment chooses that way.
pub const REQUIRED_FOR_MAIL_ACCOUNT: [&str; 4] =
    ["MAIL_ACCOUNT", "MAIL_ADDRESS", "MAIL_PASSWORD", "MAIL_IMAP_HOST"];

/// Starts the refusal of a server name.
pub const SERVER_REFUSED: &str = "MAIL_IMAP_HOST: ";

/// The name the backend knows the account by. It starts every id the Connector gives.
static ACCOUNT_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^mail-[a-z0-9]{1,12}$").expect("a valid pattern"));

/// How to reach one IMAP server and log in. No Debug: it holds the password.
#[derive(Clone)]
pub struct ImapConfig {
    pub host: String,
    pub address: String,
    pub password: String,
    /// The port of a fake server on this machine, reached without TLS. None: `host`.
    pub loopback_port: Option<u16>,
}

impl ImapConfig {
    /// Fails, naming the variable and never repeating its value.
    pub fn from_env(env: &HashMap<String, String>) -> Result<Self, String> {
        let value = |name: &str| env.get(name).map(|v| v.trim().to_string()).unwrap_or_default();
        Ok(Self {
            host: IMAP_HOST.into(),
            address: value("GMAIL_ADDRESS"),
            password: value("GMAIL_APP_PASSWORD"),
            loopback_port: loopback_port(env, "GMAIL_IMAP_URL")?,
        })
    }
}

fn loopback_port(env: &HashMap<String, String>, name: &str) -> Result<Option<u16>, String> {
    match env.get(name).map(|url| url.trim()).unwrap_or_default() {
        "" => Ok(None),
        url => url
            .strip_prefix("imap://127.0.0.1:")
            .and_then(|port| port.parse().ok())
            .map(Some)
            .ok_or(format!("{name} must be imap://127.0.0.1 with a port; it is for tests only")),
    }
}

/// One mail account the user added: its name, and how to reach its server.
pub struct MailAccountConfig {
    pub account: String,
    pub imap: ImapConfig,
}

impl MailAccountConfig {
    /// Fails, naming the variable and never repeating its value. What follows [`SERVER_REFUSED`] is for the user.
    pub fn from_env(env: &HashMap<String, String>) -> Result<Self, String> {
        let value = |name: &str| env.get(name).cloned().unwrap_or_default();
        let account = value("MAIL_ACCOUNT");
        if !ACCOUNT_NAME.is_match(&account) {
            return Err("MAIL_ACCOUNT must be mail- and 1 to 12 lowercase letters or digits".into());
        }
        let host =
            server_name(value("MAIL_IMAP_HOST").trim()).map_err(|why| format!("{SERVER_REFUSED}{why}"))?;
        let mut password = value("MAIL_PASSWORD");
        if host == IMAP_HOST {
            // Google shows an app password in groups of 4 letters.
            password.retain(|c| !c.is_whitespace());
        }
        Ok(Self {
            account,
            imap: ImapConfig {
                host,
                address: value("MAIL_ADDRESS").trim().into(),
                password,
                loopback_port: loopback_port(env, "MAIL_IMAP_URL")?,
            },
        })
    }

    pub fn is_gmail(&self) -> bool {
        self.imap.host == IMAP_HOST
    }
}

/// A DNS name with a dot. Gmail's server has two names and gets one here.
fn server_name(host: &str) -> Result<String, &'static str> {
    let name = match Host::parse(host) {
        Ok(Host::Domain(name)) if name.contains('.') && !name.ends_with('.') => name,
        _ => return Err("Enter the name of the server, such as imap.example.org, without a port."),
    };
    Ok(if name == "imap.googlemail.com" { IMAP_HOST.into() } else { name })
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
