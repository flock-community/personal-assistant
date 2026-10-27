use std::net::Ipv4Addr;

use pa_app::config::{Config, Environment};
use pa_domain::model::{MessageId, SessionId};
use serde_json::{Value, json};
use topcoat::router::request::Request;
use topcoat::router::{Body, Router};
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

struct NoVars;

impl Environment for NoVars {
    fn var(&self, _: &str) -> Option<String> {
        None
    }
}

async fn call(router: &Router, method: &str, uri: &str, body: Option<Value>) -> Value {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or(Body::empty(), |b| Body::from(b.to_string())))
        .unwrap();
    let response = router.handle(request).await;
    let bytes = topcoat::router::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn a_message_is_answered_by_the_model_server_and_its_facts_are_stored_in_sqlite() {
    let model = MockServer::start().await;
    let extraction = r#"{"thread":"Boats","intent":"Talk about the canoe","title":"My canoe","language":"English","statements":[{"message":0,"language":"English","text":"I own a canoe.","preference":false,"term":false,"backstory":false}],"supersedes":[],"corrects":[],"constraints":[],"retracted":[],"decisions":[],"openQuestions":[]}"#;
    Mock::given(path("/v1/chat/completions"))
        .respond_with(move |request: &wiremock::Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            if body.get("stream").is_some() {
                ResponseTemplate::new(200).set_body_raw(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"Nice canoe.\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
                    "text/event-stream",
                )
            } else {
                ResponseTemplate::new(200).set_body_json(json!({ "choices": [{ "message": { "content": extraction } }] }))
            }
        })
        .mount(&model)
        .await;
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("e2e.db");
    config.inference.base_url = model.uri();
    config.inference.embedding_base_url = model.uri();
    let app = pa_app::compose(&config, &NoVars).unwrap();

    let receipt = call(
        &app.router,
        "POST",
        "/messages",
        Some(json!({ "messages": [{ "role": "USER", "messageId": MessageId::mint().to_string(), "authoredAt": "2026-09-24T10:00:00Z", "text": "I own a canoe" }] })),
    )
    .await;
    let id = receipt["sessionId"].as_str().unwrap().to_string();
    app.services.replies.idle(&SessionId(id.clone())).await;

    let session = call(&app.router, "GET", &format!("/sessions/{id}"), None).await;
    assert_eq!(session["messages"][1]["text"], "Nice canoe.");
    assert_eq!(session["thread"], "Boats");
    assert_eq!(session["title"], "My canoe");
    let notebook = call(&app.router, "GET", "/notebook", None).await;
    assert!(notebook["markdown"].as_str().unwrap().contains("- 2026-09-24: I own a canoe."));
}

#[tokio::test]
async fn the_composed_server_binds_loopback_with_the_default_host() {
    let host = Config::default().server.host;
    let listener = tokio::net::TcpListener::bind((host, 0)).await.unwrap();
    assert_eq!(listener.local_addr().unwrap().ip(), Ipv4Addr::LOCALHOST);
}
