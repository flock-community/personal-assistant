//! The port of SupersedeCandidateKnownFactsTest (PER-75): Extraction can supersede only a known Fact. An older Fact
//! from outside the Session is neither shown nor a Fact of part 5, so it reaches the known Facts only through Recall.
//! Without an embedding server, Recall's vector search fails and the keyword search over the real SQLite full-text
//! index decides: whether the batch shares a word, not a stopword, with the older Fact.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Utc};
use pa_adapters::outbound::persistence::SqliteStore;
use pa_app::config::{Config, Environment};
use pa_application::port::outbound::{FactStore, SessionRepository};
use pa_domain::model::{
    Fact, FactId, Message, MessageId, Provenance, Session, SessionId, Subject, UserMessage,
};
use serde_json::{Value, json};
use topcoat::router::Body;
use topcoat::router::request::Request;
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

const NO_FACTS: &str = r#"{"thread":"","intent":"","statements":[],"supersedes":[],"corrects":[]}"#;

struct NoVars;

impl Environment for NoVars {
    fn var(&self, _: &str) -> Option<String> {
        None
    }
}

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

/// The known Facts of the Extraction instruction, after storing `older` outside the Session and sending `batch`
/// after `earlier` turns.
async fn known_facts(older: &str, earlier: &[&str], batch: &str) -> String {
    let model = MockServer::start().await;
    let extractions = Arc::new(Mutex::new(Vec::<Value>::new()));
    let seen = extractions.clone();
    Mock::given(path("/v1/chat/completions"))
        .respond_with(move |request: &wiremock::Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            if body.get("response_format").is_some() {
                seen.lock().unwrap().push(body);
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "choices": [{ "message": { "content": NO_FACTS } }] }))
            } else {
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "choices": [{ "message": { "content": "stub reply" } }] }))
            }
        })
        .mount(&model)
        .await;
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("known-facts.db");
    config.inference.base_url = model.uri();
    config.inference.embedding_base_url = model.uri();

    let store = SqliteStore::open(&config.database.path).unwrap();
    FactStore::save(
        &store,
        &Fact {
            id: FactId::mint(),
            statement: older.into(),
            subject: Subject::User,
            provenance: Provenance::Asserted,
            valid_from: at("2026-01-01T08:00:00Z"),
            valid_to: None,
            thread_id: None,
            message_id: MessageId::mint(),
            embedding: None,
            part: None,
            linked_to: None,
        },
    )
    .unwrap();
    let id = store.open(&Session::new(SessionId::mint(), at("2026-09-20T08:00:00Z"), None)).unwrap();
    for (index, text) in earlier.iter().enumerate() {
        let authored = at("2026-09-20T08:00:00Z") + Duration::minutes(index as i64);
        store.append(&id, &[Message::User(UserMessage::new(MessageId::mint(), authored, *text))]).unwrap();
    }
    drop(store);

    let app = pa_app::compose(&config, &NoVars).unwrap();
    let body = json!({
        "sessionId": id.to_string(),
        "messages": [{ "role": "USER", "messageId": MessageId::mint().to_string(), "authoredAt": "2026-09-20T08:10:00Z", "text": batch }],
    });
    let request = Request::builder()
        .method("POST")
        .uri("/messages")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    assert_eq!(app.router.handle(request).await.status().as_u16(), 200);
    app.services.replies.idle(&id).await;

    let extractions = extractions.lock().unwrap();
    assert_eq!(extractions.len(), 1);
    let messages = extractions[0]["messages"].as_array().unwrap();
    let instruction = messages.last().unwrap()["content"].as_str().unwrap();
    instruction.split_once("Known facts:").expect("the known Facts").1.to_string()
}

#[tokio::test]
async fn no_shared_word_moved_house() {
    let known = known_facts(
        "I live in Utrecht.",
        &["What's a good recipe for pea soup?", "Any tips for a rainy weekend?"],
        "We moved to Leiden last month.",
    )
    .await;
    assert!(!known.contains("I live in Utrecht."), "{known}");
}

#[tokio::test]
async fn shared_word_budget_grocery_budget_raised() {
    let known = known_facts(
        "My weekly grocery budget is about 120 euros.",
        &["What's the capital of Peru?", "Recommend a good thriller novel."],
        "I've raised the grocery budget to 150 a week.",
    )
    .await;
    assert!(known.contains("My weekly grocery budget is about 120 euros."), "{known}");
}

#[tokio::test]
async fn dutch_no_shared_word_verhuisd_naar_leiden() {
    let known = known_facts(
        "Ik woon in Utrecht.",
        &["Wat is een goed recept voor erwtensoep?", "Heb je tips voor een regenachtig weekend?"],
        "We zijn vorige maand naar Leiden verhuisd.",
    )
    .await;
    assert!(!known.contains("Ik woon in Utrecht."), "{known}");
}

#[tokio::test]
async fn dutch_shared_word_boodschappenbudget() {
    let known = known_facts(
        "Mijn wekelijkse boodschappenbudget is ongeveer 120 euro.",
        &["Wat is de hoofdstad van Peru?", "Raad een goede thriller aan."],
        "Ik heb het boodschappenbudget verhoogd naar 150 per week.",
    )
    .await;
    assert!(known.contains("Mijn wekelijkse boodschappenbudget is ongeveer 120 euro."), "{known}");
}

#[tokio::test]
async fn shared_word_manager_manager_changed() {
    let known = known_facts(
        "My manager is Pieter Janssen.",
        &["What's a good podcast about history?", "Any board game suggestions?"],
        "My manager now is Fatima Yilmaz.",
    )
    .await;
    assert!(known.contains("My manager is Pieter Janssen."), "{known}");
}
