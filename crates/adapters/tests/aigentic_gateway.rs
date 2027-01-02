//! ADR 0087: the Aigentic gateway takes one run per call, with the agent's own name and secret, at its own origin only.

use pa_adapters::outbound::aigentic::AigenticGateway;
use serde_json::json;
use wiremock::matchers::{basic_auth, body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn answering(response: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(response).mount(&server).await;
    server
}

#[tokio::test]
async fn a_run_is_posted_with_the_agents_name_and_secret_and_its_id_comes_back() {
    let server = MockServer::start().await;
    let run = json!({ "startedAt": "2026-12-21T09:00:00Z" });
    Mock::given(method("POST"))
        .and(path("/gateway/runs"))
        .and(basic_auth("mail-verdict", "agt_secret"))
        .and(body_json(&run))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({ "runId": "r1" })))
        .expect(1)
        .mount(&server)
        .await;

    let gateway = AigenticGateway::new(&format!("{}/", server.uri()), "mail-verdict", "agt_secret").unwrap();

    assert_eq!(gateway.publish(&run).await.unwrap(), "r1");
}

#[tokio::test]
async fn a_refusal_names_the_status_and_neither_the_body_nor_the_secret() {
    let server = answering(ResponseTemplate::new(401).set_body_string("agt_secret is wrong")).await;
    let gateway = AigenticGateway::new(&server.uri(), "a", "agt_secret").unwrap();
    let error = gateway.publish(&json!({})).await.unwrap_err();
    assert_eq!(error.to_string(), "Aigentic platform: HTTP 401");
}

#[tokio::test]
async fn an_answer_without_a_run_id_is_a_failure() {
    let server = answering(ResponseTemplate::new(201).set_body_json(json!({}))).await;
    let gateway = AigenticGateway::new(&server.uri(), "a", "s").unwrap();
    assert!(gateway.publish(&json!({})).await.is_err());
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let elsewhere = answering(ResponseTemplate::new(201).set_body_json(json!({ "runId": "r1" }))).await;
    let server =
        answering(ResponseTemplate::new(307).insert_header("Location", elsewhere.uri().as_str())).await;
    let gateway = AigenticGateway::new(&server.uri(), "a", "s").unwrap();
    assert!(gateway.publish(&json!({})).await.is_err());
    assert!(elsewhere.received_requests().await.unwrap().is_empty());
}

#[test]
fn plain_http_is_taken_on_this_machine_only() {
    for refused in ["http://platform.example", "http://localhost.example", "ftp://localhost", "platform", ""]
    {
        assert!(AigenticGateway::new(refused, "a", "s").is_err(), "{refused}");
    }
    for taken in
        ["https://platform.example", "http://localhost:8080", "http://127.0.0.1:8080", "http://[::1]:8080"]
    {
        assert!(AigenticGateway::new(taken, "a", "s").is_ok(), "{taken}");
    }
}
