mod support;

use std::collections::HashMap;

use pa_connector_gmail::config::ConnectorConfig;
use pa_connector_gmail::consent::{Consent, challenge};
use pa_connector_gmail::http::HttpTransport;
use support::google::FakeGoogle;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const AUTHORIZATION: &str = "https://consent.example.invalid/auth";

fn consent(google: &FakeGoogle) -> Consent {
    let config = ConnectorConfig {
        client_id: "fake-client-id".into(),
        client_secret: "fake-client-secret".into(),
        refresh_token: String::new(),
        gmail_base_url: google.base_url(),
        oauth_base_url: google.base_url(),
    };
    Consent::with_authorization_url(config, HttpTransport::new(), AUTHORIZATION)
}

fn parse(url: &str) -> HashMap<String, String> {
    let query = url.split_once('?').unwrap().1;
    url::form_urlencoded::parse(query.as_bytes()).into_owned().collect()
}

async fn get(url: &str) -> u16 {
    reqwest::get(url).await.unwrap().status().as_u16()
}

/// Speaks HTTP directly, since an HTTP client refuses a malformed escape.
async fn raw_get_status(base_url: &str, path_and_query: &str) -> u16 {
    let address = base_url.trim_start_matches("http://");
    let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
    let request = format!("GET {path_and_query} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    socket.read_to_string(&mut answer).await.unwrap();
    answer.split(' ').nth(1).unwrap().parse().unwrap()
}

#[tokio::test]
async fn the_consent_flow_asks_for_gmail_modify_with_pkce_on_a_loopback_port_and_returns_the_refresh_token() {
    let google = FakeGoogle::start().await;
    let mut announced = String::new();

    let token = consent(&google)
        .run(async |url: String| {
            announced = url.clone();
            let query = parse(&url);
            get(&format!("{}/?code=fake-code&state={}", query["redirect_uri"], query["state"])).await;
        })
        .await
        .unwrap();

    assert_eq!(token, "granted-refresh-token");
    assert!(announced.starts_with("https://consent.example.invalid/auth?"));
    let query = parse(&announced);
    assert_eq!(query["scope"], "https://www.googleapis.com/auth/gmail.modify");
    assert_eq!(query["code_challenge_method"], "S256");
    assert_eq!(query["access_type"], "offline");
    assert!(query["redirect_uri"].starts_with("http://127.0.0.1:"));
    let exchanges = google.token_requests().await;
    assert_eq!(exchanges.len(), 1);
    let exchange = &exchanges[0].form;
    assert_eq!(exchange["grant_type"], "authorization_code");
    assert_eq!(exchange["code"], "fake-code");
    assert_eq!(exchange["redirect_uri"], query["redirect_uri"]);
    assert_eq!(challenge(&exchange["code_verifier"]), query["code_challenge"]);
}

#[tokio::test]
async fn requests_with_a_missing_or_wrong_state_get_400_and_are_ignored_then_the_real_redirect_succeeds() {
    let google = FakeGoogle::start().await;
    let mut statuses = Vec::new();

    let token = consent(&google)
        .run(async |url: String| {
            let query = parse(&url);
            let redirect = &query["redirect_uri"];
            statuses.push(get(&format!("{redirect}/?code=attacker-code&state=wrong")).await);
            statuses.push(get(&format!("{redirect}/?code=attacker-code")).await);
            statuses.push(get(&format!("{redirect}/?error=access_denied&state=wrong")).await);
            assert!(google.token_requests().await.is_empty());
            statuses.push(get(&format!("{redirect}/?code=fake-code&state={}", query["state"])).await);
            statuses.push(get(&format!("{redirect}/?code=second-code&state={}", query["state"])).await);
        })
        .await
        .unwrap();

    assert_eq!(statuses, [400, 400, 400, 200, 400]);
    assert_eq!(token, "granted-refresh-token");
    let exchanges = google.token_requests().await;
    assert_eq!(exchanges.len(), 1);
    assert_eq!(exchanges[0].form["code"], "fake-code");
}

#[tokio::test]
async fn an_error_redirect_with_the_right_state_fails_the_flow_without_a_token_request() {
    let google = FakeGoogle::start().await;

    let failure = consent(&google)
        .run(async |url: String| {
            let query = parse(&url);
            get(&format!("{}/?error=access_denied&state={}", query["redirect_uri"], query["state"])).await;
        })
        .await
        .unwrap_err();

    assert_eq!(failure, "consent was refused");
    assert!(google.token_requests().await.is_empty());
}

#[tokio::test]
async fn a_malformed_percent_escape_gets_400_and_the_flow_still_completes_on_a_valid_redirect() {
    let google = FakeGoogle::start().await;
    let mut malformed = 0;

    let token = consent(&google)
        .run(async |url: String| {
            let query = parse(&url);
            let redirect = &query["redirect_uri"];
            malformed = raw_get_status(redirect, &format!("/?code=%zz&state={}", query["state"])).await;
            get(&format!("{redirect}/?code=fake-code&state={}", query["state"])).await;
        })
        .await
        .unwrap();

    assert_eq!(malformed, 400);
    assert_eq!(token, "granted-refresh-token");
}
