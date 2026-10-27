use std::sync::Arc;

use futures_util::StreamExt;
use pa_adapters::inbound::{Inbound, ReplyStreamHub, http};
use pa_application::port::outbound::ReplyStreams;
use pa_application::service::{Ports, Services};
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_domain::model::{MessageId, SessionId};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use topcoat::router::{Body, Router};

struct Api {
    router: Router,
    services: Services,
    streams: Arc<ReplyStreamHub>,
}

fn api() -> Api {
    let fakes = Fakes::new();
    let streams = Arc::new(ReplyStreamHub::default());
    let ports = Ports { streams: streams.clone(), ..fakes.ports() };
    let services = Services::new(ports, Settings::default(), Arc::new(|text: &str| text.len() / 4));
    let router = http::routes(Router::builder())
        .app_context(Inbound { sessions: services.sessions.clone(), streams: streams.clone() })
        .build();
    Api { router, services, streams }
}

impl Api {
    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let request = topcoat::router::request::Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json")
            .body(body.map_or(Body::empty(), |b| Body::from(b.to_string())))
            .unwrap();
        let response = self.router.handle(request).await;
        let status = response.status().as_u16();
        let bytes = topcoat::router::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    async fn send(&self, session_id: Option<&str>, text: &str) -> (u16, Value) {
        let body = json!({
            "sessionId": session_id,
            "clientGroupRef": null,
            "messages": [{ "role": "USER", "messageId": MessageId::mint().to_string(), "authoredAt": "2026-09-24T10:00:00+02:00", "text": text }],
        });
        self.call("POST", "/messages", Some(body)).await
    }
}

#[tokio::test]
async fn a_batch_without_session_opens_one_and_the_session_shows_the_reply() {
    let api = api();
    let (status, receipt) = api.send(None, "hi").await;
    assert_eq!(status, 200);
    let id = receipt["sessionId"].as_str().unwrap().to_string();
    api.services.replies.idle(&SessionId(id.clone())).await;

    let (status, session) = api.call("GET", &format!("/sessions/{id}"), None).await;

    assert_eq!(status, 200);
    let messages = session["messages"].as_array().unwrap();
    assert_eq!(messages[0]["role"], "USER");
    assert_eq!(messages[0]["authoredAt"], "2026-09-24T08:00:00Z");
    assert_eq!(messages[1]["role"], "ASSISTANT");
    assert_eq!(messages[1]["text"], "ok");
    assert_eq!(messages[1]["answers"][0], messages[0]["messageId"]);
    assert_eq!(messages[1]["recalled"], json!([]));
    assert_eq!(receipt["accepted"][0], messages[0]["messageId"]);
}

#[tokio::test]
async fn an_unknown_session_is_a_bad_request_and_not_found() {
    let api = api();
    let (status, problem) = api.send(Some("nope"), "hi").await;
    assert_eq!((status, problem["code"].as_str()), (400, Some("unknown-session")));

    let (status, problem) = api.call("GET", "/sessions/nope", None).await;
    assert_eq!((status, problem["code"].as_str()), (404, Some("session-not-found")));
    let (status, _) = api.call("POST", "/sessions/nope/close", None).await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn a_message_id_that_is_not_a_lowercase_uuid_or_a_time_without_offset_is_a_bad_request() {
    let api = api();
    let message = |id: &str, at: &str| json!({ "messages": [{ "role": "USER", "messageId": id, "authoredAt": at, "text": "x" }] });

    let (status, problem) = api
        .call(
            "POST",
            "/messages",
            Some(message("ABCDEF00-0000-4000-8000-000000000000", "2026-09-24T10:00:00Z")),
        )
        .await;
    assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")));

    let (status, problem) = api
        .call("POST", "/messages", Some(message(&MessageId::mint().to_string(), "2026-09-24T10:00:00")))
        .await;
    assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-authored-at")));
}

#[tokio::test]
async fn an_onboarding_session_opens_with_the_opening_message_and_a_closed_session_takes_no_new_messages() {
    let api = api();
    let (status, session) = api.call("POST", "/sessions", Some(json!({ "onboarding": true }))).await;
    assert_eq!(status, 200);
    assert_eq!(session["messages"][0]["role"], "ASSISTANT");
    let id = session["sessionId"].as_str().unwrap().to_string();

    let (status, closed) = api.call("POST", &format!("/sessions/{id}/close"), None).await;
    assert_eq!(status, 200);
    assert!(closed["closedAt"].is_string());

    let (status, problem) = api.send(Some(&id), "hi").await;
    assert_eq!((status, problem["code"].as_str()), (400, Some("session-closed")));
}

#[tokio::test]
async fn the_session_list_the_notebook_and_the_audit_export_answer_with_their_wire_types() {
    let api = api();
    let (_, receipt) = api.send(None, "hi").await;
    let id = receipt["sessionId"].as_str().unwrap().to_string();
    api.services.replies.idle(&SessionId(id.clone())).await;

    let (_, list) = api.call("GET", "/sessions", None).await;
    assert_eq!(
        list,
        json!([{ "sessionId": id, "openedAt": "2026-09-24T08:00:00Z", "closedAt": null, "thread": null, "title": null }])
    );
    let (_, notebook) = api.call("GET", "/notebook", None).await;
    assert!(notebook["markdown"].as_str().unwrap().starts_with("# Session log"));
    let (_, audit) = api.call("GET", "/audit", None).await;
    assert_eq!(audit["pages"][0]["path"], "Index.md");
}

async fn serve(api: &Api) -> std::net::SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = api.router.clone();
    tokio::spawn(async move { topcoat::serve(listener, router).await });
    address
}

#[tokio::test]
async fn a_client_that_connects_mid_reply_gets_the_reply_so_far_then_the_rest_over_the_websocket() {
    let api = api();
    let address = serve(&api).await;
    let session = SessionId("s1".into());
    let answers = [MessageId::mint()];
    api.streams.delta(&session, &answers, "Hel", Default::default());

    let (mut socket, _) =
        tokio_tungstenite::connect_async(format!("ws://{address}/sessions/s1/stream")).await.unwrap();
    api.streams.delta(&session, &answers, "lo", Default::default());

    let next = |message: tokio_tungstenite::tungstenite::Message| -> Value {
        serde_json::from_str(message.to_text().unwrap()).unwrap()
    };
    let snapshot = next(socket.next().await.unwrap().unwrap());
    assert_eq!((snapshot["kind"].as_str(), snapshot["text"].as_str()), (Some("SNAPSHOT"), Some("Hel")));
    let delta = next(socket.next().await.unwrap().unwrap());
    assert_eq!((delta["kind"].as_str(), delta["text"].as_str()), (Some("DELTA"), Some("lo")));
    socket.close(None).await.unwrap();
}

#[tokio::test]
async fn a_page_from_another_origin_cannot_open_the_stream() {
    let api = api();
    let address = serve(&api).await;
    let mut request = format!("ws://{address}/sessions/s1/stream").into_client_request().unwrap();
    request.headers_mut().insert("origin", "https://evil.example".parse().unwrap());

    let refused = tokio_tungstenite::connect_async(request).await;

    let Err(tokio_tungstenite::tungstenite::Error::Http(response)) = refused else {
        panic!("the handshake was accepted")
    };
    assert_eq!(response.status().as_u16(), 403);
}
