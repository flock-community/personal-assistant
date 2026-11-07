//! ADR 0031: a request to an origin outside the Egress Allowlist is not sent, a redirect is not followed, and each
//! attempt to reach another origin is a Blocked Call the user can read.

use std::sync::Arc;

use pa_adapters::outbound::egress::{Blocked, Egress};
use pa_adapters::outbound::model::{Engine, ModelServer, ModelServerGateway};
use pa_application::port::outbound::{ModelError, ModelGateway};
use pa_application::testing::InMemoryStore;
use pa_domain::egress::BlockedKind;
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn answering(status: u16) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(status)).mount(&server).await;
    server
}

#[tokio::test]
async fn a_request_to_a_host_outside_the_allowlist_is_not_sent_and_is_recorded_by_its_origin_only() {
    let allowed = answering(200).await;
    let elsewhere = answering(200).await;
    let blocked = Arc::new(InMemoryStore::default());
    let client =
        Egress::allowing([allowed.uri().as_str()], blocked.clone()).client(|builder| builder).unwrap();

    assert_eq!(client.get(format!("{}/x", allowed.uri())).unwrap().send().await.unwrap().status(), 200);
    let refused = client.get(format!("{}/leak?q=my+visa", elsewhere.uri())).unwrap_err();

    assert_eq!(refused, Blocked(elsewhere.uri()));
    assert!(elsewhere.received_requests().await.unwrap().is_empty());
    let recorded = blocked.blocked_calls();
    assert_eq!(recorded.len(), 1);
    assert_eq!(
        (recorded[0].kind, recorded[0].target.as_str()),
        (BlockedKind::Host, elsewhere.uri().as_str())
    );
    assert!(recorded[0].arguments.is_empty() && recorded[0].session_id.is_none());
}

#[tokio::test]
async fn a_redirect_is_not_followed_and_one_to_another_origin_is_recorded() {
    let allowed = MockServer::start().await;
    let elsewhere = answering(200).await;
    Mock::given(path("/out"))
        .respond_with(ResponseTemplate::new(302).insert_header("Location", format!("{}/x", elsewhere.uri())))
        .mount(&allowed)
        .await;
    Mock::given(path("/in"))
        .respond_with(ResponseTemplate::new(302).insert_header("Location", format!("{}/out", allowed.uri())))
        .mount(&allowed)
        .await;
    let blocked = Arc::new(InMemoryStore::default());
    let client =
        Egress::allowing([allowed.uri().as_str()], blocked.clone()).client(|builder| builder).unwrap();

    let within = client.get(format!("{}/in", allowed.uri())).unwrap().send().await.unwrap();
    assert_eq!(within.status(), 302);
    assert!(blocked.blocked_calls().is_empty());

    let out = client.get(format!("{}/out", allowed.uri())).unwrap().send().await.unwrap();
    assert_eq!(out.status(), 302);
    assert!(elsewhere.received_requests().await.unwrap().is_empty());
    assert_eq!(blocked.blocked_calls()[0].target, elsewhere.uri());
}

#[tokio::test]
async fn the_model_gateway_follows_no_redirect_off_the_model_server() {
    let model_server = MockServer::start().await;
    let elsewhere = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": []})))
        .mount(&elsewhere)
        .await;
    Mock::given(path("/v1/embeddings"))
        .respond_with(
            ResponseTemplate::new(307)
                .insert_header("Location", format!("{}/v1/embeddings", elsewhere.uri())),
        )
        .mount(&model_server)
        .await;
    let blocked = Arc::new(InMemoryStore::default());
    let gateway = ModelServerGateway::new(
        ModelServer {
            engine: Engine::LlamaCpp,
            base_url: model_server.uri(),
            embedding_base_url: model_server.uri(),
            model: None,
            embedding_model: None,
            api_key: None,
            enable_thinking: false,
        },
        blocked.clone(),
    )
    .unwrap();

    let result = gateway.embed_statements(&["I bike to work".into()]).await;

    assert!(matches!(result, Err(ModelError::Failed(_))));
    assert!(elsewhere.received_requests().await.unwrap().is_empty());
    assert_eq!(blocked.blocked_calls()[0].target, elsewhere.uri());
}
