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
