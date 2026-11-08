use std::net::Ipv4Addr;
use std::path::Path;

use pa_app::config::{Config, Encryption, Environment};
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
            let page = body["messages"][0]["content"].as_str().is_some_and(|c| c.starts_with("Write one page"));
            if page {
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "choices": [{ "message": { "content": "# Boats\n\nYou own a canoe." } }] }))
            } else if body.get("stream").is_some() {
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
    config.notebook.path = dir.path().join("vault").to_string_lossy().to_string();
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
    let audit = call(&app.router, "GET", "/audit", None).await;
    assert!(audit.to_string().contains("I own a canoe."));
    pa_application::port::inbound::Notebook::update(app.services.notebook.as_ref()).await;
    let notebook = call(&app.router, "GET", "/notebook", None).await;
    assert!(notebook["markdown"].as_str().unwrap().contains("You own a canoe."));
    let page = std::fs::read_to_string(dir.path().join("vault/Threads/Boats.md")).unwrap();
    assert!(page.contains("owned-by: personal-assistant"));

    let found = call(&app.router, "POST", "/facts/find", Some(json!({ "request": "the canoe" }))).await;
    assert_eq!(found[0]["statement"], "I own a canoe.");
    let fact_id = found[0]["factId"].clone();
    let erased = call(&app.router, "POST", "/facts/erase", Some(json!({ "factIds": [fact_id] }))).await;
    assert_eq!(erased["erased"][0], fact_id);
    let audit = call(&app.router, "GET", "/audit", None).await;
    assert!(!audit.to_string().contains("I own a canoe."));
    assert!(!dir.path().join("vault/Threads/Boats.md").exists());
}

#[tokio::test]
async fn by_default_the_dev_server_on_any_port_and_the_tailnet_name_may_post_and_another_site_may_not() {
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("origins.db");
    let app = pa_app::compose(&config, &NoVars).unwrap();
    let post_from = |origin: &'static str| {
        let request = Request::builder()
            .method("POST")
            .uri("/sessions")
            .header("origin", origin)
            .header("sec-fetch-site", "cross-site")
            .body(Body::empty())
            .unwrap();
        let router = app.router.clone();
        async move { router.handle(request).await.status().as_u16() }
    };

    for origin in [
        "http://localhost:5173",
        "http://127.0.0.1:4173",
        "http://localhost:3000",
        "https://mac.tail1234.ts.net",
    ] {
        assert_ne!(post_from(origin).await, 403, "{origin}");
    }
    for origin in ["https://evil.example", "http://mac.tail1234.ts.net"] {
        assert_eq!(post_from(origin).await, 403, "{origin}");
    }
}

#[tokio::test]
async fn a_trusted_origin_that_is_not_an_origin_pattern_stops_the_start() {
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("origins.db");
    config.server.trusted_origins = vec!["localhost:5173".into()];

    let refused = pa_app::compose(&config, &NoVars).err().expect("refused");
    assert!(refused.to_string().contains("trusted_origins"));
}

#[tokio::test]
async fn the_composed_server_binds_loopback_with_the_default_host() {
    let host = Config::default().server.host;
    let listener = tokio::net::TcpListener::bind((host, 0)).await.unwrap();
    assert_eq!(listener.local_addr().unwrap().ip(), Ipv4Addr::LOCALHOST);
}

#[tokio::test]
async fn the_users_own_database_is_encrypted_with_a_key_file_and_development_data_stays_plain() {
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("own.db");
    config.database.encryption = Encryption::KeyFile;
    config.database.key_file = dir.path().join("keys/database.key").to_string_lossy().to_string();
    drop(pa_app::compose(&config, &NoVars).unwrap());
    let plain = |path: &Path| std::fs::read(path).unwrap().starts_with(b"SQLite format 3\0");

    assert!(!plain(&config.database.path));
    assert!(dir.path().join("keys/database.key").is_file());

    let mut dev = Config::default();
    dev.database.path = config.database.path.clone();
    let refused = pa_app::compose(&dev, &NoVars).err().expect("refused");
    assert!(format!("{refused:#}").contains("encrypted"));

    dev.database.path = dir.path().join("dev.db");
    drop(pa_app::compose(&dev, &NoVars).unwrap());
    assert!(plain(&dev.database.path));

    config.database.key_file = String::new();
    assert!(format!("{:#}", pa_app::compose(&config, &NoVars).err().unwrap()).contains("key_file"));
}
