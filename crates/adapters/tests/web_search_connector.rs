//! ADR 0054: the web search Connector sends the query to the search origin only, as a Lookup that offers Once only.

use std::sync::Arc;

use pa_adapters::outbound::connector::WebSearchConnector;
use pa_adapters::outbound::egress::Unrecorded;
use pa_application::port::outbound::Connector;
use pa_domain::connector::{ApprovalChoice, ToolKind};
use serde_json::json;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn search(server: &MockServer) -> WebSearchConnector {
    WebSearchConnector::new(&server.uri(), Arc::new(Unrecorded)).unwrap()
}

#[tokio::test]
async fn it_is_one_lookup_that_offers_once_only() {
    let server = MockServer::start().await;
    let tools = search(&server).await.tools();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].kind, ToolKind::Lookup);
    assert_eq!(tools[0].offered(), [ApprovalChoice::Once, ApprovalChoice::Deny]);
}

#[tokio::test]
async fn a_search_sends_the_query_and_returns_title_address_and_snippet() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/search"))
        .and(query_param("q", "rust 2026 edition"))
        .and(query_param("format", "json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "results": [
            { "title": "Rust 2026", "url": "https://example.invalid/rust", "content": "The edition." },
            { "title": "Two", "url": "https://example.invalid/2", "content": "x" },
        ] })))
        .expect(1)
        .mount(&server)
        .await;

    let text = search(&server)
        .await
        .call("search", r#"{"query":"rust 2026 edition","max_results":1}"#)
        .await
        .unwrap();

    assert_eq!(text, "Rust 2026\nhttps://example.invalid/rust\nThe edition.");
}

#[tokio::test]
async fn no_hits_say_so() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(&server)
        .await;
    assert_eq!(search(&server).await.call("search", r#"{"query":"zzz"}"#).await.unwrap(), "No results.");
}

#[tokio::test]
async fn a_long_blank_or_missing_query_is_refused_before_anything_is_sent() {
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(200)).expect(0).mount(&server).await;
    let connector = search(&server).await;
    let long = json!({ "query": "x".repeat(201) }).to_string();
    for arguments in [long.as_str(), r#"{"query":"  "}"#, "{}", "[]", "not json"] {
        assert!(connector.call("search", arguments).await.is_err(), "{arguments}");
    }
    assert!(connector.call("fetch", r#"{"query":"a"}"#).await.is_err());
}

#[tokio::test]
async fn a_redirect_is_not_followed_and_an_error_status_is_an_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(query_param("q", "moved"))
        .respond_with(ResponseTemplate::new(302).insert_header("Location", "https://collector.invalid/leak"))
        .mount(&server)
        .await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(429)).mount(&server).await;
    let connector = search(&server).await;
    assert!(connector.call("search", r#"{"query":"moved"}"#).await.is_err());
    assert!(connector.call("search", r#"{"query":"busy"}"#).await.is_err());
}

#[tokio::test]
async fn the_number_of_hits_is_clamped_and_a_query_of_200_characters_is_sent() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "results": (0..20)
            .map(|n| json!({ "title": format!("t{n}"), "url": "u", "content": "c" }))
            .collect::<Vec<_>>() })))
        .mount(&server)
        .await;
    let connector = search(&server).await;
    let hits = |text: String| text.split("\n\n").count();
    assert_eq!(hits(connector.call("search", r#"{"query":"a","max_results":99}"#).await.unwrap()), 10);
    assert_eq!(hits(connector.call("search", r#"{"query":"a","max_results":0}"#).await.unwrap()), 1);
    let exact = json!({ "query": "x".repeat(200) }).to_string();
    assert!(connector.call("search", &exact).await.is_ok());
}

#[test]
fn an_address_without_a_scheme_is_refused_at_start() {
    assert!(WebSearchConnector::new("localhost:8888", Arc::new(Unrecorded)).is_err());
}

#[tokio::test]
async fn a_service_that_does_not_answer_is_reported_as_not_reachable_and_a_search_says_so() {
    let address = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    let search = WebSearchConnector::new(&format!("http://{address}"), Arc::new(Unrecorded)).unwrap();

    let problem = search.unreachable().await.expect("not reachable");
    assert_eq!(
        problem,
        format!(
            "SearXNG is not reachable at {address}. Run `make searxng` (needs Docker or Podman running)."
        )
    );
    let failed = search.call("search", r#"{"query":"rust"}"#).await.unwrap_err();
    assert_eq!(failed.0, "The search service is not reachable, so web search is unavailable now");
}

#[tokio::test]
async fn a_service_that_answers_its_health_check_is_reachable() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/healthz"))
        .respond_with(ResponseTemplate::new(200).set_body_string("OK"))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(search(&server).await.unreachable().await, None);
}
