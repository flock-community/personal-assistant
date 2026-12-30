mod support;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pa_connector_gmail::Failure;
use pa_connector_gmail::config::ConnectorConfig;
use pa_connector_gmail::http::HttpTransport;
use pa_connector_gmail::token::AccessTokenSource;
use support::google::FakeGoogle;

#[tokio::test]
async fn the_token_is_reused_until_a_minute_before_it_expires_then_refreshed() {
    let google = FakeGoogle::start().await;
    google.state().access_token_lifetime_seconds = 3600;
    let now = Arc::new(Mutex::new(Instant::now()));
    let clock = now.clone();
    let config = ConnectorConfig {
        client_id: "id".into(),
        client_secret: "secret".into(),
        refresh_token: "fake-refresh-token".into(),
        gmail_base_url: google.base_url(),
        oauth_base_url: google.base_url(),
    };
    let source =
        AccessTokenSource::with_clock(config, HttpTransport::new(), Box::new(move || *clock.lock().unwrap()));
    let advance = |seconds| *now.lock().unwrap() += Duration::from_secs(seconds);

    assert_eq!(source.current().await.unwrap(), "fake-access-token-1");
    advance(3539);
    assert_eq!(source.current().await.unwrap(), "fake-access-token-1");
    assert_eq!(google.token_requests().await.len(), 1);

    google.state().access_token = "fake-access-token-2".into();
    advance(2);
    assert_eq!(source.current().await.unwrap(), "fake-access-token-2");
    assert_eq!(google.token_requests().await.len(), 2);
}

#[tokio::test]
async fn a_refresh_token_google_no_longer_takes_is_told_apart_from_any_other_failure() {
    let google = FakeGoogle::start().await;
    let source = |refresh_token: &str, base_url: String| {
        let config = ConnectorConfig {
            client_id: "id".into(),
            client_secret: "secret".into(),
            refresh_token: refresh_token.into(),
            gmail_base_url: base_url.clone(),
            oauth_base_url: base_url,
        };
        AccessTokenSource::new(config, HttpTransport::new())
    };

    let revoked = source("revoked", google.base_url()).current().await;
    let elsewhere = source("fake-refresh-token", format!("{}/gmail", google.base_url())).current().await;

    assert_eq!(revoked, Err(Failure::SignInRefused));
    assert_eq!(elsewhere, Err(Failure::Unusable));
}
