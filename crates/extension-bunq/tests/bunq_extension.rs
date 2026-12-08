//! The bunq Extension against a stand-in for the bunq API (ADR 0078): registration, signatures both ways, the session,
//! and the paging of payments. Every key here is made for the test run and protects nothing.

use std::sync::{Arc, OnceLock};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use chrono::NaiveDate;
use pa_application::port::outbound::{ExtensionStorage, ExtensionStore, MoneyExtension, TOKEN_KEY};
use pa_application::testing::InMemoryStore;
use pa_domain::money::AccountKind;
use pa_extension_bunq::{BunqConfig, BunqExtension};
use rsa::pkcs1v15::{Signature, SigningKey, VerifyingKey};
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey, EncodePublicKey, LineEnding};
use rsa::sha2::Sha256;
use rsa::signature::{SignatureEncoding, Signer, Verifier};
use rsa::{RsaPrivateKey, RsaPublicKey};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Small keys, made once per run: the client's, bunq's, and one that is neither.
fn keys() -> &'static [RsaPrivateKey; 3] {
    static KEYS: OnceLock<[RsaPrivateKey; 3]> = OnceLock::new();
    KEYS.get_or_init(|| {
        let make = || RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 1024).unwrap();
        [make(), make(), make()]
    })
}

fn client_key() -> &'static RsaPrivateKey {
    &keys()[0]
}

fn server_key() -> &'static RsaPrivateKey {
    &keys()[1]
}

fn stranger_key() -> &'static RsaPrivateKey {
    &keys()[2]
}

fn signed_by(key: &RsaPrivateKey, body: &Value) -> ResponseTemplate {
    let text = body.to_string();
    let signature: Signature = SigningKey::<Sha256>::new(key.clone()).sign(text.as_bytes());
    ResponseTemplate::new(200)
        .set_body_raw(text, "application/json")
        .insert_header("X-Bunq-Server-Signature", BASE64.encode(signature.to_bytes()))
}

fn signed(body: &Value) -> ResponseTemplate {
    signed_by(server_key(), body)
}

fn payment(id: u64, day: &str, value: &str, description: &str) -> Value {
    json!({ "Payment": {
        "id": id,
        "created": format!("{day} 10:15:00.123456"),
        "amount": { "value": value, "currency": "EUR" },
        "description": description,
        "type": "IDEAL",
        "counterparty_alias": { "iban": "NL20TEST0123456789", "display_name": "Shop" },
        "balance_after_mutation": { "value": "100.00", "currency": "EUR" }
    }})
}

fn page(payments: Vec<Value>) -> Value {
    json!({ "Response": payments, "Pagination": {} })
}

