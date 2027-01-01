use std::collections::HashMap;

use pa_connector_gmail::config::{self, ConnectorConfig, REQUIRED_FOR_SERVER};

fn env(extra: &[(&str, &str)]) -> HashMap<String, String> {
    [("GMAIL_CLIENT_ID", "id"), ("GMAIL_CLIENT_SECRET", "secret"), ("GMAIL_REFRESH_TOKEN", "refresh")]
        .iter()
        .chain(extra)
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn base_url_overrides_must_be_https_or_http_for_this_machine_only() {
    let api = |url| ConnectorConfig::from_env(&env(&[("GMAIL_API_BASE_URL", url)]));
    let oauth = |url| ConnectorConfig::from_env(&env(&[("GMAIL_OAUTH_BASE_URL", url)]));

    assert_eq!(api("https://gmail.example.invalid").unwrap().gmail_base_url, "https://gmail.example.invalid");
    assert_eq!(api("http://127.0.0.1:9999").unwrap().gmail_base_url, "http://127.0.0.1:9999");
    assert_eq!(oauth("http://localhost:9999").unwrap().oauth_base_url, "http://localhost:9999");

    for refused in
        ["http://gmail.example.invalid", "ftp://127.0.0.1", "not a url", "http://127.0.0.1.evil.invalid"]
    {
        assert!(api(refused).is_err(), "{refused}");
        assert!(oauth(refused).is_err(), "{refused}");
    }
}

#[test]
fn the_refusal_names_the_variable_and_does_not_repeat_the_url() {
    let refusal =
        ConnectorConfig::from_env(&env(&[("GMAIL_API_BASE_URL", "http://secret-host.invalid")])).unwrap_err();

    assert!(refusal.contains("GMAIL_API_BASE_URL"));
    assert!(!refusal.contains("secret-host"));
}

#[test]
fn unset_or_blank_base_urls_are_googles_hosts() {
    let config = ConnectorConfig::from_env(&env(&[("GMAIL_OAUTH_BASE_URL", " ")])).unwrap();

    assert_eq!(config.gmail_base_url, "https://gmail.googleapis.com");
    assert_eq!(config.oauth_base_url, "https://oauth2.googleapis.com");
    assert_eq!(config.token_url(), "https://oauth2.googleapis.com/token");
}

#[test]
fn missing_credentials_are_named_and_never_echoed() {
    let partial = HashMap::from([
        ("GMAIL_CLIENT_ID".to_string(), "visible-id".to_string()),
        ("GMAIL_CLIENT_SECRET".to_string(), "  ".to_string()),
    ]);

    assert_eq!(
        config::missing(&partial, &REQUIRED_FOR_SERVER),
        ["GMAIL_CLIENT_SECRET", "GMAIL_REFRESH_TOKEN"]
    );
}

/// Runs the program with `environment` until it refuses to start, and gives its exit code and stderr.
fn started_with(environment: &[(&str, &str)]) -> (Option<i32>, String) {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_connector-gmail"))
        .env_clear()
        .envs(environment.iter().copied())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    (output.status.code(), String::from_utf8_lossy(&output.stderr).to_string())
}

/// A process serves the Feature Gmail or one mail account the user added. The server of a mail account is a name on the
/// internet.
#[test]
fn a_mail_account_does_not_start_next_to_gmail_credentials_or_with_a_server_it_must_not_reach() {
    let account = |host: &'static str| {
        vec![
            ("MAIL_ACCOUNT", "mail-work"),
            ("MAIL_ADDRESS", "me@example.org"),
            ("MAIL_PASSWORD", "hidden-word"),
            ("MAIL_IMAP_HOST", host),
        ]
    };
    assert_eq!(started_with(&account("imap.example.org")).0, Some(0), "it ends with its input");
    for gmail in [
        "GMAIL_CLIENT_ID",
        "GMAIL_CLIENT_SECRET",
        "GMAIL_REFRESH_TOKEN",
        "GMAIL_ADDRESS",
        "GMAIL_APP_PASSWORD",
    ] {
        let (code, stderr) =
            started_with(&[account("imap.example.org"), vec![(gmail, "hidden-word")]].concat());
        assert_eq!(code, Some(2), "{gmail}");
        assert!(stderr.contains("Gmail") && !stderr.contains("hidden-word"));
        assert_eq!(started_with(&[("MAIL_IMAP_HOST", "imap.example.org"), (gmail, "x")]).0, Some(2));
    }
    for host in [
        "10.0.0.1",
        "0x7f.1",
        "[::1]",
        "localhost",
        "mail",
        "imap.example.org:143",
        "a b.example.org",
        "imap.example.org.",
    ] {
        let (code, stderr) = started_with(&account(host));
        assert_eq!(code, Some(2), "{host}");
        assert!(stderr.contains("MAIL_IMAP_HOST") && !stderr.contains("hidden-word"), "{stderr}");
    }
    for host in ["imap.gmail.com", "IMAP.gmail.com", "imap.googlemail.com"] {
        assert_eq!(started_with(&account(host)).0, Some(0), "{host}");
    }
    for name in ["gmail", "mail-", "mail-Work", "mail-a_b", "mail-abcdefghijklm"] {
        let mut other = account("imap.example.org");
        other[0].1 = name;
        assert_eq!(started_with(&other).0, Some(2), "{name}");
    }
    let (_, stderr) = started_with(&account("imap.example.org")[..2]);
    assert!(stderr.contains("MAIL_PASSWORD, MAIL_IMAP_HOST"), "{stderr}");
}