/// The registration steps and the accounts, as bunq answers them.
async fn bank() -> MockServer {
    let server = MockServer::start().await;
    let server_public = server_key().to_public_key().to_public_key_pem(LineEnding::LF).unwrap();
    Mock::given(method("POST"))
        .and(path("/v1/installation"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "Response": [
            { "Id": { "id": 1 } },
            { "Token": { "token": "installation-token" } },
            { "ServerPublicKey": { "server_public_key": server_public } }
        ]})))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/device-server"))
        .and(header("X-Bunq-Client-Authentication", "installation-token"))
        .respond_with(signed(&json!({ "Response": [{ "Id": { "id": 2 } }] })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/session-server"))
        .and(header("X-Bunq-Client-Authentication", "installation-token"))
        .respond_with(signed(&json!({ "Response": [
            { "Id": { "id": 3 } },
            { "Token": { "token": "session-token" } },
            { "UserPerson": { "id": 7, "display_name": "Test" } }
        ]})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/user/7/monetary-account"))
        .and(header("X-Bunq-Client-Authentication", "session-token"))
        .respond_with(signed(&json!({ "Response": [
            { "MonetaryAccountBank": {
                "id": 11, "description": "Daily", "currency": "EUR", "status": "ACTIVE",
                "balance": { "value": "1234.56", "currency": "EUR" },
                "alias": [{ "type": "EMAIL", "value": "a@example.invalid" },
                          { "type": "IBAN", "value": "NL02TEST0123456789", "name": "Test" }]
            }},
            { "MonetaryAccountSavings": {
                "id": 12, "description": "Holiday", "currency": "EUR", "status": "CANCELLED",
                "balance": { "value": "0.00", "currency": "EUR" }, "alias": []
            }}
        ]})))
        .mount(&server)
        .await;
    server
}

/// Pages of two payments, newest first: 5 and 4, then 3 and 2, then 1.
async fn payments(server: &MockServer) {
    let at = |older: Option<&str>, body: Value| {
        let mut mock = Mock::given(method("GET"))
            .and(path("/v1/user/7/monetary-account/11/payment"))
            .and(query_param("count", "2"));
        if let Some(older) = older {
            mock = mock.and(query_param("older_id", older));
        }
        mock.respond_with(signed(&body)).with_priority(if older.is_some() { 1 } else { 5 })
    };
    at(
        None,
        page(vec![
            payment(5, "2026-11-28", "-4.50", "Coffee"),
            payment(4, "2026-11-27", "-42.10", "Groceries"),
        ]),
    )
    .mount(server)
    .await;
    at(
        Some("4"),
        page(vec![payment(3, "2026-11-25", "2500.00", "Salary"), payment(2, "2026-10-02", "-9.99", "Old")]),
    )
    .mount(server)
    .await;
    at(Some("2"), page(vec![payment(1, "2026-09-01", "-1.00", "Older")])).mount(server).await;
}

fn extension(server: &MockServer, store: &Arc<InMemoryStore>) -> BunqExtension {
    let config = BunqConfig { url: server.uri(), pause_ms: 0, any_address: false };
    BunqExtension::new(&config, ExtensionStorage::new(store.clone(), "bunq"), store.clone())
        .unwrap()
        .with_page_size(2)
}

/// A store with the API key and the client's key, so no test waits for a 2048-bit key.
fn store() -> Arc<InMemoryStore> {
    let store = Arc::new(InMemoryStore::default());
    store.set("bunq", TOKEN_KEY, "test-api-key").unwrap();
    store.set("bunq", "private_key", &client_key().to_pkcs8_pem(LineEnding::LF).unwrap()).unwrap();
    store
}

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

async fn requests_to(server: &MockServer, to: &str) -> Vec<wiremock::Request> {
    server.received_requests().await.unwrap().into_iter().filter(|r| r.url.path() == to).collect()
}

#[tokio::test]
async fn it_registers_once_signs_each_step_and_reads_the_accounts() {
    let server = bank().await;
    let store = store();
    let bunq = extension(&server, &store);

    let accounts = bunq.accounts().await.unwrap();
    bunq.accounts().await.unwrap();

    let [daily, holiday] = accounts.as_slice() else { panic!("two accounts") };
    assert_eq!(daily.id, "11");
    assert_eq!(daily.name, "Daily");
    assert_eq!(daily.kind, AccountKind::Checking);
    assert_eq!(daily.iban.as_deref(), Some("NL02TEST0123456789"));
    assert_eq!(daily.balance_cents, Some(123_456));
    assert!(daily.active);
    assert_eq!(holiday.kind, AccountKind::Savings);
    assert!(!holiday.active);

    for step in ["/v1/installation", "/v1/device-server", "/v1/session-server"] {
        let requests = requests_to(&server, step).await;
        assert_eq!(requests.len(), 1, "{step} once");
        let signature = requests[0].headers.get("X-Bunq-Client-Signature").unwrap().to_str().unwrap();
        let signature = Signature::try_from(BASE64.decode(signature).unwrap().as_slice()).unwrap();
        let verifying = VerifyingKey::<Sha256>::new(client_key().to_public_key());
        assert!(
            verifying.verify(&requests[0].body, &signature).is_ok(),
            "{step} is signed with the client's key"
        );
    }
    let installation: Value =
        serde_json::from_slice(&requests_to(&server, "/v1/installation").await[0].body).unwrap();
    let sent = installation["client_public_key"].as_str().unwrap();
    assert_eq!(sent, client_key().to_public_key().to_public_key_pem(LineEnding::LF).unwrap());
    let session: Value =
        serde_json::from_slice(&requests_to(&server, "/v1/session-server").await[0].body).unwrap();
    assert_eq!(session["secret"], "test-api-key");
}

#[tokio::test]
async fn a_first_read_pages_back_to_the_first_day_and_gives_the_bookings_oldest_first() {
    let server = bank().await;
    payments(&server).await;
    let bunq = extension(&server, &store());

    let read = bunq.bookings("11", None, day("2026-11-01")).await.unwrap();

    let ids: Vec<&str> = read.bookings.iter().map(|b| b.bank_reference.as_deref().unwrap()).collect();
    assert_eq!(ids, ["3", "4", "5"], "payment 2 is from before the first day, and the paging stops there");
    assert_eq!(read.point.as_deref(), Some("5"));
    let groceries = &read.bookings[1];
    assert_eq!(groceries.amount_cents, -4210);
    assert_eq!(groceries.booked, day("2026-11-27"));
    assert_eq!(groceries.counterparty_name.as_deref(), Some("Shop"));
    assert_eq!(groceries.counterparty_iban.as_deref(), Some("NL20TEST0123456789"));
    assert_eq!(groceries.balance_after_cents, Some(10_000));
    assert_eq!(groceries.kind.as_deref(), Some("IDEAL"));
    assert!(
        requests_to(&server, "/v1/user/7/monetary-account/11/payment").await.len() == 2,
        "page 3 is not read"
    );
}

#[tokio::test]
async fn a_read_after_a_point_gives_only_the_newer_payments() {
    let server = bank().await;
    payments(&server).await;
    let bunq = extension(&server, &store());

    let read = bunq.bookings("11", Some("4"), day("2020-01-01")).await.unwrap();
    assert_eq!(read.bookings.len(), 1);
    assert_eq!(read.point.as_deref(), Some("5"));

    let nothing = bunq.bookings("11", Some("5"), day("2020-01-01")).await.unwrap();
    assert!(nothing.bookings.is_empty());
    assert_eq!(nothing.point.as_deref(), Some("5"), "the point stays when nothing is new");
}

#[tokio::test]
async fn an_answer_whose_signature_does_not_verify_is_not_used() {
    let server = bank().await;
    Mock::given(method("GET"))
        .and(path("/v1/user/7/monetary-account/11/payment"))
        .respond_with(signed_by(stranger_key(), &page(vec![payment(9, "2026-11-28", "-1.00", "Forged")])))
        .with_priority(1)
        .mount(&server)
        .await;
    let bunq = extension(&server, &store());

    let error = bunq.bookings("11", None, day("2026-11-01")).await.unwrap_err();
    assert!(error.0.contains("signature"), "{}", error.0);
}

#[tokio::test]
async fn a_session_bunq_no_longer_accepts_is_opened_again_once() {
    let server = bank().await;
    Mock::given(method("GET"))
        .and(path("/v1/user/7/monetary-account"))
        .respond_with(ResponseTemplate::new(401))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    let bunq = extension(&server, &store());

    assert_eq!(bunq.accounts().await.unwrap().len(), 2);
    assert_eq!(requests_to(&server, "/v1/session-server").await.len(), 2);
    assert_eq!(requests_to(&server, "/v1/installation").await.len(), 1, "the installation is kept");
}

#[tokio::test]
async fn with_no_api_key_nothing_is_sent_and_the_credentials_are_refused() {
    let server = bank().await;
    let store = Arc::new(InMemoryStore::default());
    let bunq = extension(&server, &store);

    assert!(bunq.accounts().await.unwrap_err().is_credentials_refused());
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn an_account_id_that_is_not_a_number_is_refused_before_any_request() {
    let server = bank().await;
    let bunq = extension(&server, &store());
    assert!(bunq.bookings("11/../../x", None, day("2026-11-01")).await.is_err());
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[test]
fn an_address_that_is_not_https_is_refused() {
    let store = Arc::new(InMemoryStore::default());
    let config = BunqConfig { url: "http://api.bunq.com".into(), pause_ms: 0, any_address: false };
    assert!(BunqExtension::new(&config, ExtensionStorage::new(store.clone(), "bunq"), store).is_err());
}

#[test]
fn the_stored_key_round_trips() {
    let pem = client_key().to_pkcs8_pem(LineEnding::LF).unwrap();
    assert_eq!(&RsaPrivateKey::from_pkcs8_pem(&pem).unwrap(), client_key());
    let _: RsaPublicKey = client_key().to_public_key();
}

#[tokio::test]
async fn the_device_names_no_address_unless_any_address_is_set() {
    for any_address in [false, true] {
        let server = bank().await;
        let store = store();
        let config = BunqConfig { url: server.uri(), pause_ms: 0, any_address };
        let bunq =
            BunqExtension::new(&config, ExtensionStorage::new(store.clone(), "bunq"), store.clone()).unwrap();
        bunq.accounts().await.unwrap();
        let device: Value =
            serde_json::from_slice(&requests_to(&server, "/v1/device-server").await[0].body).unwrap();
        assert_eq!(device.get("permitted_ips").is_some(), any_address);
        if any_address {
            assert_eq!(device["permitted_ips"], json!(["*"]));
        }
    }
}
