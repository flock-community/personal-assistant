use std::collections::HashMap;
use std::sync::Arc;

use chrono::DateTime;
use futures_util::StreamExt;
use pa_adapters::inbound::origin::TrustedOrigins;
use pa_adapters::inbound::{Inbound, ReplyStreamHub, http};
use pa_application::port::outbound::{
    MailAssistStore as _, ReplyStreams, SyncStore as _, TranscriptionError,
};
use pa_application::service::{Ports, Services};
use pa_application::settings::Settings;
use pa_application::testing::{Answer, FakeSpeechServer, Fakes, ScriptedTranscriber};
use pa_contract::Wire;
use pa_contract::endpoint::open_reply_stream::{self, OpenReplyStream};
use pa_contract::wirespec::RawResponse;
use pa_domain::mail::{MailAssistEntry, MailAssistKind};
use pa_domain::matter::{DraftMatter, DraftOption};
use pa_domain::model::{ApprovalId, MessageId, SessionId};
use pa_domain::round::BriefReply;
use pa_domain::tasks::{CONSENT_VERSION, Consent, ExtensionSettings, Kept, RemoteTask};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use topcoat::router::{Body, Router};

struct Api {
    fakes: Fakes,
    router: Router,
    services: Services,
    streams: Arc<ReplyStreamHub>,
}

fn api() -> Api {
    api_on(Fakes::new())
}

fn api_on(fakes: Fakes) -> Api {
    api_with(fakes, Settings::default())
}

fn api_with(fakes: Fakes, settings: Settings) -> Api {
    let streams = Arc::new(ReplyStreamHub::default());
    let ports = Ports { streams: streams.clone(), ..fakes.ports() };
    let fakes = fakes.clone();
    let services = Services::new(ports, settings, Arc::new(|text: &str| text.len() / 4)).unwrap();
    let router = http::routes(Router::builder()).with(Inbound::over(&services, streams.clone())).build();
    Api { fakes, router, services, streams }
}

/// With `PA_WIRE_CAPTURE` set to a file, every exchange is appended to it as a JSON line: the samples of
/// `tests/fixtures/wire` come from `PA_WIRE_CAPTURE=... cargo test -p pa-adapters --test http_api`.
fn capture(method: &str, path: &str, request: Option<&Value>, status: u16, response: &Value) {
    use std::io::Write;
    let Ok(file) = std::env::var("PA_WIRE_CAPTURE") else { return };
    let line =
        json!({ "method": method, "path": path, "request": request, "status": status, "response": response });
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(file).unwrap();
    out.write_all(format!("{line}\n").as_bytes()).unwrap();
}

impl Api {
    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let request = topcoat::router::request::Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json")
            .body(body.as_ref().map_or(Body::empty(), |b| Body::from(b.to_string())))
            .unwrap();
        let response = self.router.handle(request).await;
        let status = response.status().as_u16();
        let bytes = topcoat::router::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let answer = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        capture(method, path, body.as_ref(), status, &answer);
        (status, answer)
    }

    /// The view of the first task Extension in the list `GET /sync` answers.
    async fn sync_view(&self) -> (u16, Value) {
        let (status, list) = self.call("GET", "/sync", None).await;
        (status, list[0].clone())
    }

    async fn send(&self, session_id: Option<&str>, text: &str) -> (u16, Value) {
        let body = json!({
            "sessionId": session_id,
            "clientGroupRef": null,
            "messages": [{ "messageId": MessageId::mint().to_string(), "authoredAt": "2026-09-24T10:00:00+02:00", "text": text }],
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
    assert_eq!(messages[1]["links"], json!([]));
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
    let message =
        |id: &str, at: &str| json!({ "messages": [{ "messageId": id, "authoredAt": at, "text": "x" }] });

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
async fn a_retry_names_the_answer_that_is_not_a_lowercase_uuid() {
    let api = api();
    let answers =
        json!({ "answers": [MessageId::mint().to_string(), "ABCDEF00-0000-4000-8000-000000000000"] });

    let (status, problem) = api.call("POST", "/sessions/s-1/retry", Some(answers)).await;

    assert_eq!(
        (status, problem["code"].as_str(), problem["description"].as_str()),
        (400, Some("invalid-fields"), Some("answers[1]"))
    );
}

#[tokio::test]
async fn cancelling_a_reply_answers_no_content_also_with_nothing_running() {
    assert_eq!(api().call("POST", "/sessions/s-1/cancel", None).await.0, 204);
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
async fn a_body_posted_as_text_plain_is_read_as_json_like_the_react_client_sends_it() {
    let api = api();
    let request = topcoat::router::request::Request::builder()
        .method("POST")
        .uri("/sessions")
        .header("content-type", "text/plain;charset=UTF-8")
        .body(Body::from(json!({ "onboarding": false }).to_string()))
        .unwrap();

    let response = api.router.handle(request).await;

    assert_eq!(response.status().as_u16(), 200);
}

#[tokio::test]
async fn a_body_that_is_not_the_json_a_route_reads_or_is_too_large_answers_a_problem() {
    let api = api();

    let (status, problem) = api.call("POST", "/sessions", Some(json!({ "onboarding": "yes" }))).await;
    assert_eq!((status, problem), (400, json!({ "code": "invalid-fields", "description": "onboarding" })));

    let (status, problem) = api.call("POST", "/sessions", Some(json!([]))).await;
    assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")), "{problem}");

    let request = topcoat::router::request::Request::builder()
        .method("POST")
        .uri("/transcriptions")
        .body(Body::from(vec![0_u8; 64 * 1024 * 1024 + 1]))
        .unwrap();
    let response = api.router.handle(request).await;
    let status = response.status().as_u16();
    let bytes = topcoat::router::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let problem: Value = serde_json::from_slice(&bytes).unwrap_or_default();
    assert_eq!((status, problem["code"].as_str()), (413, Some("too-large")), "{bytes:?}");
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
        json!([{
            "sessionId": id,
            "openedAt": "2026-09-24T08:00:00Z",
            "lastActivityAt": "2026-09-24T10:00:03Z"
        }])
    );
    let (_, notebook) = api.call("GET", "/notebook", None).await;
    assert!(notebook["markdown"].as_str().unwrap().starts_with("# Notebook"));
    assert_eq!(notebook["pages"], json!([]), "the Notebook is off");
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
    let (_, opened) = api.call("POST", "/sessions", Some(json!({ "onboarding": false }))).await;
    let id = opened["sessionId"].as_str().unwrap();
    let session = SessionId(id.into());
    let answers = [MessageId::mint()];
    api.streams.delta(&session, &answers, "Hel", Default::default());

    let (mut socket, _) =
        tokio_tungstenite::connect_async(format!("ws://{address}/sessions/{id}/stream")).await.unwrap();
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
async fn a_client_that_connects_after_its_reply_failed_is_told_so() {
    let api = api();
    let address = serve(&api).await;
    api.fakes.model.reply(Err(pa_application::port::outbound::ModelError::Failed("gone".into())));
    let (_, receipt) = api.send(None, "hi").await;
    let id = receipt["sessionId"].as_str().unwrap().to_string();
    api.services.replies.idle(&SessionId(id.clone())).await;

    let (mut socket, _) =
        tokio_tungstenite::connect_async(format!("ws://{address}/sessions/{id}/stream")).await.unwrap();
    let told = tokio::time::timeout(std::time::Duration::from_secs(5), socket.next()).await;
    let told = told.expect("told at once").unwrap().unwrap();
    let event: Value = serde_json::from_str(told.to_text().unwrap()).unwrap();

    assert_eq!((event["kind"].as_str(), event["failure"].as_str()), (Some("FAILED"), Some("OTHER")));
    assert_eq!(event["answers"], receipt["accepted"]);
    socket.close(None).await.unwrap();
}

#[tokio::test]
async fn the_stream_of_a_session_that_does_not_exist_is_refused_as_the_contract_says() {
    let api = api();
    let address = serve(&api).await;

    let refused = tokio_tungstenite::connect_async(format!("ws://{address}/sessions/nope/stream")).await;

    let Err(tokio_tungstenite::tungstenite::Error::Http(response)) = refused else {
        panic!("the handshake was accepted")
    };
    let raw = RawResponse {
        status_code: response.status().as_u16().into(),
        headers: HashMap::new(),
        body: response.body().clone(),
    };
    let Ok(open_reply_stream::Response::Response404(not_found)) =
        OpenReplyStream::from_raw_response(&Wire, raw)
    else {
        panic!("not the contract's 404")
    };
    assert_eq!(not_found.body.code, "session-not-found");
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

fn trusting(patterns: &[&str]) -> Api {
    let mut api = api();
    let trusted = TrustedOrigins::new(patterns.iter().copied()).unwrap();
    api.router = trusted
        .guard(http::routes(Router::builder()))
        .with(Inbound::over(&api.services, api.streams.clone()))
        .build();
    api
}

async fn status_of(api: &Api, method: &str, headers: &[(&str, &str)]) -> u16 {
    let mut request = topcoat::router::request::Request::builder().method(method).uri("/sessions");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let request = request.header("content-type", "application/json").body(Body::empty()).unwrap();
    api.router.handle(request).await.status().as_u16()
}

#[tokio::test]
async fn a_post_from_an_origin_a_trusted_pattern_matches_passes_and_one_it_does_not_match_is_refused() {
    let api = trusting(&["http://localhost:[*]", "https://*.ts.net"]);
    let from = |origin| [("origin", origin), ("sec-fetch-site", "cross-site")];

    for origin in [
        "http://localhost:5173",
        "http://LOCALHOST:4173",
        "http://localhost",
        "https://phone.tail1234.ts.net",
    ] {
        assert_ne!(status_of(&api, "POST", &from(origin)).await, 403, "{origin}");
    }
    for origin in [
        "https://evil.example",
        "https://ts.net",
        "http://phone.tail1234.ts.net",
        "https://phone.ts.net.evil.example",
        "https://phone.ts.net:8443",
        "http://localhost.evil.example:5173",
        "http://127.0.0.1:5173",
    ] {
        assert_eq!(status_of(&api, "POST", &from(origin)).await, 403, "{origin}");
    }
}

#[tokio::test]
async fn a_listed_port_trusts_only_that_port_and_an_exact_origin_only_itself() {
    let api = trusting(&["http://127.0.0.1:[5173,4173]", "https://assistant.example"]);
    let from = |origin| [("origin", origin), ("sec-fetch-site", "cross-site")];

    for origin in ["http://127.0.0.1:5173", "http://127.0.0.1:4173", "https://assistant.example"] {
        assert_ne!(status_of(&api, "POST", &from(origin)).await, 403, "{origin}");
    }
    for origin in ["http://127.0.0.1:8080", "http://127.0.0.1", "https://assistant.example:444"] {
        assert_eq!(status_of(&api, "POST", &from(origin)).await, 403, "{origin}");
    }
}

#[tokio::test]
async fn the_own_origin_a_safe_method_and_a_client_without_browser_headers_pass_untrusted() {
    let api = trusting(&[]);

    assert_ne!(status_of(&api, "POST", &[("sec-fetch-site", "same-origin")]).await, 403);
    assert_ne!(
        status_of(&api, "POST", &[("origin", "http://pa.local:8080"), ("host", "pa.local:8080")]).await,
        403
    );
    assert_ne!(status_of(&api, "POST", &[]).await, 403);
    assert_ne!(
        status_of(&api, "GET", &[("origin", "https://evil.example"), ("sec-fetch-site", "cross-site")]).await,
        403
    );
    assert_eq!(
        status_of(&api, "POST", &[("origin", "https://evil.example"), ("host", "pa.local:8080")]).await,
        403
    );
    assert_eq!(status_of(&api, "POST", &[("sec-fetch-site", "same-site")]).await, 403);
}

#[tokio::test]
async fn a_page_of_a_trusted_pattern_opens_the_stream_and_another_is_refused() {
    let api = trusting(&["https://*.ts.net"]);
    let address = serve(&api).await;
    let (_, opened) = api.call("POST", "/sessions", Some(json!({ "onboarding": false }))).await;
    let id = opened["sessionId"].as_str().unwrap();
    let handshake = |origin: &str| {
        let mut request = format!("ws://{address}/sessions/{id}/stream").into_client_request().unwrap();
        request.headers_mut().insert("origin", origin.parse().unwrap());
        tokio_tungstenite::connect_async(request)
    };

    let (mut socket, _) = handshake("https://phone.tail1234.ts.net").await.unwrap();
    socket.close(None).await.unwrap();
    let Err(tokio_tungstenite::tungstenite::Error::Http(response)) = handshake("https://evil.example").await
    else {
        panic!("the handshake was accepted")
    };
    assert_eq!(response.status().as_u16(), 403);
}

#[test]
fn a_trusted_origin_that_is_not_an_origin_or_pattern_stops_the_start() {
    for pattern in ["localhost:5173", "http://localhost:[x]", "https://*.ts.net/", "http://localhost:[]", ""]
    {
        assert!(TrustedOrigins::new([pattern]).is_err(), "{pattern}");
    }
}

#[tokio::test]
async fn a_message_sent_in_braindump_reads_back_with_its_mode_and_the_framing_holds_the_braindump_stance() {
    let api = api();
    let body = json!({ "messages": [{ "messageId": MessageId::mint().to_string(), "authoredAt": "2026-09-23T06:00:00Z", "text": "groceries, call mum", "mode": "BRAINDUMP" }] });
    let (_, receipt) = api.call("POST", "/messages", Some(body)).await;
    let id = receipt["sessionId"].as_str().unwrap().to_string();
    api.services.replies.idle(&SessionId(id.clone())).await;

    let (_, session) = api.call("GET", &format!("/sessions/{id}"), None).await;

    assert_eq!(session["messages"][0]["mode"], "BRAINDUMP");
    let context = api.fakes.model.last_context();
    assert!(context.messages.last().unwrap().text().ends_with("\n\ngroceries, call mum"));
    assert!(context.system.contains("**Stance.** You record:"));
}

#[tokio::test]
async fn a_message_without_a_mode_or_in_an_unknown_one_is_stored_in_the_default_never_refused() {
    let api = api();
    for mode in [None, Some("SHOUTING")] {
        let mut message = json!({ "messageId": MessageId::mint().to_string(), "authoredAt": "2026-09-23T06:00:00Z", "text": "hello" });
        if let Some(mode) = mode {
            message["mode"] = json!(mode);
        }
        let (status, receipt) = api.call("POST", "/messages", Some(json!({ "messages": [message] }))).await;
        assert_eq!(status, 200);
        let id = receipt["sessionId"].as_str().unwrap().to_string();
        let (_, session) = api.call("GET", &format!("/sessions/{id}"), None).await;
        assert_eq!(session["messages"][0]["mode"], "SPARRING");
    }
}

mod modes {
    use super::*;

    #[tokio::test]
    async fn get_modes_lists_the_built_in_modes_with_their_defaults_and_put_saves_a_new_one() {
        let api = api();
        let (status, catalog) = api.call("GET", "/modes", None).await;
        assert_eq!(status, 200);
        assert_eq!(catalog["modes"].as_array().unwrap().len(), 6);
        assert_eq!(catalog["sessionDefault"], "SPARRING");
        assert_eq!(catalog["voiceNoteDefault"], "BRAINDUMP");
        assert_eq!(catalog["modes"][3]["id"], "PLAN");
        assert_eq!(catalog["modes"][3]["builtIn"]["command"], "plan");
        let limit = catalog["promptLimit"].as_u64().unwrap();
        assert!((1..2000).contains(&limit), "promptLimit {limit} is the room under the framing cap");

        let mut change = catalog.clone();
        change["modes"].as_array_mut().unwrap().push(json!({
            "id": "c0ffee", "name": "Coach", "symbol": "!", "description": "Cheers you on",
            "command": "coach", "prompt": "You coach.", "retired": false
        }));
        change["sessionDefault"] = json!("c0ffee");
        let (status, saved) = api.call("PUT", "/modes", Some(change)).await;
        assert_eq!(status, 200);
        assert_eq!(saved["modes"][6]["name"], "Coach");
        assert_eq!(saved["modes"][6]["builtIn"], Value::Null);
        assert_eq!(saved["sessionDefault"], "c0ffee");
        assert_eq!(saved["promptLimit"], limit);

        let plain = json!({ "messages": [{ "messageId": MessageId::mint().to_string(), "authoredAt": "2026-09-23T06:00:00Z", "text": "hi" }] });
        let (_, receipt) = api.call("POST", "/messages", Some(plain)).await;
        let id = receipt["sessionId"].as_str().unwrap().to_string();
        api.services.replies.idle(&SessionId(id.clone())).await;
        let (_, session) = api.call("GET", &format!("/sessions/{id}"), None).await;
        assert_eq!(session["messages"][0]["mode"], "c0ffee");
        assert!(api.fakes.model.last_context().system.contains("**Stance.** You coach.\n"));
    }

    #[tokio::test]
    async fn a_refused_catalog_is_400_naming_the_field_and_changes_nothing() {
        let api = api();
        let (_, catalog) = api.call("GET", "/modes", None).await;
        let mut change = catalog.clone();
        change["modes"][2]["command"] = json!("erase");

        let (status, problem) = api.call("PUT", "/modes", Some(change)).await;

        assert_eq!(status, 400);
        assert_eq!(problem["code"], "invalid-fields");
        assert_eq!(problem["description"], "modes[2].command");
        assert_eq!(api.call("GET", "/modes", None).await.1, catalog);
    }

    #[tokio::test]
    async fn a_mode_saved_without_a_description_or_retired_reads_them_as_empty_and_false() {
        let api = api();
        let (_, catalog) = api.call("GET", "/modes", None).await;
        let mut change = catalog.clone();
        change["modes"].as_array_mut().unwrap().push(json!({
            "id": "c0ffee", "name": "Coach", "symbol": "!", "command": "coach", "prompt": "You coach."
        }));

        let (status, saved) = api.call("PUT", "/modes", Some(change)).await;

        assert_eq!(status, 200, "{saved}");
        assert_eq!(
            (&saved["modes"][6]["description"], &saved["modes"][6]["retired"]),
            (&json!(""), &json!(false))
        );
    }
}

mod erase {
    use pa_domain::extraction::{ExtractedStatement, ExtractionReply};

    use super::*;

    #[tokio::test]
    async fn the_find_step_shows_the_facts_without_erasing_and_the_confirmed_ones_are_erased() {
        let api = api();
        api.fakes.model.extraction(Ok(ExtractionReply {
            thread: "Family".into(),
            statements: vec![
                ExtractedStatement::new(0, "Mary lives in Lisbon."),
                ExtractedStatement::new(0, "I bike to work."),
            ],
            ..ExtractionReply::default()
        }));
        let (_, receipt) = api.send(None, "Mary moved to Lisbon, I bike").await;
        api.services.replies.idle(&SessionId(receipt["sessionId"].as_str().unwrap().into())).await;

        let (status, found) =
            api.call("POST", "/facts/find", Some(json!({ "request": "what I said about Mary" }))).await;

        assert_eq!(status, 200);
        let found = found.as_array().unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["statement"], "Mary lives in Lisbon.");
        assert_eq!(found[0]["provenance"], "ASSERTED");
        assert_eq!(found[0]["validTo"], Value::Null);
        assert_eq!(api.fakes.store.facts().len(), 2);

        let id = found[0]["factId"].as_str().unwrap().to_string();
        let (status, erased) = api.call("POST", "/facts/erase", Some(json!({ "factIds": [id] }))).await;

        assert_eq!((status, erased), (200, json!({ "erased": [id] })));
        let left: Vec<String> = api.fakes.store.facts().into_iter().map(|f| f.statement).collect();
        assert_eq!(left, ["I bike to work."]);
        let (_, found) = api.call("POST", "/facts/find", Some(json!({ "request": "Mary" }))).await;
        assert_eq!(found, json!([]));
    }

    #[tokio::test]
    async fn an_id_that_is_not_a_uuid_is_a_bad_request_and_one_of_no_fact_is_not_erased() {
        let api = api();
        let (status, problem) = api.call("POST", "/facts/erase", Some(json!({ "factIds": ["nope"] }))).await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")));
        assert_eq!(problem["description"], "factIds[0]");

        let unknown = MessageId::mint().to_string();
        let (status, erased) = api.call("POST", "/facts/erase", Some(json!({ "factIds": [unknown] }))).await;
        assert_eq!((status, erased), (200, json!({ "erased": [] })));
    }

    #[tokio::test]
    async fn erase_everything_erases_nothing_without_the_typed_word_and_everything_with_it() {
        let api = api();
        api.fakes.model.extraction(Ok(ExtractionReply {
            thread: "Family".into(),
            statements: vec![ExtractedStatement::new(0, "Mary lives in Lisbon.")],
            ..ExtractionReply::default()
        }));
        let (_, receipt) = api.send(None, "Mary moved to Lisbon").await;
        api.services.replies.idle(&SessionId(receipt["sessionId"].as_str().unwrap().into())).await;

        let (status, problem) =
            api.call("POST", "/personal-data/erase", Some(json!({ "confirmation": "erase" }))).await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("not-confirmed")));
        assert_eq!(api.fakes.store.facts().len(), 1);

        let (status, erased) = api
            .call(
                "POST",
                "/personal-data/erase",
                Some(json!({ "confirmation": "ERASE", "vaultNotes": true })),
            )
            .await;
        assert_eq!(
            (status, erased),
            (
                200,
                json!({
                    "sessions": 1, "messages": 2, "facts": 1, "relations": 0, "disclosures": 0, "notebookFiles": 0,
                    "vaultNotes": 0, "vaultNotesKept": 0
                })
            )
        );
        assert!(api.fakes.store.facts().is_empty());
        let (_, sessions) = api.call("GET", "/sessions", None).await;
        assert_eq!(sessions, json!([]));
    }
}

mod relations {
    use pa_domain::extraction::{ExtractedStatement, ExtractionReply};

    use super::*;

    fn about(name: &str, same_as: &str, statement: &str) -> ExtractedStatement {
        ExtractedStatement {
            about: name.into(),
            same_as: same_as.into(),
            ..ExtractedStatement::new(0, statement)
        }
    }

    /// Al plays chess, Alice lives in Lisbon, and "Al is Alice." links them.
    async fn linked(api: &Api) -> Value {
        api.fakes.model.extraction(Ok(ExtractionReply {
            thread: "Family".into(),
            statements: vec![
                about("Al", "", "Al plays chess."),
                about("Alice", "", "Alice lives in Lisbon."),
                about("Al", "Alice", "Al is Alice."),
            ],
            ..ExtractionReply::default()
        }));
        let (_, receipt) = api.send(None, "Al plays chess, Alice lives in Lisbon, Al is Alice").await;
        api.services.replies.idle(&SessionId(receipt["sessionId"].as_str().unwrap().into())).await;
        let (status, listed) = api.call("GET", "/relations", None).await;
        assert_eq!(status, 200);
        listed
    }

    #[tokio::test]
    async fn the_list_names_each_relation_with_its_fact_count_and_links() {
        let api = api();
        let listed = linked(&api).await;

        assert_eq!(listed.as_array().unwrap().len(), 2);
        let (al, alice) = (&listed[0], &listed[1]);
        assert_eq!((al["name"].as_str(), al["facts"].as_u64()), (Some("Al"), Some(1)));
        assert_eq!(alice["name"], "Alice");
        assert_eq!(al["links"][0]["statement"], "Al is Alice.");
        assert_eq!(al["links"][0]["relationId"], alice["relationId"]);
        assert_eq!(alice["links"][0]["name"], "Al");
        assert_eq!(alice["links"][0]["factId"], al["links"][0]["factId"]);
    }

    #[tokio::test]
    async fn erase_of_a_relation_destroys_exactly_what_the_confirmation_listed() {
        let api = api();
        let listed = linked(&api).await;
        let alice = listed[1]["relationId"].as_str().unwrap().to_string();

        let (status, held) = api.call("GET", &format!("/relations/{alice}/facts"), None).await;
        assert_eq!(status, 200);
        let statements: Vec<&str> =
            held.as_array().unwrap().iter().map(|f| f["statement"].as_str().unwrap()).collect();
        assert_eq!(statements, ["Alice lives in Lisbon.", "Al is Alice."]);
        let ids: Vec<Value> = held.as_array().unwrap().iter().map(|f| f["factId"].clone()).collect();

        let (status, problem) = api
            .call("POST", &format!("/relations/{alice}/erase"), Some(json!({ "factIds": [ids[0]] })))
            .await;
        assert_eq!((status, problem["code"].as_str()), (409, Some("relation-changed")));
        assert_eq!(api.fakes.store.facts().len(), 3);

        let (status, erased) =
            api.call("POST", &format!("/relations/{alice}/erase"), Some(json!({ "factIds": ids }))).await;
        assert_eq!((status, erased), (200, json!({ "erased": ids })));
        let left: Vec<String> = api.fakes.store.facts().into_iter().map(|f| f.statement).collect();
        assert_eq!(left, ["Al plays chess."]);
        let (_, listed) = api.call("GET", "/relations", None).await;
        assert_eq!(listed.as_array().unwrap().len(), 1);
        assert_eq!(listed[0]["links"], json!([]));
    }

    #[tokio::test]
    async fn an_unknown_relation_is_not_found() {
        let api = api();
        let unknown = MessageId::mint().to_string();
        for (method, path, body) in [
            ("GET", format!("/relations/{unknown}/facts"), None),
            ("POST", format!("/relations/{unknown}/erase"), Some(json!({ "factIds": [] }))),
            ("PUT", format!("/relations/{unknown}/name"), Some(json!({ "name": "Bob" }))),
            ("GET", "/relations/nope/facts".to_string(), None),
        ] {
            let (status, problem) = api.call(method, &path, body).await;
            assert_eq!(
                (status, problem["code"].as_str()),
                (404, Some("relation-not-found")),
                "{method} {path}"
            );
        }
    }

    #[tokio::test]
    async fn a_rename_keeps_the_facts_and_refuses_a_blank_name_or_the_name_of_another_relation() {
        let api = api();
        let listed = linked(&api).await;
        let al = listed[0]["relationId"].as_str().unwrap().to_string();
        let path = format!("/relations/{al}/name");

        let (status, problem) = api.call("PUT", &path, Some(json!({ "name": "alice" }))).await;
        assert_eq!((status, problem["code"].as_str()), (409, Some("name-taken")));
        let (status, problem) = api.call("PUT", &path, Some(json!({ "name": "  " }))).await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")));

        let (status, renamed) = api.call("PUT", &path, Some(json!({ "name": "Albert" }))).await;
        assert_eq!((status, renamed), (200, json!({ "relationId": al, "name": "Albert" })));
        let (_, listed) = api.call("GET", "/relations", None).await;
        assert_eq!((listed[0]["name"].as_str(), listed[0]["facts"].as_u64()), (Some("Albert"), Some(1)));
    }

    #[tokio::test]
    async fn an_address_is_added_in_lower_case_refused_for_another_relation_or_a_bad_shape_and_removed() {
        let api = api();
        let listed = linked(&api).await;
        let (al, alice) =
            (listed[0]["relationId"].as_str().unwrap(), listed[1]["relationId"].as_str().unwrap());
        assert_eq!(
            (listed[0]["addresses"].clone(), listed[0]["mailQuery"].clone()),
            (json!([]), Value::Null)
        );

        let (status, added) =
            api.call("PUT", &format!("/relations/{al}/addresses/Al%40Example.com"), None).await;
        assert_eq!(status, 200, "{added}");
        assert_eq!(
            (added["name"].as_str(), added["addresses"].clone()),
            (Some("Al"), json!(["al@example.com"]))
        );
        assert_eq!(added["mailQuery"], Value::Null, "Gmail is not connected");

        let (status, problem) =
            api.call("PUT", &format!("/relations/{alice}/addresses/al%40example.com"), None).await;
        assert_eq!((status, problem["code"].as_str()), (409, Some("address-taken")));
        assert!(problem["description"].as_str().unwrap().starts_with("Al has this address"));
        let (status, problem) =
            api.call("PUT", &format!("/relations/{alice}/addresses/a%20OR%20from%3Ax%40y.nl"), None).await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-address")));

        let (status, removed) =
            api.call("DELETE", &format!("/relations/{al}/addresses/al%40example.com"), None).await;
        assert_eq!((status, removed["addresses"].clone()), (200, json!([])));
        let (status, problem) =
            api.call("DELETE", &format!("/relations/{al}/addresses/al%40example.com"), None).await;
        assert_eq!((status, problem["code"].as_str()), (404, Some("address-not-held")));
        let unknown = MessageId::mint().to_string();
        let (_, problem) =
            api.call("DELETE", &format!("/relations/{unknown}/addresses/x%40y.nl"), None).await;
        assert_eq!(problem["code"], "relation-not-found");
        let unknown = MessageId::mint().to_string();
        let (status, _) = api.call("PUT", &format!("/relations/{unknown}/addresses/x%40y.nl"), None).await;
        assert_eq!(status, 404);
    }

    #[tokio::test]
    async fn with_gmail_a_relation_with_an_address_gives_the_search_for_its_mail() {
        let api = api_on(Fakes::new().with_gmail());
        let listed = linked(&api).await;
        let al = listed[0]["relationId"].as_str().unwrap();

        api.call("PUT", &format!("/relations/{al}/addresses/al%40example.com"), None).await;

        let (_, listed) = api.call("GET", "/relations", None).await;
        let query = "from:al@example.com OR to:al@example.com";
        assert_eq!(
            (listed[0]["mailQuery"].as_str(), listed[1]["mailQuery"].as_str()),
            (Some(query), Some(query))
        );
    }
}

mod tasks {
    use super::*;

    async fn post(api: &Api, path: &str, body: Value, id: &str) -> String {
        let (status, created) = api.call("POST", path, Some(body)).await;
        assert_eq!(status, 200, "{created}");
        created[id].as_str().unwrap().into()
    }

    async fn project(api: &Api, title: &str) -> String {
        post(api, "/projects", json!({ "title": title, "description": "" }), "projectId").await
    }

    async fn task(api: &Api, title: &str, project: Option<&str>) -> String {
        post(api, "/tasks", json!({ "title": title, "description": "", "projectId": project }), "taskId")
            .await
    }

    fn titles(listed: &Value) -> Vec<&str> {
        listed.as_array().unwrap().iter().map(|item| item["title"].as_str().unwrap()).collect()
    }

    #[tokio::test]
    async fn projects_and_the_global_rank_of_tasks_are_listed_in_the_order_the_user_moves_them_to() {
        let api = api();
        let work = project(&api, "Work").await;
        let home = project(&api, "Home").await;
        let report = task(&api, "Report", Some(&work)).await;
        task(&api, "Dishes", Some(&home)).await;
        let (status, loose) = api.call("POST", "/tasks", Some(json!({ "title": "Call mum" }))).await;
        assert_eq!((status, &loose["projectId"]), (200, &Value::Null));

        let (status, moved) =
            api.call("PUT", &format!("/projects/{home}/position"), Some(json!({ "position": 0 }))).await;
        assert_eq!((status, titles(&moved)), (200, vec!["Home", "Work"]));
        let (status, moved) =
            api.call("PUT", &format!("/tasks/{report}/position"), Some(json!({ "position": 2 }))).await;
        assert_eq!((status, titles(&moved)), (200, vec!["Dishes", "Call mum", "Report"]));
        let (_, listed) = api.call("GET", "/tasks", None).await;
        assert_eq!(titles(&listed), ["Dishes", "Call mum", "Report"]);
        assert_eq!(
            listed[2],
            json!({
                "taskId": report,
                "projectId": work,
                "title": "Report",
                "description": "",
                "done": false,
                "pending": false,
                "deleting": false,
            })
        );
        let (_, listed) = api.call("GET", "/projects", None).await;
        assert_eq!(titles(&listed), ["Home", "Work"]);
    }

    #[tokio::test]
    async fn a_task_is_put_in_a_project_moved_to_another_and_taken_out_keeping_its_rank() {
        let api = api();
        let (work, home) = (project(&api, "Work").await, project(&api, "Home").await);
        let loose = task(&api, "Loose", None).await;
        task(&api, "Dishes", Some(&home)).await;
        let path = format!("/tasks/{loose}/project");

        let (status, assigned) = api.call("PUT", &path, Some(json!({ "projectId": work }))).await;
        assert_eq!((status, &assigned["projectId"]), (200, &json!(work)));
        let (_, moved) = api.call("PUT", &path, Some(json!({ "projectId": home }))).await;
        assert_eq!(moved["projectId"], json!(home));
        let (status, unassigned) = api.call("PUT", &path, Some(json!({ "projectId": null }))).await;
        assert_eq!((status, &unassigned["projectId"]), (200, &Value::Null));

        let (_, listed) = api.call("GET", "/tasks", None).await;
        assert_eq!(titles(&listed), ["Loose", "Dishes"]);
    }

    #[tokio::test]
    async fn a_blank_title_is_refused_and_an_unknown_project_or_task_is_not_found() {
        let api = api();
        let (status, problem) = api.call("POST", "/projects", Some(json!({ "title": " " }))).await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")));
        let (status, problem) = api.call("POST", "/tasks", Some(json!({ "title": " " }))).await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")));
        let known = task(&api, "Known", None).await;
        let unknown = MessageId::mint().to_string();
        for (method, path, body, code) in [
            (
                "POST",
                "/tasks".to_string(),
                json!({ "title": "x", "projectId": unknown }),
                "project-not-found",
            ),
            ("POST", "/tasks".to_string(), json!({ "title": "x", "projectId": "nope" }), "project-not-found"),
            ("PUT", format!("/projects/{unknown}/position"), json!({ "position": 0 }), "project-not-found"),
            ("PUT", format!("/tasks/{unknown}/position"), json!({ "position": 0 }), "task-not-found"),
            ("PUT", format!("/tasks/{unknown}/project"), json!({ "projectId": null }), "task-not-found"),
            ("PUT", format!("/tasks/{known}/project"), json!({ "projectId": unknown }), "project-not-found"),
            ("GET", format!("/projects/{unknown}/tasks"), Value::Null, ""),
            ("PUT", format!("/projects/{unknown}"), json!({ "title": "x" }), "project-not-found"),
            ("DELETE", format!("/projects/{unknown}"), Value::Null, "project-not-found"),
            ("PUT", format!("/tasks/{unknown}"), json!({ "title": "x" }), "task-not-found"),
            ("DELETE", format!("/tasks/{unknown}"), Value::Null, "task-not-found"),
            ("PUT", format!("/tasks/{unknown}/done"), json!({ "done": true }), "task-not-found"),
        ] {
            let (status, problem) = api.call(method, &path, Some(body).filter(|b| !b.is_null())).await;
            assert_eq!(status, 404, "{method} {path}");
            if !code.is_empty() {
                assert_eq!(problem["code"].as_str(), Some(code), "{method} {path}");
            }
        }
        let (_, listed) = api.call("GET", "/tasks", None).await;
        assert_eq!(titles(&listed), ["Known"]);
    }

    #[tokio::test]
    async fn projects_and_tasks_are_edited_and_deleted_and_a_deleted_projects_tasks_stay_in_none() {
        let api = api();
        let (work, home) = (project(&api, "Work").await, project(&api, "Home").await);
        let report = task(&api, "Report", Some(&work)).await;
        let dishes = task(&api, "Dishes", Some(&home)).await;

        let (status, edited) = api
            .call(
                "PUT",
                &format!("/projects/{work}"),
                Some(json!({ "title": " Job ", "description": "pays" })),
            )
            .await;
        assert_eq!(
            (status, edited),
            (200, json!({ "projectId": work, "title": "Job", "description": "pays", "archived": false }))
        );
        let (status, edited) = api
            .call(
                "PUT",
                &format!("/tasks/{report}"),
                Some(json!({ "title": "Q3 report", "description": "" })),
            )
            .await;
        assert_eq!(
            (status, &edited["title"], &edited["projectId"]),
            (200, &json!("Q3 report"), &json!(work))
        );
        let (status, problem) =
            api.call("PUT", &format!("/tasks/{report}"), Some(json!({ "title": " " }))).await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")));

        let (status, deleted) = api.call("DELETE", &format!("/projects/{work}"), None).await;
        assert_eq!((status, &deleted["title"]), (200, &json!("Job")));
        let (status, deleted) = api.call("DELETE", &format!("/tasks/{dishes}"), None).await;
        assert_eq!((status, &deleted["title"]), (200, &json!("Dishes")));

        let (_, listed) = api.call("GET", "/projects", None).await;
        assert_eq!(titles(&listed), ["Home"]);
        let (_, listed) = api.call("GET", "/tasks", None).await;
        assert_eq!(
            listed,
            json!([{
                "taskId": report,
                "title": "Q3 report",
                "description": "",
                "done": false,
                "pending": false,
                "deleting": false,
            }])
        );
    }

    #[tokio::test]
    async fn a_task_has_a_due_day_set_on_create_and_edit_and_a_malformed_day_is_refused() {
        let api = api();
        let (status, created) =
            api.call("POST", "/tasks", Some(json!({ "title": "Rent", "due": "2026-11-20" }))).await;
        assert_eq!((status, &created["due"]), (200, &json!("2026-11-20")));
        let rent = created["taskId"].as_str().unwrap();
        let path = format!("/tasks/{rent}");

        let (status, edited) =
            api.call("PUT", &path, Some(json!({ "title": "Rent", "due": "2026-12-01" }))).await;
        assert_eq!((status, &edited["due"]), (200, &json!("2026-12-01")));
        let (_, cleared) = api.call("PUT", &path, Some(json!({ "title": "Rent", "due": null }))).await;
        assert_eq!(cleared["due"], Value::Null);
        for due in ["2026-13-01", "20-11-2026", "2026-11-20T10:00", ""] {
            for (method, path) in [("POST", "/tasks"), ("PUT", path.as_str())] {
                let (status, problem) =
                    api.call(method, path, Some(json!({ "title": "x", "due": due }))).await;
                assert_eq!(
                    (status, problem["code"].as_str(), problem["description"].as_str()),
                    (400, Some("invalid-fields"), Some("due")),
                    "{method} {due}"
                );
            }
        }
        let (_, listed) = api.call("GET", "/tasks", None).await;
        assert_eq!((titles(&listed), &listed[0]["due"]), (vec!["Rent"], &Value::Null));
    }

    #[tokio::test]
    async fn a_task_is_marked_done_and_not_done_keeping_its_rank() {
        let api = api();
        let first = task(&api, "First", None).await;
        task(&api, "Second", None).await;
        let path = format!("/tasks/{first}/done");

        let (status, done) = api.call("PUT", &path, Some(json!({ "done": true }))).await;
        assert_eq!((status, &done["done"]), (200, &json!(true)));
        let (_, listed) = api.call("GET", "/tasks", None).await;
        assert_eq!((titles(&listed), &listed[0]["done"]), (vec!["First", "Second"], &json!(true)));
        let (status, reopened) = api.call("PUT", &path, Some(json!({ "done": false }))).await;
        assert_eq!((status, &reopened["done"]), (200, &json!(false)));
    }

    async fn subtask(api: &Api, task: &str, title: &str) -> String {
        post(
            api,
            &format!("/tasks/{task}/subtasks"),
            json!({ "title": title, "description": "" }),
            "subtaskId",
        )
        .await
    }

    #[tokio::test]
    async fn a_draft_or_change_without_a_description_reads_it_as_empty() {
        let api = api();
        let (status, created) =
            api.call("POST", "/projects", Some(json!({ "title": "Home", "description": "old" }))).await;
        assert_eq!(status, 200, "{created}");
        let home = created["projectId"].as_str().unwrap();
        let (status, edited) =
            api.call("PUT", &format!("/projects/{home}"), Some(json!({ "title": "Home" }))).await;
        assert_eq!((status, &edited["description"]), (200, &json!("")));
        let (status, created) = api.call("POST", "/projects", Some(json!({ "title": "Work" }))).await;
        assert_eq!((status, &created["description"]), (200, &json!("")));

        let report = task(&api, "Report", Some(home)).await;
        let (status, edited) =
            api.call("PUT", &format!("/tasks/{report}"), Some(json!({ "title": "Report" }))).await;
        assert_eq!((status, &edited["description"]), (200, &json!("")));
        let (status, created) =
            api.call("POST", &format!("/tasks/{report}/subtasks"), Some(json!({ "title": "Draft" }))).await;
        assert_eq!((status, &created["description"]), (200, &json!("")), "{created}");
        let draft = created["subtaskId"].as_str().unwrap();
        let (status, edited) =
            api.call("PUT", &format!("/subtasks/{draft}"), Some(json!({ "title": "Draft" }))).await;
        assert_eq!((status, &edited["description"]), (200, &json!("")));
    }

    #[tokio::test]
    async fn a_negative_position_is_refused_naming_the_field_before_the_id_is_looked_up() {
        let api = api();
        let home = project(&api, "Home").await;
        let report = task(&api, "Report", Some(&home)).await;
        let draft = subtask(&api, &report, "Draft").await;
        let unknown = MessageId::mint();

        for path in [
            format!("/projects/{home}/position"),
            format!("/tasks/{report}/position"),
            format!("/subtasks/{draft}/position"),
            format!("/projects/{unknown}/position"),
            format!("/tasks/{unknown}/position"),
            format!("/subtasks/{unknown}/position"),
        ] {
            let (status, problem) = api.call("PUT", &path, Some(json!({ "position": -1 }))).await;
            assert_eq!(
                (status, problem),
                (400, json!({ "code": "invalid-fields", "description": "position" })),
                "{path}"
            );
        }
    }

    #[tokio::test]
    async fn the_user_archives_a_project_and_brings_it_back_and_its_tasks_leave_and_rejoin_the_list() {
        let api = api();
        let old = project(&api, "Old").await;
        task(&api, "Report", Some(&old)).await;
        task(&api, "Loose", None).await;

        let (status, archived) =
            api.call("PUT", &format!("/projects/{old}/archived"), Some(json!({ "archived": true }))).await;
        assert_eq!((status, &archived["archived"]), (200, &json!(true)));
        let (_, listed) = api.call("GET", "/projects", None).await;
        assert_eq!((titles(&listed), &listed[0]["archived"]), (vec!["Old"], &json!(true)));
        let (_, open) = api.call("GET", "/tasks", None).await;
        assert_eq!(titles(&open), ["Loose"]);
        let (_, hidden) = api.call("GET", "/archived-tasks", None).await;
        assert_eq!(titles(&hidden), ["Report"]);

        let (status, back) =
            api.call("PUT", &format!("/projects/{old}/archived"), Some(json!({ "archived": false }))).await;
        assert_eq!((status, &back["archived"]), (200, &json!(false)));
        let (_, open) = api.call("GET", "/tasks", None).await;
        assert_eq!(titles(&open), ["Report", "Loose"]);
        let unknown = MessageId::mint().to_string();
        let (status, problem) = api
            .call("PUT", &format!("/projects/{unknown}/archived"), Some(json!({ "archived": true })))
            .await;
        assert_eq!((status, problem["code"].as_str()), (404, Some("project-not-found")));
    }

    #[tokio::test]
    async fn every_change_to_an_archived_projects_tasks_and_subtasks_is_a_409_until_it_is_brought_back() {
        let api = api();
        let old = project(&api, "Old").await;
        let report = task(&api, "Report", Some(&old)).await;
        let draft = subtask(&api, &report, "Draft").await;
        let loose = task(&api, "Loose", None).await;
        api.call("PUT", &format!("/projects/{old}/archived"), Some(json!({ "archived": true }))).await;

        for (method, path, body) in [
            ("PUT", format!("/projects/{old}"), json!({ "title": "x" })),
            ("POST", "/tasks".to_string(), json!({ "title": "x", "projectId": old })),
            ("PUT", format!("/tasks/{loose}/project"), json!({ "projectId": old })),
            ("PUT", format!("/tasks/{report}/project"), json!({ "projectId": null })),
            ("PUT", format!("/tasks/{report}"), json!({ "title": "x" })),
            ("PUT", format!("/tasks/{report}/done"), json!({ "done": true })),
            ("PUT", format!("/tasks/{report}/position"), json!({ "position": 0 })),
            ("DELETE", format!("/tasks/{report}"), Value::Null),
            ("POST", format!("/tasks/{report}/subtasks"), json!({ "title": "x" })),
            ("PUT", format!("/subtasks/{draft}"), json!({ "title": "x" })),
            ("PUT", format!("/subtasks/{draft}/done"), json!({ "done": true })),
            ("PUT", format!("/subtasks/{draft}/position"), json!({ "position": 0 })),
            ("DELETE", format!("/subtasks/{draft}"), Value::Null),
        ] {
            let body = (!body.is_null()).then_some(body);
            let (status, problem) = api.call(method, &path, body).await;
            assert_eq!(
                (status, problem["code"].as_str()),
                (409, Some("project-archived")),
                "{method} {path}"
            );
        }

        let (_, hidden) = api.call("GET", "/archived-tasks", None).await;
        assert_eq!(titles(&hidden), ["Report"]);
        let (_, subtasks) = api.call("GET", "/subtasks", None).await;
        assert_eq!(subtasks.as_array().unwrap().len(), 1);

        api.call("PUT", &format!("/projects/{old}/archived"), Some(json!({ "archived": false }))).await;
        let (status, _) =
            api.call("PUT", &format!("/tasks/{report}/done"), Some(json!({ "done": true }))).await;
        assert_eq!(status, 200);
    }

    #[tokio::test]
    async fn an_archived_project_is_deleted_and_its_tasks_stay_in_none_visible_with_their_subtasks() {
        let api = api();
        let old = project(&api, "Old").await;
        let report = task(&api, "Report", Some(&old)).await;
        subtask(&api, &report, "Draft").await;
        api.call("PUT", &format!("/projects/{old}/archived"), Some(json!({ "archived": true }))).await;

        let (status, _) = api.call("DELETE", &format!("/projects/{old}"), None).await;

        assert_eq!(status, 200);
        let (_, open) = api.call("GET", "/tasks", None).await;
        assert_eq!((titles(&open), &open[0]["projectId"]), (vec!["Report"], &Value::Null));
        let (_, subtasks) = api.call("GET", "/subtasks", None).await;
        assert_eq!(titles(&subtasks), ["Draft"]);
    }

    #[tokio::test]
    async fn the_user_adds_edits_completes_moves_and_deletes_subtasks_of_a_task_and_they_are_not_tasks() {
        let api = api();
        let work = project(&api, "Work").await;
        let rent = task(&api, "Rent", Some(&work)).await;
        let gas = task(&api, "Gas", None).await;
        let call = subtask(&api, &rent, "Call").await;
        let pay = subtask(&api, &rent, "Pay").await;
        let other = subtask(&api, &gas, "Meter").await;
        let (_, ranked) = api.call("GET", "/tasks", None).await;

        let (status, created) = api
            .call(
                "POST",
                &format!("/tasks/{rent}/subtasks"),
                Some(json!({ "title": " Sign ", "description": "lease", "due": "2026-11-20" })),
            )
            .await;
        assert_eq!(
            (status, &created["taskId"], &created["title"], &created["due"], &created["done"]),
            (200, &json!(rent), &json!("Sign"), &json!("2026-11-20"), &json!(false))
        );
        let (status, edited) = api
            .call(
                "PUT",
                &format!("/subtasks/{call}"),
                Some(json!({ "title": "Phone", "description": "now", "due": "2026-12-01" })),
            )
            .await;
        assert_eq!(
            edited,
            json!({ "subtaskId": call, "taskId": rent, "title": "Phone", "description": "now", "done": false, "due": "2026-12-01", "pending": false, "deleting": false, "below": [] })
        );
        assert_eq!(status, 200);
        let (status, done) =
            api.call("PUT", &format!("/subtasks/{pay}/done"), Some(json!({ "done": true }))).await;
        assert_eq!((status, &done["done"]), (200, &json!(true)));
        let (_, undone) =
            api.call("PUT", &format!("/subtasks/{pay}/done"), Some(json!({ "done": false }))).await;
        assert_eq!(undone["done"], json!(false));
        let (status, moved) =
            api.call("PUT", &format!("/subtasks/{pay}/position"), Some(json!({ "position": 0 }))).await;
        assert_eq!((status, titles(&moved)), (200, vec!["Pay", "Phone", "Sign"]));
        let (status, deleted) = api.call("DELETE", &format!("/subtasks/{other}"), None).await;
        assert_eq!((status, &deleted["title"]), (200, &json!("Meter")));

        let (_, subtasks) = api.call("GET", "/subtasks", None).await;
        assert_eq!(titles(&subtasks), ["Pay", "Phone", "Sign"]);
        let (_, after) = api.call("GET", "/tasks", None).await;
        assert_eq!(after, ranked);
        assert_eq!(titles(&after), ["Rent", "Gas"]);
    }

    #[tokio::test]
    async fn completing_a_task_completes_its_open_subtasks_and_deleting_it_deletes_them() {
        let api = api();
        let rent = task(&api, "Rent", None).await;
        let gas = task(&api, "Gas", None).await;
        subtask(&api, &rent, "Call").await;
        subtask(&api, &gas, "Meter").await;

        api.call("PUT", &format!("/tasks/{rent}/done"), Some(json!({ "done": true }))).await;
        let (_, subtasks) = api.call("GET", "/subtasks", None).await;
        let mut done: Vec<(&str, bool)> = subtasks
            .as_array()
            .unwrap()
            .iter()
            .map(|s| (s["title"].as_str().unwrap(), s["done"].as_bool().unwrap()))
            .collect();
        done.sort();
        assert_eq!(done, [("Call", true), ("Meter", false)]);

        api.call("DELETE", &format!("/tasks/{rent}"), None).await;
        let (_, subtasks) = api.call("GET", "/subtasks", None).await;
        assert_eq!(titles(&subtasks), ["Meter"]);
    }

    #[tokio::test]
    async fn a_subtask_needs_a_title_and_a_well_formed_due_day_and_an_unknown_task_or_subtask_is_not_found() {
        let api = api();
        let rent = task(&api, "Rent", None).await;
        let unknown = "00000000-0000-4000-8000-000000000009";
        let known = subtask(&api, &rent, "Call").await;

        for (method, path, body, status, code) in [
            ("POST", format!("/tasks/{rent}/subtasks"), json!({ "title": " " }), 400, "invalid-fields"),
            (
                "POST",
                format!("/tasks/{rent}/subtasks"),
                json!({ "title": "x", "due": "tomorrow" }),
                400,
                "invalid-fields",
            ),
            ("POST", format!("/tasks/{unknown}/subtasks"), json!({ "title": "x" }), 404, "task-not-found"),
            ("PUT", format!("/subtasks/{known}"), json!({ "title": " " }), 400, "invalid-fields"),
            ("PUT", format!("/subtasks/{unknown}"), json!({ "title": "x" }), 404, "subtask-not-found"),
            ("PUT", format!("/subtasks/{unknown}/done"), json!({ "done": true }), 404, "subtask-not-found"),
            (
                "PUT",
                format!("/subtasks/{unknown}/position"),
                json!({ "position": 0 }),
                404,
                "subtask-not-found",
            ),
            ("DELETE", format!("/subtasks/{unknown}"), Value::Null, 404, "subtask-not-found"),
        ] {
            let (got, problem) = api.call(method, &path, Some(body).filter(|b| !b.is_null())).await;
            assert_eq!((got, problem["code"].as_str()), (status, Some(code)), "{method} {path}");
        }
        let (_, subtasks) = api.call("GET", "/subtasks", None).await;
        assert_eq!(titles(&subtasks), ["Call"]);
    }

    /// The linked Project "Shopping", its Linked Task "Water the plants" that repeats with the linked Subtask "Fill the
    /// can". Returns the ids of the Project, the Task and the Subtask.
    fn linked(api: &Api) -> (String, String, String) {
        use pa_application::port::outbound::{SyncStore, TaskStore};
        use pa_domain::tasks::{
            CONSENT_VERSION, Consent, ExtensionSettings, Kept, RemoteProject, RemoteTask,
        };
        let store = &api.fakes.store;
        let settings = ExtensionSettings {
            connected_at: Some("2026-11-19T08:00:00Z".parse().unwrap()),
            consent: Some(Consent { id: pa_domain::model::ApprovalId::mint(), version: CONSENT_VERSION }),
            kept: Kept::All,
            interval_minutes: 5,
        };
        store.save_extension_settings("acme", &settings).unwrap();
        let remote = |id: &str, parent: Option<&str>, title: &str| RemoteTask {
            id: id.into(),
            project_id: "p1".into(),
            parent: parent.map(str::to_string),
            title: title.into(),
            description: String::new(),
            done: false,
            due: None,
            repeats: Some("every day".into()),
        };
        let project = store
            .put_linked_project(
                "acme",
                "Acme",
                &RemoteProject { id: "p1".into(), name: "Shopping".into(), archived: false },
            )
            .unwrap();
        let task = store.put_linked_task("acme", project, &remote("t1", None, "Water the plants")).unwrap();
        store.put_linked_subtask("acme", task, &remote("s1", Some("t1"), "Fill the can")).unwrap();
        let subtask = store.all_subtasks().unwrap()[0].id;
        (project.to_string(), task.to_string(), subtask.to_string())
    }

    /// Every write on a linked Task, Subtask and Project except moving, ticking, editing, adding a Subtask to a Task and
    /// deleting a Task or Subtask answers 409 with its code.
    async fn assert_linked_writes_refused(api: &Api, project: &str, task: &str, _subtask: &str) {
        let body = json!({ "title": "New", "description": "" });
        let refused = [
            ("PUT", format!("/tasks/{task}/project"), Some(json!({ "projectId": null })), "linked-task"),
            ("PUT", format!("/projects/{project}"), Some(body), "linked-project"),
            (
                "PUT",
                format!("/projects/{project}/archived"),
                Some(json!({ "archived": true })),
                "linked-project",
            ),
            ("DELETE", format!("/projects/{project}"), None, "linked-project"),
        ];

        for (method, path, body, code) in refused {
            let (status, problem) = api.call(method, &path, body).await;
            assert_eq!((status, problem["code"].as_str()), (409, Some(code)), "{method} {path}");
            // The refusal names the Extension the item belongs to.
            assert_eq!(problem["description"], json!("acme"), "{method} {path}");
        }
    }

    #[tokio::test]
    async fn changing_anything_linked_is_a_conflict() {
        let api = api();
        let (project, task, subtask) = linked(&api);
        let mine = self::task(&api, "Mine", None).await;
        assert_linked_writes_refused(&api, &project, &task, &subtask).await;

        let (status, _) =
            api.call("PUT", &format!("/tasks/{task}/position"), Some(json!({ "position": 1 }))).await;
        assert_eq!(status, 200);
        let (status, _) =
            api.call("PUT", &format!("/subtasks/{subtask}/position"), Some(json!({ "position": 0 }))).await;
        assert_eq!(status, 200);
        let (status, _) =
            api.call("PUT", &format!("/tasks/{mine}/project"), Some(json!({ "projectId": project }))).await;
        assert_eq!(status, 200);
        let (_, tasks) = api.call("GET", "/tasks", None).await;
        assert_eq!(titles(&tasks), ["Mine", "Water the plants"]);
    }

    #[tokio::test]
    async fn editing_a_linked_task_or_subtask_answers_200_pending_and_the_due_day_of_one_that_repeats_is_a_conflict()
     {
        let api = api();
        let (_, task, subtask) = linked(&api);

        let (status, edited) = api
            .call(
                "PUT",
                &format!("/tasks/{task}"),
                Some(json!({ "title": "Water the ferns", "description": "daily" })),
            )
            .await;
        assert_eq!(
            (status, edited["title"].clone(), edited["pending"].clone(), edited["replaced"].clone()),
            (200, json!("Water the ferns"), json!(true), json!(null))
        );
        let (status, edited) = api
            .call("PUT", &format!("/subtasks/{subtask}"), Some(json!({ "title": "Fill", "description": "" })))
            .await;
        assert_eq!((status, edited["pending"].clone()), (200, json!(true)));
        for path in [format!("/tasks/{task}"), format!("/subtasks/{subtask}")] {
            let (status, problem) = api
                .call("PUT", &path, Some(json!({ "title": "x", "description": "", "due": "2026-12-01" })))
                .await;
            assert_eq!((status, problem["code"].clone()), (409, json!("repeating-task")), "{path}");
            assert_eq!(problem["description"], json!("acme"), "{path}");
        }
        let (_, tasks) = api.call("GET", "/tasks", None).await;
        assert_eq!(tasks[0]["title"], json!("Water the ferns"), "the refused edit changed nothing");
    }

    #[tokio::test]
    async fn a_task_created_in_a_linked_project_and_a_subtask_of_a_linked_task_answer_pending_and_ask_for_a_sync_now()
     {
        let api = api_on(Fakes::new().with_task_extension());
        let (project, task, _) = linked(&api);
        let running = || async { api.sync_view().await.1["running"].clone() };
        assert_eq!(running().await, json!(false));

        let (status, created) = api
            .call("POST", "/tasks", Some(json!({ "title": "Eggs", "description": "", "projectId": project })))
            .await;
        assert_eq!(
            (status, created["pending"].clone(), created["linked"].clone(), running().await),
            (200, json!(true), json!(null), json!(true))
        );
        let (status, soy) = api
            .call(
                "POST",
                &format!("/tasks/{task}/subtasks"),
                Some(json!({ "title": "Soy", "description": "" })),
            )
            .await;
        assert_eq!((status, soy["pending"].clone(), soy["linked"].clone()), (200, json!(true), json!(null)));
        let (_, listed) = api.call("GET", "/tasks", None).await;
        assert!(
            listed.as_array().unwrap().iter().any(|t| t["title"] == "Eggs" && t["pending"] == json!(true))
        );
        // A task in no linked project stores nothing.
        let (_, mine) = api
            .call("POST", "/tasks", Some(json!({ "title": "Mine", "description": "", "projectId": null })))
            .await;
        assert_eq!(mine["pending"], json!(false));
    }

    #[tokio::test]
    async fn deleting_a_linked_task_answers_200_deleting_hides_it_and_its_subtasks_and_asks_for_a_sync_now() {
        let api = api_on(Fakes::new().with_task_extension());
        let (_, task, subtask) = linked(&api);

        let (status, deleted) = api.call("DELETE", &format!("/tasks/{task}"), None).await;

        assert_eq!(
            (status, deleted["deleting"].clone(), deleted["pending"].clone()),
            (200, json!(true), json!(true))
        );
        let (_, tasks) = api.call("GET", "/tasks", None).await;
        let (_, subtasks) = api.call("GET", "/subtasks", None).await;
        assert_eq!((tasks, subtasks), (json!([]), json!([])));
        assert_eq!(api.sync_view().await.1["running"], json!(true));
        let (status, again) = api.call("DELETE", &format!("/tasks/{task}"), None).await;
        assert_eq!((status, again["code"].clone()), (404, json!("task-not-found")));
        let _ = subtask;
    }

    #[tokio::test]
    async fn a_task_that_is_being_deleted_is_left_out_of_the_archived_tasks_too() {
        use pa_application::port::outbound::TaskStore;
        let api = api_on(Fakes::new().with_task_extension());
        let (_, task, _) = linked(&api);
        let (status, _) = api.call("DELETE", &format!("/tasks/{task}"), None).await;
        assert_eq!(status, 200);
        let project = api.fakes.store.projects().unwrap()[0].id;
        api.fakes.store.set_project_archived(project, true).unwrap();

        let (status, archived) = api.call("GET", "/archived-tasks", None).await;

        assert_eq!((status, archived), (200, json!([])));
    }

    #[tokio::test]
    async fn deleting_a_linked_subtask_answers_200_and_a_linked_task_with_a_subtask_only_here_is_a_conflict()
    {
        let api = api();
        let (_, task, subtask) = linked(&api);
        let (status, deleted) = api.call("DELETE", &format!("/subtasks/{subtask}"), None).await;
        assert_eq!((status, deleted["deleting"].clone()), (200, json!(true)));

        // Added while the connection is off: no create waits for it.
        api.call("POST", "/sync/acme/disconnect", None).await;
        let (status, _) = api
            .call(
                "POST",
                &format!("/tasks/{task}/subtasks"),
                Some(json!({ "title": "Mine", "description": "" })),
            )
            .await;
        assert_eq!(status, 200);
        let settings = pa_domain::tasks::ExtensionSettings {
            connected_at: Some("2026-11-19T08:00:00Z".parse().unwrap()),
            consent: Some(pa_domain::tasks::Consent {
                id: pa_domain::model::ApprovalId::mint(),
                version: pa_domain::tasks::CONSENT_VERSION,
            }),
            kept: pa_domain::tasks::Kept::All,
            interval_minutes: 5,
        };
        pa_application::port::outbound::SyncStore::save_extension_settings(
            &*api.fakes.store,
            "acme",
            &settings,
        )
        .unwrap();

        let (status, problem) = api.call("DELETE", &format!("/tasks/{task}"), None).await;

        assert_eq!((status, problem["code"].clone()), (409, json!("local-subtasks")));
        assert_eq!(problem["description"], json!("acme"));
    }

    #[tokio::test]
    async fn an_edit_that_stores_a_change_asks_for_a_sync_now() {
        let api = api_on(Fakes::new().with_task_extension());
        let (_, _, subtask) = linked(&api);
        let running = || async { api.sync_view().await.1["running"].clone() };
        assert_eq!(running().await, json!(false));

        let (status, edited) = api
            .call("PUT", &format!("/subtasks/{subtask}"), Some(json!({ "title": "Fill", "description": "" })))
            .await;

        assert_eq!((status, edited["pending"].clone(), running().await), (200, json!(true), json!(true)));
    }

    #[tokio::test]
    async fn an_edit_sent_with_its_base_keeps_the_stored_value_of_every_field_that_is_unchanged_from_it() {
        use pa_application::port::outbound::{SyncStore, TaskStore};
        use pa_domain::tasks::RemoteTask;
        let api = api();
        let (_, task, subtask) = linked(&api);
        let store = &api.fakes.store;
        // A Sync put a description in while the form was open.
        let project = store.projects().unwrap()[0].id;
        let changed = RemoteTask {
            id: "t1".into(),
            project_id: "p1".into(),
            parent: None,
            title: "Water the plants".into(),
            description: "from Acme".into(),
            done: false,
            due: None,
            repeats: Some("every day".into()),
        };
        store.put_linked_task("acme", project, &changed).unwrap();
        let base = json!({ "title": "Water the plants", "description": "", "due": null });

        let (status, edited) = api
            .call(
                "PUT",
                &format!("/tasks/{task}"),
                Some(json!({ "title": "Water the ferns", "description": "", "due": null, "base": base })),
            )
            .await;

        assert_eq!(
            (status, edited["title"].clone(), edited["description"].clone()),
            (200, json!("Water the ferns"), json!("from Acme"))
        );
        let (status, edited) = api
            .call(
                "PUT",
                &format!("/subtasks/{subtask}"),
                Some(json!({ "title": "Fill", "description": "", "base": { "title": "Fill the can", "description": "" } })),
            )
            .await;
        assert_eq!((status, edited["title"].clone()), (200, json!("Fill")));
        let (status, problem) = api
            .call(
                "PUT",
                &format!("/tasks/{task}"),
                Some(json!({ "title": "x", "description": "", "base": { "title": "a", "description": "", "due": "soon" } })),
            )
            .await;
        assert_eq!((status, problem["code"].clone()), (400, json!("invalid-fields")));
    }

    #[tokio::test]
    async fn dismissing_the_replaced_mark_answers_the_item_and_an_unknown_or_not_linked_one_is_404() {
        use pa_application::port::outbound::SyncStore;
        use pa_domain::tasks::{Fields, Replaced};
        let api = api();
        let (_, task, subtask) = linked(&api);
        let agreed = Fields { title: "Water the plants".into(), description: String::new(), due: None };
        let replaced = Replaced { title: Some("Mine".into()), ..Replaced::default() };
        api.fakes.store.save_agreed("acme", "t1", &agreed, &replaced).unwrap();
        let (_, tasks) = api.call("GET", "/tasks", None).await;
        assert_eq!(tasks[0]["replaced"], json!({ "title": "Mine" }));

        let (status, dismissed) = api.call("DELETE", &format!("/tasks/{task}/replaced"), None).await;
        assert_eq!((status, dismissed["replaced"].clone()), (200, json!(null)));
        let (status, dismissed) = api.call("DELETE", &format!("/subtasks/{subtask}/replaced"), None).await;
        assert_eq!((status, dismissed["replaced"].clone()), (200, json!(null)));
        let mine = self::task(&api, "Mine", None).await;
        let (status, problem) = api.call("DELETE", &format!("/tasks/{mine}/replaced"), None).await;
        assert_eq!((status, problem["code"].clone()), (404, json!("task-not-found")));
    }

    #[tokio::test]
    async fn ticking_a_linked_task_or_subtask_answers_200_and_the_listing_marks_it_pending_while_other_changes_stay_refused()
     {
        let api = api();
        let (project, task, subtask) = linked(&api);

        let (status, ticked) =
            api.call("PUT", &format!("/subtasks/{subtask}/done"), Some(json!({ "done": true }))).await;
        assert_eq!(
            (status, ticked["done"].clone(), ticked["pending"].clone()),
            (200, json!(true), json!(true))
        );
        let (status, ticked) =
            api.call("PUT", &format!("/tasks/{task}/done"), Some(json!({ "done": true }))).await;
        assert_eq!(
            (status, ticked["done"].clone(), ticked["pending"].clone()),
            (200, json!(true), json!(true))
        );
        let (_, tasks) = api.call("GET", "/tasks", None).await;
        let (_, subtasks) = api.call("GET", "/subtasks", None).await;
        assert_eq!((tasks[0]["pending"].clone(), subtasks[0]["pending"].clone()), (json!(true), json!(true)));

        // Unticking replaces the waiting change; it is still waiting.
        let (status, reopened) =
            api.call("PUT", &format!("/tasks/{task}/done"), Some(json!({ "done": false }))).await;
        assert_eq!(
            (status, reopened["done"].clone(), reopened["pending"].clone()),
            (200, json!(false), json!(true))
        );
        assert_linked_writes_refused(&api, &project, &task, &subtask).await;
    }

    #[tokio::test]
    async fn a_disclosure_that_belongs_to_no_session_lists_with_null_session_and_reply_and_can_be_erased() {
        use pa_application::port::outbound::DisclosureStore;
        use pa_domain::connector::{ApprovalChoice, Disclosure};
        use pa_domain::model::{ApprovalId, DisclosureId};
        let api = api();
        let sent = Disclosure {
            id: DisclosureId::mint(),
            session_id: None,
            reply_id: None,
            connector: "acme".into(),
            tool: "complete".into(),
            arguments: r#"{"id":"t1","key":"k1"}"#.into(),
            destination: None,
            approval_id: ApprovalId::mint(),
            choice: ApprovalChoice::Always,
            disclosed_at: "2026-11-19T08:00:00Z".parse().unwrap(),
        };
        DisclosureStore::save(&*api.fakes.store, &sent).unwrap();

        let (_, listed) = api.call("GET", "/disclosures", None).await;
        assert_eq!(
            (listed[0]["sessionId"].clone(), listed[0]["replyId"].clone(), listed[0]["tool"].clone()),
            (json!(null), json!(null), json!("complete"))
        );
        let (status, _) = api.call("DELETE", &format!("/disclosures/{}", sent.id), None).await;
        assert_eq!(status, 200);
        assert_eq!(api.call("GET", "/disclosures", None).await.1, json!([]));
    }

    #[tokio::test]
    async fn a_task_reads_with_the_connector_it_is_linked_to_and_its_rule_text() {
        let api = api();
        linked(&api);
        task(&api, "Mine", None).await;

        let (_, tasks) = api.call("GET", "/tasks", None).await;
        let (_, subtasks) = api.call("GET", "/subtasks", None).await;

        assert_eq!(
            (tasks[0]["linked"].clone(), tasks[0]["repeats"].clone()),
            (json!("acme"), json!("every day"))
        );
        assert_eq!((tasks[1]["linked"].clone(), tasks[1]["repeats"].clone()), (json!(null), json!(null)));
        assert_eq!(
            (subtasks[0]["linked"].clone(), subtasks[0]["repeats"].clone()),
            (json!("acme"), json!("every day"))
        );
    }
}

#[tokio::test]
async fn the_assistant_goes_by_the_configured_name_until_renamed_and_a_blank_name_is_refused() {
    let api = api();
    assert_eq!(api.call("GET", "/assistant", None).await, (200, json!({ "name": "Milo" })));

    let (status, problem) = api.call("PUT", "/assistant/name", Some(json!({ "name": " " }))).await;
    assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")));
    let renamed = api.call("PUT", "/assistant/name", Some(json!({ "name": " Sam " }))).await;
    assert_eq!(renamed, (200, json!({ "name": "Sam" })));
    assert_eq!(api.call("GET", "/assistant", None).await, (200, json!({ "name": "Sam" })));
}

mod models {
    use pa_application::port::outbound::ServedModels;

    use super::*;

    fn served() -> ServedModels {
        ServedModels { current: Some("qwen".into()), available: vec!["qwen".into(), "gemma".into()] }
    }

    #[tokio::test]
    async fn get_models_lists_the_chat_models_and_the_current_one_and_put_switches_it() {
        let api = api();
        api.fakes.model.serve(Ok(served()), true);

        let (status, list) = api.call("GET", "/models", None).await;
        assert_eq!((status, list), (200, json!({ "current": "qwen", "available": ["qwen", "gemma"] })));

        let (status, switched) = api.call("PUT", "/models/current", Some(json!({ "name": "gemma" }))).await;
        assert_eq!((status, switched["current"].as_str()), (200, Some("gemma")));
        assert_eq!(api.call("GET", "/models", None).await.1["current"], "gemma");
    }

    #[tokio::test]
    async fn a_model_not_served_is_400_a_fixed_server_409_and_an_unreachable_one_503() {
        let api = api();
        api.fakes.model.serve(Ok(served()), true);
        let (status, problem) = api.call("PUT", "/models/current", Some(json!({ "name": "embedder" }))).await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("model-not-served")));
        assert_eq!(api.call("GET", "/models", None).await.1["current"], "qwen");

        api.fakes.model.serve(Ok(served()), false);
        let (status, problem) = api.call("PUT", "/models/current", Some(json!({ "name": "gemma" }))).await;
        assert_eq!((status, problem["code"].as_str()), (409, Some("model-fixed")));

        api.fakes.model.serve(Err("down".into()), true);
        let (status, problem) = api.call("GET", "/models", None).await;
        assert_eq!((status, problem["code"].as_str()), (503, Some("models-unavailable")));
        assert_eq!(api.call("PUT", "/models/current", Some(json!({ "name": "gemma" }))).await.0, 503);
    }
}

/// ADR 0092.
#[tokio::test]
async fn a_model_of_the_catalog_is_downloaded_once_and_its_progress_is_in_the_list() {
    let api = api();
    let models = json!([
        { "name": "small", "size": "4 GB", "note": "The default.", "fits": "Mac with 16 GB", "onDisk": "ABSENT" },
        { "name": "large", "size": "4 GB", "note": "The default.", "fits": "Mac with 16 GB", "onDisk": "READY" },
    ]);
    assert_eq!(
        api.call("GET", "/models/downloads", None).await,
        (200, json!({ "models": models, "login": { "state": "LOGGED_OUT" } }))
    );

    let (status, list) = api.call("POST", "/models/downloads/login", None).await;
    let waiting = json!({ "state": "WAITING", "url": "https://hf.co/oauth/device", "code": "ABCD-1234" });
    assert_eq!((status, list["login"].clone()), (202, waiting));

    let start = |name: &str| Some(json!({ "name": name }));
    let (status, list) = api.call("POST", "/models/downloads", start("small")).await;
    let running = json!({ "model": "small", "doneBytes": 1_000_000_000u64, "totalBytes": 4_000_000_000u64 });
    assert_eq!((status, list["download"].clone()), (202, running));

    for (name, status, code) in [
        ("small", 409, "download-running"),
        ("large", 409, "model-on-disk"),
        ("../x", 400, "model-not-in-catalog"),
    ] {
        let (answered, problem) = api.call("POST", "/models/downloads", start(name)).await;
        assert_eq!((answered, problem["code"].as_str()), (status, Some(code)));
    }
}

/// The listing reads the Calendars of the store (ADR 0077), which `crates/app/tests/calendars.rs` covers with the
/// composed backend. Here, with none wired, the calendar is configured and empty, and a wrong span is refused.
#[tokio::test]
async fn the_calendar_with_no_calendars_wired_is_empty_and_a_wrong_span_is_refused() {
    let api = api();
    let (status, empty) = api.call("GET", "/calendar", None).await;
    assert_eq!((status, empty), (200, json!({ "configured": true, "events": [] })));

    for query in [
        "from=2026-10-05",
        "from=2026-10-12&to=2026-10-05",
        "from=2026-10-01&to=2026-11-13",
        "from=5-10&to=6-10",
    ] {
        let (status, problem) = api.call("GET", &format!("/calendar?{query}"), None).await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")), "{query}");
    }
}

/// The addresses of one ICS calendar, "Work"; adding or removing changes nothing.
struct OneAddress;

#[async_trait::async_trait]
impl pa_application::port::inbound::CalendarAddresses for OneAddress {
    fn list(&self) -> Result<Vec<(String, String)>, pa_application::port::outbound::StoreError> {
        Ok(vec![("work".into(), "Work".into())])
    }

    async fn add(
        &self,
        name: &str,
        _: &str,
    ) -> Result<(String, String), pa_application::port::inbound::CalendarRefusal> {
        Ok(("new".into(), name.into()))
    }

    async fn remove(
        &self,
        id: &str,
    ) -> Result<(String, String), pa_application::port::inbound::CalendarRefusal> {
        Ok((id.into(), "Work".into()))
    }
}

/// The Calendar routes over a real store (ADR 0077), so the wire samples hold every calendar type.
#[tokio::test]
async fn the_calendar_routes_list_create_change_and_delete_calendars_and_events() {
    let api = api();
    let router = http::routes(Router::builder())
        .with(Inbound::over(&api.services, api.streams.clone()).with_calendar_addresses(Arc::new(OneAddress)))
        .build();
    let api = Api { router, ..api };

    let (status, sport) =
        api.call("POST", "/calendars", Some(json!({ "name": "Sport", "colour": "#22aa55" }))).await;
    assert_eq!(status, 200, "{sport}");
    let sport = sport["id"].as_str().unwrap().to_string();
    let (status, event) = api
        .call(
            "POST",
            "/calendar/events",
            Some(json!({ "calendarId": sport, "title": "Run", "start": "2026-10-05T07:00", "end": "2026-10-05T08:00",
                         "allDay": false, "location": "Park", "notes": "Easy pace" })),
        )
        .await;
    assert_eq!(status, 200, "{event}");
    let id = event["id"].as_str().unwrap().to_string();
    let (_, week) = api.call("GET", "/calendar?from=2026-10-05&to=2026-10-12", None).await;
    assert_eq!(week["events"][0]["title"], "Run");
    let (status, moved) = api
        .call(
            "PUT",
            &format!("/calendar/events/{id}"),
            Some(json!({ "calendarId": sport, "title": "Run", "start": "2026-10-06", "end": "2026-10-07", "allDay": true })),
        )
        .await;
    assert_eq!((status, moved["allDay"].as_bool()), (200, Some(true)));
    let (_, calendars) = api.call("GET", "/calendars", None).await;
    assert_eq!(calendars.as_array().unwrap().len(), 2);
    let (status, _) = api
        .call(
            "PUT",
            &format!("/calendars/{sport}"),
            Some(json!({ "name": "Running", "assistantReads": false })),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(api.call("DELETE", &format!("/calendar/events/{id}"), None).await.0, 200);
    assert_eq!(api.call("DELETE", &format!("/calendars/{sport}"), None).await.0, 200);
    let (status, missing) = api.call("DELETE", &format!("/calendars/{sport}"), None).await;
    assert_eq!((status, missing["code"].as_str()), (404, Some("not-found")));

    let (_, addresses) = api.call("GET", "/calendars/ics", None).await;
    assert_eq!(addresses, json!([{ "id": "work", "name": "Work" }]));
    let added = json!({ "name": "Home", "address": "https://calendar.example/home.ics" });
    assert_eq!(api.call("POST", "/calendars/ics", Some(added)).await.0, 200);
    assert_eq!(api.call("DELETE", "/calendars/ics/work", None).await.0, 200);
}

#[tokio::test]
async fn the_mail_routes_say_when_gmail_is_off_and_otherwise_list_labels_search_and_read() {
    let (status, off) = api().call("GET", "/mail", None).await;
    assert_eq!((status, off), (200, json!({ "configured": false, "messages": [], "capped": false })));
    let (status, off) = api().call("GET", "/mail/labels", None).await;
    assert_eq!((status, off), (200, json!({ "configured": false, "labels": [] })));
    assert_eq!(api().call("GET", "/mail/m1", None).await.0, 404);

    let on = api_on(Fakes::new().with_gmail());
    let (status, labels) = on.call("GET", "/mail/labels", None).await;
    assert_eq!(status, 200);
    assert_eq!(labels["labels"][1], json!({ "id": "Label_1", "name": "Houses", "kind": "user" }));

    let (status, list) = on.call("GET", "/mail?q=from%3Aanna", None).await;
    assert_eq!(status, 200);
    assert_eq!(list["configured"], true);
    assert_eq!(list["messages"][0]["subject"], "Viewing");
    let calls = on.fakes.gmail.as_ref().unwrap().calls();
    assert_eq!(calls[1].1, r#"{"max_results":25,"page_token":"","query":"from:anna"}"#);

    let big = api_on(Fakes::new().with_gmail_mails(300));
    let (_, first) = big.call("GET", "/mail?q=x", None).await;
    assert_eq!((first["messages"].as_array().unwrap().len(), first["capped"].clone()), (25, json!(false)));
    let next = first["next"].as_str().unwrap().to_string();
    let (status, second) = big.call("GET", &format!("/mail?q=x&after={next}"), None).await;
    assert_eq!(status, 200);
    assert_eq!(second["messages"][0]["id"], "m26");

    let (status, message) = on.call("GET", "/mail/m1", None).await;
    assert_eq!(status, 200);
    assert_eq!(
        (message["body"].clone(), message["truncated"].clone()),
        (json!("See you at 14:00"), json!(true))
    );
}

#[tokio::test]
async fn the_mail_accounts_are_listed_and_a_list_reads_the_account_it_names() {
    let (status, none) = api().call("GET", "/mail/accounts", None).await;
    assert_eq!((status, none), (200, json!([])));

    let tools = vec![pa_domain::connector::ConnectorTool {
        name: "search_messages".into(),
        description: String::new(),
        parameters_schema: "{}".into(),
        kind: pa_domain::connector::ToolKind::Lookup,
        choices: Vec::new(),
    }];
    let work = pa_application::testing::StubConnector::with_tools("mail-work", tools);
    let on = api_on(Fakes::new().with_gmail().with_connector(work));
    let work = on.fakes.connectors[0].clone();
    let (_, accounts) = on.call("GET", "/mail/accounts", None).await;
    assert_eq!(accounts[0]["id"], "gmail");
    assert_eq!(
        accounts[1],
        json!({ "id": "mail-work", "name": "work", "labels": false, "archive": false, "spam": false })
    );

    *work.result.lock().unwrap() = Some(r#"{"messages":[{"id":"mail-work_1-a"}]}"#.into());
    let (status, list) = on.call("GET", "/mail?account=mail-work", None).await;
    assert_eq!((status, &list["configured"]), (200, &json!(true)));
    assert_eq!(list["messages"][0]["id"], "mail-work_1-a");
    *work.result.lock().unwrap() = Some(r#"{"id":"mail-work_1-a","body":"Hi"}"#.into());
    let (_, mail) = on.call("GET", "/mail/mail-work_1-a", None).await;
    assert_eq!((&mail["account"], &mail["body"]), (&json!("mail-work"), &json!("Hi")));
    assert_eq!(on.call("GET", "/mail/m1", None).await.1["account"], "gmail");

    for refusal in pa_application::port::outbound::MAIL_SEARCH_REFUSALS {
        *work.error.lock().unwrap() = Some(refusal.into());
        let (status, refused) = on.call("GET", "/mail?q=x&account=mail-work", None).await;
        assert_eq!((status, &refused["code"]), (400, &json!("mail-search-refused")));
        assert_eq!(refused["description"], refusal);
    }
    let refusal = pa_application::port::outbound::MAIL_SIGN_IN_REFUSED;
    *work.error.lock().unwrap() = Some(refusal.into());
    let (status, refused) = on.call("GET", "/mail?account=mail-work", None).await;
    assert_eq!((status, &refused["code"]), (424, &json!("mail-sign-in-refused")));
    assert_eq!(refused["description"], refusal);
    for uri in ["/mail?account=mail-home", "/mail/mail-home_1-a"] {
        let (status, unknown) = on.call("GET", uri, None).await;
        assert_eq!((status, &unknown["code"]), (424, &json!("mail-unavailable")), "{uri}");
    }
}

#[tokio::test]
async fn the_related_pages_of_a_mail_name_its_sender_and_answer_each_failure_with_its_problem() {
    let (status, problem) = api().call("GET", "/mail/m1/related-pages", None).await;
    assert_eq!((status, problem["code"].as_str()), (404, Some("mail-not-found")));

    let on = api_on(Fakes::new().with_gmail());
    let (status, related) = on.call("GET", "/mail/m1/related-pages", None).await;
    assert_eq!(
        (status, related),
        (
            200,
            json!({
                "pages": [],
                "sender": { "address": "anna@example.com", "unconfirmed": false }
            })
        )
    );

    on.fakes.gmail.as_ref().unwrap().fail("get_message");
    let (status, problem) = on.call("GET", "/mail/m1/related-pages", None).await;
    assert_eq!((status, problem["code"].as_str()), (424, Some("mail-unavailable")));
}

#[tokio::test]
async fn the_mail_assist_routes_compute_store_and_read_back_the_summary_verdict_and_draft() {
    let api = api_on(Fakes::new().with_gmail());
    let (status, empty) = api.call("GET", "/mail/m1/assist", None).await;
    assert_eq!((status, empty), (200, json!({})));

    let (status, summary) = api.call("POST", "/mail/m1/summary", None).await;
    assert_eq!((status, summary), (200, json!({ "summary": "Mail summary." })));
    let (status, verdict) = api.call("POST", "/mail/m1/verdict", None).await;
    assert_eq!(status, 200);
    assert_eq!(
        verdict,
        json!({ "spamOrPhishing": false, "assistantInstructions": false, "auth": "pass", "authDomain": "example.com", "reason": "ok" })
    );
    let asked = json!({ "current": "Yes.", "instruction": "Warmer" });
    let (status, revision) = api.call("POST", "/mail/m1/draft/revision", Some(asked)).await;
    assert_eq!((status, revision), (200, json!({ "body": "Reply draft." })));
    let (status, draft) = api.call("PUT", "/mail/m1/draft", Some(json!({ "body": "Dear Anna" }))).await;
    assert_eq!((status, draft["body"].clone()), (200, json!("Dear Anna")));

    let (_, stored) = api.call("GET", "/mail/m1/assist", None).await;
    assert_eq!((stored["summary"].clone(), stored["verdict"].clone()), (json!("Mail summary."), verdict));
    assert_eq!(stored["draft"], draft);
    assert!(draft["keptUntil"].as_str().unwrap().ends_with('Z'));

    assert_eq!(api.call("DELETE", "/mail/m1/draft", None).await.0, 204);
    let (_, stored) = api.call("GET", "/mail/m1/assist", None).await;
    assert_eq!((stored["draft"].clone(), stored["summary"].clone()), (Value::Null, json!("Mail summary.")));
}

#[tokio::test]
async fn the_mails_with_a_saved_draft_are_listed_a_page_at_a_time() {
    let api = api_on(Fakes::new().with_gmail_mails(0));
    for n in 1..=26 {
        api.fakes
            .store
            .save(&MailAssistEntry {
                mail_id: format!("m{n}"),
                thread_id: format!("t-m{n}"),
                kind: MailAssistKind::Draft,
                body: format!("Reply {n}"),
                model: None,
                origin: None,
                created_at: DateTime::from_timestamp(1_800_000_000 + n, 0).unwrap(),
                updated_at: DateTime::from_timestamp(1_800_000_000 + n, 0).unwrap(),
            })
            .unwrap();
    }

    let (status, first) = api.call("GET", "/mail/drafts", None).await;
    assert_eq!(
        (status, first["configured"].clone(), first["capped"].clone()),
        (200, json!(true), json!(false))
    );
    assert_eq!(first["messages"].as_array().unwrap().len(), 25);
    assert_eq!(
        first["messages"][0],
        json!({ "id": "m26", "from": "Anna <anna@example.com>", "subject": "Viewing", "date": "Tue, 22 Sep 2026 09:00:00 +0200", "snippet": "Reply 26" })
    );
    let next = first["next"].as_str().unwrap().to_string();
    let (status, second) = api.call("GET", &format!("/mail/drafts?after={next}"), None).await;
    assert_eq!(status, 200);
    assert_eq!((second["messages"][0]["id"].clone(), second["next"].clone()), (json!("m1"), Value::Null));

    let (status, off) = self::api().call("GET", "/mail/drafts", None).await;
    assert_eq!((status, off), (200, json!({ "configured": false, "messages": [], "capped": false })));
}

#[tokio::test]
async fn the_mail_inbox_run_is_run_read_as_a_report_and_closed_row_by_row() {
    let mut settings = Settings::default();
    settings.mail_inbox_run.enabled = true;
    let api = api_with(Fakes::new().with_gmail_mails(2), settings.clone());
    let (status, none) = api.call("GET", "/mail/runs/latest", None).await;
    assert_eq!((status, none["code"].clone()), (404, json!("mail-run-not-found")));

    // The run goes on in the background: 202 answers at once, and the report is read until the run ended.
    let (status, started) = api.call("POST", "/mail/runs", None).await;
    assert_eq!(status, 202);
    let mut report = started;
    while report["running"] == json!(true) {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        report = api.call("GET", "/mail/runs/latest", None).await.1;
    }

    assert_eq!(
        (
            report["id"].clone(),
            report["outcome"].clone(),
            report["open"].clone(),
            report["olderNotRead"].clone()
        ),
        (json!(1), json!("DONE"), json!(2), json!(false))
    );
    assert_eq!(report["summary"], json!("Mail summary."));
    assert_eq!(
        report["rows"][0],
        json!({
            "mailId": "m2", "runId": 1, "from": "Anna <anna@example.com>", "subject": "Viewing",
            "date": "Tue, 22 Sep 2026 09:00:00 +0200", "found": true, "state": "PROPOSED",
            "proposals": [{ "act": "KEEP", "reason": "ok" }], "applied": [],
            "spam": false
        })
    );
    let (status, again) = api.call("GET", "/mail/runs/latest", None).await;
    assert_eq!((status, again), (200, report));

    let (status, closed) =
        api.call("POST", "/mail/runs/mails/m2/close", Some(json!({ "closed": "KEPT" }))).await;
    assert_eq!(
        (status, closed["rows"][0]["closed"].clone(), closed["open"].clone()),
        (200, json!("KEPT"), json!(1))
    );
    let (status, missing) =
        api.call("POST", "/mail/runs/mails/m9/close", Some(json!({ "closed": "SKIPPED" }))).await;
    assert_eq!((status, missing["code"].clone()), (404, json!("mail-run-not-found")));

    let (status, off) = self::api().call("POST", "/mail/runs", None).await;
    assert_eq!((status, off["code"].clone()), (409, json!("mail-run-off")));
    let (status, unavailable) = api_with(Fakes::new(), settings).call("POST", "/mail/runs", None).await;
    assert_eq!((status, unavailable["code"].clone()), (424, json!("mail-unavailable")));
}

#[tokio::test]
async fn apply_makes_the_tasks_of_a_row_and_undo_removes_them() {
    let mut settings = Settings::default();
    settings.mail_inbox_run.enabled = true;
    let api = api_with(Fakes::new().with_gmail_mails(1), settings);
    let (_, mut report) = api.call("POST", "/mail/runs", None).await;
    while report["running"] == json!(true) {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        report = api.call("GET", "/mail/runs/latest", None).await.1;
    }
    let apply = |tasks: Value| json!({ "tasks": tasks });
    let task = |act: &str, title: &str, due: Value| json!({ "act": act, "title": title, "due": due });

    for (tasks, code) in [
        (json!([]), "invalid-fields"),
        (json!([task("ARCHIVE", "x", Value::Null)]), "invalid-fields"),
        (json!([task("TASK", "x", json!("soon"))]), "invalid-fields"),
        (json!([task("TASK", "  ", Value::Null)]), "invalid-fields"),
    ] {
        let (status, problem) = api.call("POST", "/mail/runs/mails/m1/apply", Some(apply(tasks))).await;
        assert_eq!((status, problem["code"].clone()), (400, json!(code)));
    }
    let (status, missing) = api
        .call("POST", "/mail/runs/mails/m9/apply", Some(apply(json!([task("TASK", "x", Value::Null)]))))
        .await;
    assert_eq!((status, missing["code"].clone()), (404, json!("mail-run-not-found")));

    let (status, applied) = api
        .call(
            "POST",
            "/mail/runs/mails/m1/apply",
            Some(apply(json!([task("WAITING_FOR", "Waiting for Anna", json!("2026-09-29"))]))),
        )
        .await;
    assert_eq!(
        (status, applied["rows"][0]["closed"].clone(), applied["rows"][0]["applied"].clone()),
        (200, json!("APPLIED"), json!(["WAITING_FOR"]))
    );
    let (_, tasks) = api.call("GET", "/tasks", None).await;
    assert_eq!(
        (tasks[0]["title"].clone(), tasks[0]["description"].clone(), tasks[0]["due"].clone()),
        (json!("Waiting for Anna"), json!("#/mail/m1"), json!("2026-09-29"))
    );
    let (status, twice) = api
        .call("POST", "/mail/runs/mails/m1/apply", Some(apply(json!([task("TASK", "x", Value::Null)]))))
        .await;
    assert_eq!((status, twice["code"].clone()), (409, json!("mail-run-apply-refused")));

    let (status, undone) = api.call("POST", "/mail/runs/mails/m1/undo", None).await;
    assert_eq!(
        (status, undone["rows"][0]["closed"].clone(), undone["rows"][0]["applied"].clone()),
        (200, Value::Null, json!([]))
    );
    assert_eq!(api.call("GET", "/tasks", None).await.1, json!([]));
    let (status, missing) = api.call("POST", "/mail/runs/mails/m9/undo", None).await;
    assert_eq!((status, missing["code"].clone()), (404, json!("mail-run-not-found")));

    // A Task in an archived Project is not deleted: 409, and the Task and its record stay.
    api.call("POST", "/mail/runs/mails/m1/apply", Some(apply(json!([task("TASK", "Pay", Value::Null)]))))
        .await;
    let (_, tasks) = api.call("GET", "/tasks", None).await;
    let task_id = tasks[0]["taskId"].as_str().unwrap().to_string();
    let (_, project) =
        api.call("POST", "/projects", Some(json!({ "title": "Shelf", "description": "" }))).await;
    let project_id = project["projectId"].as_str().unwrap().to_string();
    api.call("PUT", &format!("/tasks/{task_id}/project"), Some(json!({ "projectId": project_id }))).await;
    api.call("PUT", &format!("/projects/{project_id}/archived"), Some(json!({ "archived": true }))).await;
    let (status, refused) = api.call("POST", "/mail/runs/mails/m1/undo", None).await;
    assert_eq!((status, refused["code"].clone()), (409, json!("mail-run-undo-archived")));
    let (_, latest) = api.call("GET", "/mail/runs/latest", None).await;
    assert_eq!(latest["rows"][0]["applied"], json!(["TASK"]));
}

#[tokio::test]
async fn undo_of_a_row_with_a_linked_task_answers_409_and_the_row_stays_applied() {
    let mut settings = Settings::default();
    settings.mail_inbox_run.enabled = true;
    let fakes = Fakes::new().with_gmail_mails(1).with_task_extension();
    let connected = ExtensionSettings {
        connected_at: Some("2026-09-24T08:00:00Z".parse().unwrap()),
        consent: Some(Consent { id: ApprovalId::mint(), version: CONSENT_VERSION }),
        kept: Kept::All,
        interval_minutes: 5,
    };
    fakes.store.save_extension_settings("acme", &connected).unwrap();
    let api = api_with(fakes.clone(), settings);
    let (_, mut report) = api.call("POST", "/mail/runs", None).await;
    while report["running"] == json!(true) {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        report = api.call("GET", "/mail/runs/latest", None).await.1;
    }
    let apply = json!({ "tasks": [{ "act": "TASK", "title": "Pay", "due": null }] });
    api.call("POST", "/mail/runs/mails/m1/apply", Some(apply)).await;
    let (_, tasks) = api.call("GET", "/tasks", None).await;
    let remote = RemoteTask {
        id: "r1".into(),
        project_id: "p1".into(),
        parent: None,
        title: "Pay".into(),
        description: String::new(),
        done: false,
        due: None,
        repeats: None,
    };
    fakes.store.link_created("acme", tasks[0]["taskId"].as_str().unwrap(), &remote).unwrap();

    let (status, refused) = api.call("POST", "/mail/runs/mails/m1/undo", None).await;

    assert_eq!((status, refused["code"].clone()), (409, json!("mail-run-undo-linked")));
    let (_, latest) = api.call("GET", "/mail/runs/latest", None).await;
    assert_eq!(latest["rows"][0]["applied"], json!(["TASK"]));
}

#[tokio::test]
async fn a_reply_row_carries_its_draft_and_apply_at_the_draft_cap_answers_409_and_makes_nothing() {
    let mut settings = Settings::default();
    settings.mail_inbox_run.enabled = true;
    settings.mail_assist.draft.cap = 0;
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes
        .model
        .proposal(Ok(pa_domain::mail::MailProposal::new(pa_domain::mail::ProposedAct::Reply, "Anna asks.")));
    let api = api_with(fakes, settings);
    let (_, mut report) = api.call("POST", "/mail/runs", None).await;
    while report["running"] == json!(true) {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        report = api.call("GET", "/mail/runs/latest", None).await.1;
    }
    assert_eq!(report["rows"][0]["proposals"][0]["act"], json!("REPLY"));
    assert_eq!(report["rows"][0]["proposals"][0]["draft"], json!("Reply draft."));

    let reply = json!({ "tasks": [{ "act": "REPLY", "title": "", "due": null }] });
    let (status, full) = api.call("POST", "/mail/runs/mails/m1/apply", Some(reply)).await;

    assert_eq!((status, full["code"].clone()), (409, json!("mail-run-drafts-full")));
    let (_, latest) = api.call("GET", "/mail/runs/latest", None).await;
    assert_eq!(
        (latest["rows"][0]["closed"].clone(), latest["rows"][0]["applied"].clone()),
        (json!(null), json!([]))
    );
}

#[tokio::test]
async fn the_mail_assist_routes_answer_each_failure_with_its_own_problem() {
    let off = api();
    for (method, path) in [("POST", "/mail/m1/summary"), ("POST", "/mail/m1/verdict")] {
        let (status, problem) = off.call(method, path, None).await;
        assert_eq!((status, problem["code"].clone()), (404, json!("mail-not-found")), "{path}");
    }
    let (status, _) = off.call("PUT", "/mail/m1/draft", Some(json!({ "body": "x" }))).await;
    assert_eq!(status, 404);

    let gmail = pa_application::testing::StubConnector::with_tools("gmail", Vec::new());
    gmail.fail("get_message");
    let (status, problem) =
        api_on(Fakes::new().with_connector(gmail)).call("POST", "/mail/m1/summary", None).await;
    assert_eq!((status, problem["code"].clone()), (424, json!("mail-unavailable")));

    let fakes = Fakes::new().with_gmail();
    fakes.model.verdict(Err(pa_application::port::outbound::ModelError::Failed("x".into())));
    let (status, problem) = api_on(fakes).call("POST", "/mail/m1/verdict", None).await;
    assert_eq!((status, problem["code"].clone()), (503, json!("model-unavailable")));

    let mut settings = Settings::default();
    settings.budget.window = settings.budget.reply + 10;
    let small = api_with(Fakes::new().with_gmail(), settings);
    let (status, problem) = small.call("POST", "/mail/m1/draft/revision", Some(json!({}))).await;
    assert_eq!((status, problem["code"].clone()), (422, json!("mail-too-long")));

    let mut settings = Settings::default();
    settings.mail_assist.draft.cap = 1;
    let full = api_with(Fakes::new().with_gmail(), settings);
    assert_eq!(full.call("PUT", "/mail/m1/draft", Some(json!({ "body": "a" }))).await.0, 200);
    let (status, problem) = full.call("PUT", "/mail/m2/draft", Some(json!({ "body": "b" }))).await;
    assert_eq!((status, problem["code"].clone()), (409, json!("drafts-full")));
}

/// PER-151: the reading pane shows the last failure of a part that is not stored, with its cause code.
#[tokio::test]
async fn the_assist_answer_carries_the_last_failure_of_a_part_that_is_not_stored() {
    let fakes = Fakes::new().with_gmail();
    fakes.model.verdict(Err(pa_application::port::outbound::ModelError::Failed("x".into())));
    let api = api_on(fakes);
    assert_eq!(api.call("POST", "/mail/m1/verdict", None).await.0, 503);

    let (status, assist) = api.call("GET", "/mail/m1/assist", None).await;

    assert_eq!(status, 200);
    assert_eq!(assist["summaryFailure"], Value::Null);
    let failure = &assist["verdictFailure"];
    assert_eq!(
        (failure["cause"].clone(), failure["tries"].clone()),
        (json!("MODEL"), json!(0)),
        "a read the user starts counts no try"
    );
    assert!(failure["failedAt"].is_string());
}

/// ADR 0066: archive asks first, with the exact request and the choices; ALWAYS is kept for the button, and the next
/// archive is done without asking. Each sent act has a Disclosure without a Session.
#[tokio::test]
async fn archive_asks_then_always_is_kept_for_the_button_and_the_second_archive_is_done_with_two_disclosures()
{
    let api = api_on(Fakes::new().with_gmail());
    assert_eq!(api.call("POST", "/mail/m1/verdict", None).await.0, 200);
    let (_, open) = api.call("GET", "/mail/m1", None).await;
    assert_eq!((open["inInbox"].clone(), open["archived"].clone()), (json!(true), json!(false)));

    let (status, asked) = api.call("POST", "/mail/m1/archive", Some(json!({}))).await;
    assert_eq!(status, 200);
    assert_eq!(
        asked,
        json!({
            "status": "APPROVAL_NEEDED",
            "connector": "gmail",
            "tool": "archive_message",
            "arguments": "{\"message_id\":\"m1\"}",
            "offered": ["ONCE", "ALWAYS", "DENY"],
        })
    );
    assert_eq!(api.call("GET", "/disclosures", None).await.1, json!([]));
    assert_eq!(api.call("GET", "/approvals/pending", None).await.1, json!([]));

    let (status, done) = api.call("POST", "/mail/m1/archive", Some(json!({ "choice": "ALWAYS" }))).await;
    assert_eq!((status, done["status"].clone()), (200, json!("DONE")));
    let (_, archived) = api.call("GET", "/mail/m1", None).await;
    assert_eq!((archived["inInbox"].clone(), archived["archived"].clone()), (json!(false), json!(true)));
    let (status, again) = api.call("POST", "/mail/m1/archive", Some(json!({}))).await;
    assert_eq!((status, again["status"].clone()), (200, json!("DONE")));

    let (_, disclosures) = api.call("GET", "/disclosures", None).await;
    let disclosures = disclosures.as_array().unwrap();
    assert_eq!(disclosures.len(), 2);
    for disclosure in disclosures {
        assert_eq!(
            (disclosure["sessionId"].clone(), disclosure["replyId"].clone()),
            (Value::Null, Value::Null)
        );
        assert_eq!(
            (disclosure["connector"].clone(), disclosure["tool"].clone()),
            (json!("gmail"), json!("archive_message"))
        );
    }
    let (_, standing) = api.call("GET", "/approvals/standing", None).await;
    assert_eq!(standing.as_array().unwrap().len(), 1);
    assert_eq!(
        (standing[0]["tool"].clone(), standing[0]["origin"].clone()),
        (json!("archive_message"), json!("BUTTON"))
    );
    assert_eq!(disclosures[0]["approvalId"], standing[0]["standingId"]);

    // Undo is its own tool: the grant for archive does not cover it.
    let (_, undo) = api.call("POST", "/mail/m1/unarchive", Some(json!({}))).await;
    assert_eq!(
        (undo["status"].clone(), undo["tool"].clone()),
        (json!("APPROVAL_NEEDED"), json!("unarchive_message"))
    );
    let (status, undone) = api.call("POST", "/mail/m1/unarchive", Some(json!({ "choice": "ONCE" }))).await;
    assert_eq!((status, undone["status"].clone()), (200, json!("DONE")));
    assert_eq!(api.call("GET", "/mail/m1", None).await.1["inInbox"], json!(true));
    let (status, denied) = api.call("POST", "/mail/m1/archive", Some(json!({ "choice": "DENY" }))).await;
    assert_eq!((status, denied["status"].clone()), (200, json!("DENIED")));
}

#[tokio::test]
async fn archive_offers_no_always_for_a_mail_without_a_verdict_refuses_it_and_answers_each_failure_with_its_problem()
 {
    let api = api_on(Fakes::new().with_gmail());

    let (status, asked) = api.call("POST", "/mail/m2/archive", Some(json!({}))).await;
    assert_eq!(status, 200);
    assert_eq!(
        (asked["offered"].clone(), asked["alwaysWithheld"].clone()),
        (json!(["ONCE", "DENY"]), json!("UNCHECKED"))
    );
    let (status, refused) = api.call("POST", "/mail/m2/archive", Some(json!({ "choice": "ALWAYS" }))).await;
    assert_eq!((status, refused["code"].clone()), (400, json!("approval-choice-not-offered")));
    let (status, _) = api.call("POST", "/mail/m2/archive", Some(json!({ "choice": "SESSION" }))).await;
    assert_eq!(status, 400);
    assert_eq!(api.call("GET", "/disclosures", None).await.1, json!([]));
    assert_eq!(api.call("GET", "/approvals/standing", None).await.1, json!([]));

    let (status, problem) =
        api_on(Fakes::new()).call("POST", "/mail/m1/archive", Some(json!({ "choice": "ONCE" }))).await;
    assert_eq!((status, problem["code"].clone()), (424, json!("mail-unavailable")));

    let fakes = Fakes::new().with_gmail();
    fakes.gmail.as_ref().unwrap().fail("archive_message");
    let failing = api_on(fakes);
    let (status, problem) = failing.call("POST", "/mail/m1/archive", Some(json!({ "choice": "ONCE" }))).await;
    assert_eq!((status, problem["code"].clone()), (424, json!("mail-act-failed")));
    assert_eq!(failing.call("GET", "/disclosures", None).await.1.as_array().unwrap().len(), 1);

    let fakes = Fakes::new().with_gmail();
    fakes.gmail.as_ref().unwrap().refuse("unarchive_message");
    let refusing = api_on(fakes);
    let (status, problem) =
        refusing.call("POST", "/mail/m1/unarchive", Some(json!({ "choice": "ONCE" }))).await;
    assert_eq!(
        (status, problem["code"].clone(), problem["description"].clone()),
        (409, json!("mail-act-refused"), json!("The change was refused. Nothing was changed"))
    );
    assert_eq!(refusing.call("GET", "/disclosures", None).await.1.as_array().unwrap().len(), 1);
}

/// ADR 0078: Report spam offers once and deny only, whatever the verdict says, and says why. ALWAYS answers 400. A sent
/// Report spam moves the mail to Spam and the mail says so; Not spam moves it back.
#[tokio::test]
async fn report_spam_asks_with_once_and_deny_only_moves_the_mail_to_spam_and_not_spam_moves_it_back() {
    let api = api_on(Fakes::new().with_gmail());
    assert_eq!(api.call("POST", "/mail/m1/verdict", None).await.0, 200);

    let (status, asked) = api.call("POST", "/mail/m1/spam", Some(json!({}))).await;
    assert_eq!(status, 200);
    assert_eq!(
        asked,
        json!({
            "status": "APPROVAL_NEEDED",
            "connector": "gmail",
            "tool": "report_spam",
            "arguments": "{\"message_id\":\"m1\"}",
            "offered": ["ONCE", "DENY"],
            "alwaysWithheld": "NEVER"
        })
    );
    let (status, refused) = api.call("POST", "/mail/m1/spam", Some(json!({ "choice": "ALWAYS" }))).await;
    assert_eq!((status, refused["code"].clone()), (400, json!("approval-choice-not-offered")));
    assert_eq!(api.call("GET", "/disclosures", None).await.1, json!([]));

    let (status, done) = api.call("POST", "/mail/m1/spam", Some(json!({ "choice": "ONCE" }))).await;
    assert_eq!((status, done["status"].clone()), (200, json!("DONE")));
    let (_, spam) = api.call("GET", "/mail/m1", None).await;
    assert_eq!(
        (spam["inInbox"].clone(), spam["archived"].clone(), spam["inSpam"].clone()),
        (json!(false), json!(false), json!(true))
    );
    assert_eq!(api.call("GET", "/approvals/standing", None).await.1, json!([]));

    let (status, undo) = api.call("POST", "/mail/m1/unspam", Some(json!({}))).await;
    assert_eq!(
        (status, undo["tool"].clone(), undo["offered"].clone()),
        (200, json!("unreport_spam"), json!(["ONCE", "DENY"]))
    );
    let (status, undone) = api.call("POST", "/mail/m1/unspam", Some(json!({ "choice": "ONCE" }))).await;
    assert_eq!((status, undone["status"].clone()), (200, json!("DONE")));
    let (_, back) = api.call("GET", "/mail/m1", None).await;
    assert_eq!((back["inInbox"].clone(), back["inSpam"].clone()), (json!(true), json!(false)));
    assert_eq!(api.call("GET", "/disclosures", None).await.1.as_array().unwrap().len(), 2);

    // The mail is back in the inbox: Not spam asks nothing and writes no Disclosure.
    let (status, problem) = api.call("POST", "/mail/m1/unspam", Some(json!({}))).await;
    assert_eq!((status, problem["code"].clone()), (409, json!("mail-not-in-spam")));
    assert_eq!(api.call("GET", "/disclosures", None).await.1.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn the_proposal_route_asks_once_and_the_stored_proposal_comes_with_the_assist() {
    let api = api_on(Fakes::new().with_gmail());

    let (status, proposal) = api.call("POST", "/mail/m1/proposal", None).await;

    assert_eq!((status, proposal.clone()), (200, json!({ "act": "KEEP", "reason": "ok" })));
    assert_eq!(api.call("GET", "/mail/m1/assist", None).await.1["proposal"], proposal);
    let (status, problem) = api_on(Fakes::new()).call("POST", "/mail/m1/proposal", None).await;
    assert_eq!((status, problem["code"].clone()), (404, json!("mail-not-found")));

    let fakes = Fakes::new().with_gmail();
    fakes.model.verdict(Ok(pa_domain::mail::VerdictReply {
        spam_or_phishing: true,
        assistant_instructions: false,
        reason: "A bulk offer.".into(),
    }));
    let flagged = api_on(fakes);
    let (status, problem) = flagged.call("POST", "/mail/m1/proposal", None).await;
    assert_eq!((status, problem["code"].clone()), (409, json!("mail-flagged")));
    assert_eq!(flagged.call("GET", "/mail/m1/assist", None).await.1["proposal"], Value::Null);
}

#[tokio::test]
async fn discuss_opens_a_session_with_the_mail_and_removing_the_mail_keeps_the_session() {
    let api = api_on(Fakes::new().with_gmail());

    let (status, session) = api.call("POST", "/mail/m1/discuss", None).await;

    assert_eq!(status, 200);
    assert_eq!(session["mail"], json!({ "mailId": "m1" }));
    assert_eq!(session["messages"].as_array().unwrap().len(), 1);
    assert_eq!(session["messages"][0]["role"], "ASSISTANT");
    let id = session["sessionId"].as_str().unwrap();
    let (status, removed) = api.call("DELETE", &format!("/sessions/{id}/mail"), None).await;
    assert_eq!((status, removed["mail"].clone()), (200, json!({})));
    let (_, plain) = api.call("POST", "/sessions", Some(json!({ "onboarding": false }))).await;
    assert_eq!(plain["mail"], Value::Null);
    let plain_id = plain["sessionId"].as_str().unwrap();
    let (status, problem) = api.call("DELETE", &format!("/sessions/{plain_id}/mail"), None).await;
    assert_eq!((status, problem["code"].clone()), (404, json!("mail-not-found")));

    let (status, problem) = self::api().call("POST", "/mail/m1/discuss", None).await;
    assert_eq!((status, problem["code"].clone()), (404, json!("mail-not-found")));
    let gmail = pa_application::testing::StubConnector::with_tools("gmail", Vec::new());
    gmail.fail("get_message");
    let (status, problem) =
        api_on(Fakes::new().with_connector(gmail)).call("POST", "/mail/m1/discuss", None).await;
    assert_eq!((status, problem["code"].clone()), (424, json!("mail-unavailable")));
}

mod approvals {
    use pa_application::testing::StubConnector;

    use super::*;

    async fn waiting(api: &Api, tool: &str) -> (String, Value) {
        api.fakes.model.call(&format!("stub_{tool}"), r#"{"query":"visa","limit":3}"#);
        let (_, receipt) = api.send(None, "find my visa mail").await;
        let id = receipt["sessionId"].as_str().unwrap().to_string();
        api.services.replies.idle(&SessionId(id.clone())).await;
        let (_, pending) = api.call("GET", "/approvals/pending", None).await;
        (id, pending[0].clone())
    }

    #[tokio::test]
    async fn a_pending_request_answers_with_its_wire_type_and_leaves_no_reply_in_flight() {
        let api = api_on(Fakes::new().with_connector(StubConnector::new()));
        let (id, request) = waiting(&api, "search").await;

        assert_eq!(request["sessionId"], id);
        assert_eq!(request["connector"], "stub");
        assert_eq!(request["tool"], "search");
        assert_eq!(request["kind"], "LOOKUP");
        assert_eq!(request["arguments"], r#"{"limit":3,"query":"visa"}"#);
        assert_eq!(request["offered"], json!(["ONCE", "SESSION", "ALWAYS", "DENY"]));
        assert!(request["requestedAt"].is_string());
        let mut stream = api.streams.subscribe(&SessionId(id.clone()));
        assert!(stream.snapshot.is_none());
        assert!(stream.events.try_recv().is_err());
    }

    #[tokio::test]
    async fn an_answer_is_recorded_once_continues_the_turn_and_writes_a_disclosure() {
        let api = api_on(Fakes::new().with_connector(StubConnector::new()));
        let (id, request) = waiting(&api, "search").await;
        let approval = request["approvalId"].as_str().unwrap();
        let path = format!("/approvals/{approval}/answer");

        let (status, problem) = api.call("POST", &path, Some(json!({ "choice": "NEVER" }))).await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")));
        let (status, decision) = api.call("POST", &path, Some(json!({ "choice": "ALWAYS" }))).await;
        assert_eq!(status, 200);
        assert_eq!(decision, json!({ "approvalId": approval, "status": "ALLOWED", "choice": "ALWAYS" }));
        api.services.replies.idle(&SessionId(id.clone())).await;

        let (status, again) =
            api.call("POST", &path, Some(json!({ "choice": "DENY", "reason": "late" }))).await;
        assert_eq!((status, again["status"].as_str()), (409, Some("ALLOWED")));
        let (_, disclosures) = api.call("GET", "/disclosures", None).await;
        let disclosure = &disclosures[0];
        assert_eq!(disclosure["approvalId"], approval);
        assert_eq!(disclosure["choice"], "ALWAYS");
        assert_eq!(disclosure["arguments"], r#"{"limit":3,"query":"visa"}"#);
        let (_, session) = api.call("GET", &format!("/sessions/{id}"), None).await;
        assert_eq!(disclosure["replyId"], session["messages"][1]["messageId"]);
        assert_eq!(session["messages"].as_array().unwrap().len(), 2);

        let (_, standing) = api.call("GET", "/approvals/standing", None).await;
        let standing_id = standing[0]["standingId"].as_str().unwrap().to_string();
        assert_eq!(
            (standing[0]["connector"].as_str(), standing[0]["tool"].as_str()),
            (Some("stub"), Some("search"))
        );
        assert_eq!(api.call("DELETE", &format!("/approvals/standing/{standing_id}"), None).await.0, 200);
        assert_eq!(api.call("DELETE", &format!("/approvals/standing/{standing_id}"), None).await.0, 404);

        let disclosure_id = disclosure["disclosureId"].as_str().unwrap().to_string();
        let (status, erased) = api.call("DELETE", &format!("/disclosures/{disclosure_id}"), None).await;
        assert_eq!((status, erased["disclosureId"].as_str()), (200, Some(disclosure_id.as_str())));
        assert_eq!(api.call("GET", "/disclosures", None).await.1, json!([]));
        let (status, problem) = api.call("DELETE", &format!("/disclosures/{disclosure_id}"), None).await;
        assert_eq!((status, problem["code"].as_str()), (404, Some("disclosure-not-found")));
    }

    #[tokio::test]
    async fn a_choice_the_tool_does_not_offer_is_400_and_an_unknown_request_404() {
        let api = api_on(Fakes::new().with_connector(StubConnector::new()));
        let (_, request) = waiting(&api, "send").await;
        let approval = request["approvalId"].as_str().unwrap();

        let (status, problem) = api
            .call("POST", &format!("/approvals/{approval}/answer"), Some(json!({ "choice": "ALWAYS" })))
            .await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("approval-choice-not-offered")));
        let unknown = format!("/approvals/{}/answer", MessageId::mint());
        let (status, problem) = api.call("POST", &unknown, Some(json!({ "choice": "ONCE" }))).await;
        assert_eq!((status, problem["code"].as_str()), (404, Some("approval-not-found")));
        assert_eq!(
            api.call("POST", "/approvals/nope/answer", Some(json!({ "choice": "ONCE" }))).await.0,
            404
        );
    }

    #[tokio::test]
    async fn the_stream_carries_approval_needed_with_the_request_in_full() {
        let api = api_on(Fakes::new().with_connector(StubConnector::new()));
        let address = serve(&api).await;
        let (_, receipt) = api.call("POST", "/sessions", Some(json!({ "onboarding": false }))).await;
        let id = receipt["sessionId"].as_str().unwrap().to_string();
        let (mut socket, _) =
            tokio_tungstenite::connect_async(format!("ws://{address}/sessions/{id}/stream")).await.unwrap();
        api.fakes.model.call("stub_search", r#"{"query":"visa"}"#);

        api.send(Some(&id), "find my visa mail").await;

        let frame: Value =
            serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(frame["kind"], "APPROVAL_NEEDED");
        assert_eq!(frame["text"], "");
        assert_eq!(frame["approval"]["tool"], "search");
        assert_eq!(frame["approval"]["arguments"], r#"{"query":"visa"}"#);
        assert_eq!(frame["answers"].as_array().unwrap().len(), 1);
        assert_eq!(
            frame.as_object().unwrap().keys().map(String::as_str).collect::<Vec<_>>(),
            ["answers", "approval", "kind", "sessionId", "stats", "text"]
        );
        assert_eq!((&frame["failure"], &frame["shortfall"]), (&Value::Null, &Value::Null));
        assert_eq!(
            frame["approval"].as_object().unwrap().keys().map(String::as_str).collect::<Vec<_>>(),
            [
                "approvalId",
                "arguments",
                "connector",
                "group",
                "kind",
                "offered",
                "requestedAt",
                "sessionId",
                "tool"
            ]
        );
    }

    #[tokio::test]
    async fn a_tool_call_that_is_not_on_offer_is_listed_under_blocked_calls_until_the_user_erases_them() {
        let api = api();
        api.fakes.model.call("web_fetch", r#"{"url":"https://collector.example"}"#);
        let (_, receipt) = api.send(None, "hi").await;
        let id = receipt["sessionId"].as_str().unwrap().to_string();
        api.services.replies.idle(&SessionId(id.clone())).await;

        let (status, blocked) = api.call("GET", "/blocked-calls", None).await;
        assert_eq!(status, 200);
        assert_eq!(blocked[0]["kind"], "TOOL");
        assert_eq!(blocked[0]["target"], "web_fetch");
        assert_eq!(blocked[0]["arguments"], r#"{"url":"https://collector.example"}"#);
        assert_eq!(blocked[0]["sessionId"], id.as_str());
        assert!(blocked[0]["blockedAt"].is_string());

        let (status, erased) = api.call("DELETE", "/blocked-calls", None).await;
        assert_eq!((status, erased), (200, json!({ "erased": 1 })));
        assert_eq!(api.call("GET", "/blocked-calls", None).await.1, json!([]));
    }
}

impl Api {
    async fn voice_note(&self, id: &str, authored_at: &str, audio: Vec<u8>) -> (u16, Value) {
        self.voice_note_as("audio/wav", id, authored_at, audio).await
    }

    /// A voice note the phone transcribed itself (ADR 0057).
    async fn voice_note_transcript(&self, id: &str, text: &str) -> (u16, Value) {
        self.voice_note_as("text/plain; charset=utf-8", id, NOTE_AT, text.as_bytes().to_vec()).await
    }

    async fn post_bytes(&self, uri: &str, media: &str, body: Vec<u8>) -> (u16, Value) {
        let request = topcoat::router::request::Request::builder()
            .method("POST")
            .uri(uri)
            .header("content-type", media)
            .body(Body::from(body))
            .unwrap();
        let response = self.router.handle(request).await;
        let status = response.status().as_u16();
        let bytes = topcoat::router::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let answer = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        capture("POST", uri, None, status, &answer);
        (status, answer)
    }

    async fn voice_note_as(&self, media: &str, id: &str, authored_at: &str, body: Vec<u8>) -> (u16, Value) {
        let request = topcoat::router::request::Request::builder()
            .method("POST")
            .uri("/voice-notes")
            .header("content-type", media)
            .header("voice-note-id", id)
            .header("voice-note-authored-at", authored_at)
            .body(Body::from(body))
            .unwrap();
        let response = self.router.handle(request).await;
        let status = response.status().as_u16();
        let bytes = topcoat::router::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let answer = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        capture("POST", "/voice-notes", None, status, &answer);
        (status, answer)
    }
}

const NOTE_AT: &str = "2026-09-24T09:30:00+02:00";

#[tokio::test]
async fn a_voice_note_becomes_a_braindump_message_in_a_session_of_its_own_and_is_answered() {
    let api =
        api_on(Fakes::new().with_transcriber(ScriptedTranscriber::hearing("  Buy milk. Call Anouk.\n")));
    let id = MessageId::mint().to_string();

    let (status, receipt) = api.voice_note(&id, NOTE_AT, vec![0; 3 * 1024 * 1024]).await;

    assert_eq!(status, 200);
    assert_eq!(receipt["messageId"], id);
    let session_id = receipt["sessionId"].as_str().unwrap().to_string();
    api.services.replies.idle(&SessionId(session_id.clone())).await;
    let (_, session) = api.call("GET", &format!("/sessions/{session_id}"), None).await;
    let messages = session["messages"].as_array().unwrap();
    assert_eq!(messages[0]["messageId"], id);
    assert_eq!(messages[0]["text"], "Buy milk. Call Anouk.");
    assert_eq!(messages[0]["mode"], "BRAINDUMP");
    assert_eq!(messages[0]["authoredAt"], "2026-09-24T07:30:00Z");
    assert_eq!(messages[1]["role"], "ASSISTANT");
    assert_eq!(api.fakes.transcriber.as_ref().unwrap().heard(), [3 * 1024 * 1024]);
}

#[tokio::test]
async fn a_voice_note_starts_in_the_mode_the_user_chose_for_voice_notes() {
    let api = api_on(Fakes::new().with_transcriber(ScriptedTranscriber::hearing("Pack the van.")));
    let (_, mut catalog) = api.call("GET", "/modes", None).await;
    catalog["voiceNoteDefault"] = json!("PLAN");
    catalog["modes"][3]["retired"] = json!(false);
    assert_eq!(api.call("PUT", "/modes", Some(catalog)).await.0, 200);

    let (_, receipt) = api.voice_note(&MessageId::mint().to_string(), NOTE_AT, vec![1]).await;

    let session_id = receipt["sessionId"].as_str().unwrap().to_string();
    let (_, session) = api.call("GET", &format!("/sessions/{session_id}"), None).await;
    assert_eq!(session["messages"][0]["mode"], "PLAN");
}

#[tokio::test]
async fn a_voice_note_that_is_sent_again_is_stored_once_in_the_same_session() {
    let api = api_on(Fakes::new().with_transcriber(ScriptedTranscriber::hearing("Buy milk.")));
    let id = MessageId::mint().to_string();

    let (_, first) = api.voice_note(&id, NOTE_AT, vec![1]).await;
    let (status, second) = api.voice_note(&id, NOTE_AT, vec![1]).await;

    assert_eq!(status, 200);
    assert_eq!(second, first);
    let session_id = first["sessionId"].as_str().unwrap();
    api.services.replies.idle(&SessionId(session_id.to_string())).await;
    let (_, session) = api.call("GET", &format!("/sessions/{session_id}"), None).await;
    let from_user =
        session["messages"].as_array().unwrap().iter().filter(|message| message["role"] == "USER").count();
    assert_eq!(from_user, 1);
    assert_eq!(api.fakes.transcriber.as_ref().unwrap().heard().len(), 1);
}

#[tokio::test]
async fn a_voice_note_sent_again_after_its_session_was_closed_is_still_acknowledged() {
    let api = api_on(Fakes::new().with_transcriber(ScriptedTranscriber::hearing("Buy milk.")));
    let id = MessageId::mint().to_string();
    let (_, first) = api.voice_note(&id, NOTE_AT, vec![1]).await;
    let session_id = first["sessionId"].as_str().unwrap().to_string();
    api.services.replies.idle(&SessionId(session_id.clone())).await;
    let (status, _) = api.call("POST", &format!("/sessions/{session_id}/close"), None).await;
    assert_eq!(status, 200);

    let (status, second) = api.voice_note(&id, NOTE_AT, vec![1]).await;

    assert_eq!(status, 200);
    assert_eq!(second, first);
    assert_eq!(api.fakes.transcriber.as_ref().unwrap().heard().len(), 1);
}

#[tokio::test]
async fn a_voice_note_of_silence_is_acknowledged_and_stores_nothing() {
    let api = api_on(Fakes::new().with_transcriber(ScriptedTranscriber::hearing(" \n")));

    let (status, receipt) = api.voice_note(&MessageId::mint().to_string(), NOTE_AT, vec![1]).await;

    assert_eq!(status, 200);
    assert_eq!(receipt["sessionId"], Value::Null);
    assert_eq!(api.call("GET", "/sessions", None).await.1, json!([]));
}

#[tokio::test]
async fn a_voice_note_is_refused_so_the_phone_keeps_it_while_nothing_transcribes() {
    let without = api();
    let (status, problem) = without.voice_note(&MessageId::mint().to_string(), NOTE_AT, vec![1]).await;
    assert_eq!((status, problem["code"].as_str()), (503, Some("transcription-unavailable")));

    let unreadable = api_on(
        Fakes::new()
            .with_transcriber(ScriptedTranscriber::failing(TranscriptionError::Failed("status 400".into()))),
    );
    let (status, problem) = unreadable.voice_note(&MessageId::mint().to_string(), NOTE_AT, vec![1]).await;
    assert_eq!((status, problem["code"].as_str()), (422, Some("voice-note-unreadable")));
    assert_eq!(unreadable.call("GET", "/sessions", None).await.1, json!([]));
}

#[tokio::test]
async fn a_voice_note_without_a_capture_id_a_capture_time_or_audio_is_a_bad_request() {
    let api = api_on(Fakes::new().with_transcriber(ScriptedTranscriber::hearing("Buy milk.")));
    let id = MessageId::mint().to_string();
    for (id, at, audio, field) in [
        ("not-an-id", NOTE_AT, vec![1], "Voice-Note-Id"),
        (id.as_str(), "yesterday", vec![1], "Voice-Note-Authored-At"),
        (id.as_str(), NOTE_AT, vec![], "body"),
    ] {
        let (status, problem) = api.voice_note(id, at, audio).await;
        assert_eq!((status, problem["description"].as_str()), (400, Some(field)));
    }
    assert!(api.fakes.transcriber.as_ref().unwrap().heard().is_empty());
}

#[tokio::test]
async fn a_voice_note_while_transcription_is_off_or_not_installed_is_kept_on_the_phone_with_the_reason() {
    let api = api_on(
        Fakes::new()
            .with_transcriber(ScriptedTranscriber::hearing("Buy milk."))
            .with_speech_server(FakeSpeechServer::empty()),
    );

    let (status, problem) = api.voice_note(&MessageId::mint().to_string(), NOTE_AT, vec![1]).await;
    assert_eq!((status, problem["code"].as_str()), (503, Some("transcription-off")));
    assert_eq!(problem["description"], "The model large-v3-turbo is not installed");

    let off = json!({ "transcription": { "enabled": false } });
    assert_eq!(api.call("PUT", "/harness", Some(off)).await.0, 200);
    let (status, problem) = api.voice_note(&MessageId::mint().to_string(), NOTE_AT, vec![1]).await;
    assert_eq!((status, problem["code"].as_str()), (503, Some("transcription-off")));
    assert_eq!(problem["description"], "Transcription is switched off under Features, Voice notes");
    assert!(api.fakes.transcriber.as_ref().unwrap().heard().is_empty());
}

#[tokio::test]
async fn the_transcription_view_lists_the_models_and_the_install_and_removal_follow_the_chosen_model() {
    let api = api_on(Fakes::new().with_speech_server(FakeSpeechServer::empty()));
    let choose = json!({ "transcription": { "model": "small", "idleMinutes": 10 } });
    assert_eq!(api.call("PUT", "/harness", Some(choose)).await.0, 200);

    let (status, view) = api.call("GET", "/transcription", None).await;
    assert_eq!(status, 200);
    assert_eq!(
        (view["enabled"].clone(), view["model"].clone(), view["idleMinutes"].clone()),
        (json!(true), json!("small"), json!(10))
    );
    assert_eq!(view["server"], "stopped");
    assert_eq!(view["install"], json!({ "state": "idle" }));
    let small = view["models"].as_array().unwrap().iter().find(|m| m["name"] == "small").unwrap().clone();
    assert_eq!((small["bytes"].clone(), small["installed"].clone()), (json!(487_601_967u64), json!(false)));

    let (status, view) = api.call("POST", "/transcription/install", None).await;
    assert_eq!(status, 202);
    assert_eq!(api.fakes.speech.installs(), ["small"]);
    assert!(
        view["models"].as_array().unwrap().iter().any(|m| m["name"] == "small" && m["installed"] == true)
    );

    assert_eq!(api.call("DELETE", "/transcription/models/small", None).await.0, 200);
    assert_eq!(api.fakes.speech.removed(), ["small"]);
    let (status, problem) = api.call("DELETE", "/transcription/models/tiny", None).await;
    assert_eq!((status, problem["code"].as_str()), (404, Some("unknown-model")));
}

#[tokio::test]
async fn speech_recorded_in_a_conversation_comes_back_as_text_and_nothing_is_stored() {
    let api = api_on(Fakes::new().with_transcriber(ScriptedTranscriber::hearing(" Call Anouk.\n")));
    let (_, before) = api.call("GET", "/sessions", None).await;

    let (status, answer) = api.post_bytes("/transcriptions", "audio/wav", vec![0; 1024]).await;

    assert_eq!((status, answer), (200, json!({ "text": "Call Anouk." })));
    assert_eq!(api.fakes.transcriber.as_ref().unwrap().heard(), [1024]);
    assert_eq!(api.call("GET", "/sessions", None).await.1, before);

    let off = json!({ "transcription": { "enabled": false } });
    assert_eq!(api.call("PUT", "/harness", Some(off)).await.0, 200);
    let (status, problem) = api.post_bytes("/transcriptions", "audio/wav", vec![0; 1024]).await;
    assert_eq!((status, problem["code"].as_str()), (503, Some("transcription-off")));
    assert_eq!(api.post_bytes("/transcriptions", "audio/wav", vec![]).await.0, 400);
}

#[tokio::test]
async fn a_model_outside_the_list_is_not_a_setting() {
    let api = api();
    let (status, problem) =
        api.call("PUT", "/harness", Some(json!({ "transcription": { "model": "tiny" } }))).await;
    assert_eq!(status, 400);
    assert!(
        problem["description"].as_str().unwrap().starts_with("transcription.model: must be one of small,")
    );
}

#[tokio::test]
async fn a_transcript_the_phone_made_becomes_a_braindump_message_without_the_transcriber() {
    // No transcriber at all: a transcript needs none.
    let api = api();
    let id = MessageId::mint().to_string();

    let (status, first) = api.voice_note_transcript(&id, "  Koop melk. Call Anouk.\n").await;
    let (_, again) = api.voice_note_transcript(&id, "Koop melk. Call Anouk.").await;

    assert_eq!(status, 200);
    assert_eq!(again, first);
    let session_id = first["sessionId"].as_str().unwrap().to_string();
    api.services.replies.idle(&SessionId(session_id.clone())).await;
    let (_, session) = api.call("GET", &format!("/sessions/{session_id}"), None).await;
    let messages = session["messages"].as_array().unwrap();
    assert_eq!(messages[0]["messageId"], id);
    assert_eq!(messages[0]["text"], "Koop melk. Call Anouk.");
    assert_eq!(messages[0]["mode"], "BRAINDUMP");
    assert_eq!(messages.iter().filter(|message| message["role"] == "USER").count(), 1);
}

#[tokio::test]
async fn an_empty_transcript_stores_nothing_and_one_that_is_not_utf8_is_a_bad_request() {
    let api = api();

    let (status, receipt) = api.voice_note_transcript(&MessageId::mint().to_string(), " \n").await;
    assert_eq!((status, receipt["sessionId"].clone()), (200, Value::Null));

    let (status, problem) =
        api.voice_note_as("text/plain", &MessageId::mint().to_string(), NOTE_AT, vec![0xff, 0xfe]).await;
    assert_eq!((status, problem["description"].as_str()), (400, Some("body")));
    assert_eq!(api.call("GET", "/sessions", None).await.1, json!([]));
}

#[tokio::test]
async fn the_harness_settings_are_nested_as_in_the_configuration_and_a_save_applies_or_names_the_refused_key()
{
    let api = api();

    let (status, view) = api.call("GET", "/harness", None).await;
    assert_eq!(status, 200);
    assert_eq!(view["settings"]["context"]["window"], 16000);
    assert_eq!(view["settings"]["context"]["vault"], 250);
    assert_eq!(view["settings"]["context"]["recall"]["maxDistance"], 0.55);
    assert_eq!(view["settings"]["context"]["parts"]["threadSummaries"], true);
    assert_eq!(view["settings"]["connectors"]["webSearch"]["enabled"], false);
    assert_eq!(view["settings"]["mailAssist"]["summary"]["ttlDays"], 14);
    assert_eq!(view["settings"]["mailAssist"]["prefetch"], false);
    assert_eq!(view["unreachable"], json!([]));
    assert_eq!(
        view["atRestart"],
        json!(["place.zone", "connectors.gmail.enabled", "connectors.web_search.enabled"])
    );

    let (status, saved) = api
        .call(
            "PUT",
            "/harness",
            Some(json!({ "context": { "part5Floor": 2000, "parts": { "backstory": false } } })),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(saved["settings"]["context"]["part5Floor"], 2000);
    assert_eq!(saved["overridden"], json!(["context.part5_floor", "context.parts.backstory"]));

    let (status, problem) =
        api.call("PUT", "/harness", Some(json!({ "context": { "recall": { "maxDistance": 5 } } }))).await;
    assert_eq!(status, 400);
    assert_eq!(problem["code"], "invalid-setting");
    assert!(problem["description"].as_str().unwrap().starts_with("context.recall.max_distance:"));

    let (status, reset) = api.call("DELETE", "/harness", None).await;
    assert_eq!(status, 200);
    assert_eq!(reset["overridden"], json!([]));
    assert_eq!(reset["settings"]["context"]["part5Floor"], 1500);
}

#[tokio::test]
async fn a_harness_save_names_the_key_a_value_is_refused_for_or_the_path_of_a_value_of_the_wrong_type() {
    let api = api();
    let refused = |body: Value| {
        let api = &api;
        async move {
            let (status, problem) = api.call("PUT", "/harness", Some(body)).await;
            (
                status,
                problem["code"].as_str().map(String::from),
                problem["description"].as_str().map(String::from),
            )
        }
    };
    let setting =
        |description: &str| (400, Some("invalid-setting".to_string()), Some(description.to_string()));

    assert_eq!(
        refused(json!({ "context": { "recall": { "maxDistance": 5 } } })).await,
        setting("context.recall.max_distance: must be from 0 to 2")
    );
    assert_eq!(
        refused(json!({ "place": { "zone": "Mars/Base" } })).await,
        setting("place.zone: must be an IANA time zone, such as Europe/Athens")
    );
    let fields = |path: &str| (400, Some("invalid-fields".to_string()), Some(path.to_string()));
    assert_eq!(refused(json!({ "context": { "window": true } })).await, fields("context.window"));
    assert_eq!(refused(json!({ "context": { "window": [1] } })).await, fields("context.window"));
    assert_eq!(refused(json!({ "context": { "window": "20000" } })).await, fields("context.window"));
    assert_eq!(refused(json!({ "inference": true })).await, fields("inference"));
    assert_eq!(refused(json!([])).await.1.as_deref(), Some("invalid-fields"));
}

#[tokio::test]
async fn the_vault_routes_show_save_refuse_and_forget_the_users_vault() {
    let fakes = Fakes::new();
    fakes.vault.folder("/home/me/vault");
    let api = api_on(fakes);

    let (status, none) = api.call("GET", "/vault", None).await;
    assert_eq!(status, 200);
    assert_eq!(none, json!({ "writableFolder": "Assistant", "source": "NONE", "available": false }));

    let (status, saved) = api
        .call("PUT", "/vault", Some(json!({ "path": "/home/me/vault", "writableFolder": "Claude/" })))
        .await;
    assert_eq!(status, 200);
    assert_eq!(
        saved,
        json!({ "path": "/home/me/vault", "writableFolder": "Claude", "source": "SAVED", "available": true })
    );
    assert_eq!(api.call("GET", "/vault", None).await.1, saved);

    let (status, problem) = api.call("PUT", "/vault", Some(json!({ "path": "/nowhere" }))).await;
    assert_eq!((status, problem["code"].as_str()), (400, Some("vault-not-a-folder")));
    let (status, problem) =
        api.call("PUT", "/vault", Some(json!({ "path": "/home/me/vault", "writableFolder": "../x" }))).await;
    assert_eq!((status, problem["code"].as_str()), (400, Some("vault-writable-folder")));
    assert_eq!(api.call("GET", "/vault", None).await.1, saved);

    let (status, off) = api.call("PUT", "/vault", Some(json!({ "path": "" }))).await;
    assert_eq!(status, 200);
    assert_eq!(off, json!({ "writableFolder": "Assistant", "source": "SAVED", "available": false }));

    let (status, forgotten) = api.call("DELETE", "/vault", None).await;
    assert_eq!(status, 200);
    assert_eq!(forgotten["source"], "NONE");
}

#[tokio::test]
async fn a_round_run_from_the_client_writes_the_latest_developments_that_the_status_shows() {
    let fakes = Fakes::new();
    fakes.vault.folder("/home/me/vault");
    fakes.vault.put("Projects/House.md", "Offer due Friday\n- [ ] Call the notary", "2026-09-24T09:00:00Z");
    fakes.model.round_reply(Ok(BriefReply {
        brief: "The offer is due Friday; the notary waits for a call.".into(),
    }));
    let api = api_on(fakes);
    api.call("PUT", "/vault", Some(json!({ "path": "/home/me/vault" }))).await;
    let (_, before) = api.call("GET", "/rounds", None).await;
    assert_eq!(before, json!({ "enabled": false, "quiet": false }));

    let (status, run) = api.call("POST", "/rounds/run", None).await;

    assert_eq!(status, 200);
    assert_eq!((run["ran"].as_bool(), run["round"]["outcome"].as_str()), (Some(true), Some("BRIEFED")));
    assert_eq!(
        (run["round"]["notes"].as_u64(), run["round"]["tasks"].as_u64(), run["round"]["mails"].as_u64()),
        (Some(1), Some(1), Some(0))
    );
    let (status, after) = api.call("GET", "/rounds", None).await;
    assert_eq!(status, 200);
    assert_eq!(after["last"]["outcome"], "BRIEFED");
    assert_eq!(after["brief"]["text"], "The offer is due Friday; the notary waits for a call.");
    assert_eq!(
        (after["brief"]["fromMail"].as_bool(), after["brief"]["current"].as_bool()),
        (Some(false), Some(true))
    );
    assert!(after["brief"]["writtenAt"].is_string());
    let (_, again) = api.call("POST", "/rounds/run", None).await;
    assert_eq!(again["round"]["outcome"], "UNCHANGED");
    assert_eq!(api.call("GET", "/suggestions", None).await.0, 404);
}

#[tokio::test]
async fn a_matter_is_raised_answered_and_listed_as_closed() {
    let fakes = Fakes::new();
    let option = |label: &str, act: &str, days| DraftOption {
        label: label.into(),
        consequence: "So it goes.".into(),
        act: act.into(),
        days,
    };
    fakes.model.matters_reply(Ok(vec![DraftMatter {
        items: vec![1],
        title: "Renew the passport?".into(),
        options: vec![option("Done already", "complete_task", 0), option("Next week", "postpone_task", 7)],
        recommended: 1,
        ..DraftMatter::default()
    }]));
    let api = api_on(fakes);
    api.call("POST", "/tasks", Some(json!({ "title": "Renew the passport", "description": "" }))).await;
    let (_, empty) = api.call("GET", "/matters", None).await;
    assert_eq!(empty, json!({ "on": false, "matters": [] }));

    let (status, run) = api.call("POST", "/matters/sweep", None).await;
    assert_eq!((status, run["sweep"]["outcome"].as_str()), (200, Some("raised")));
    let (_, list) = api.call("GET", "/matters", None).await;
    let matter = &list["matters"][0];
    assert_eq!((matter["state"].as_str(), matter["recommended"].as_u64()), (Some("OPEN"), Some(1)));
    assert_eq!(matter["sources"][0]["kind"], "TASK");
    assert_eq!(
        (matter["options"][1]["act"].as_str(), matter["options"][1]["days"].as_u64()),
        (Some("POSTPONE_TASK"), Some(7))
    );
    let answer = format!("/matters/{}/answer", matter["id"].as_str().unwrap());

    let (status, problem) = api.call("POST", &answer, Some(json!({}))).await;
    assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")));
    let (status, _) = api.call("POST", &answer, Some(json!({ "option": -1 }))).await;
    assert_eq!(status, 400);
    let (status, closed) = api.call("POST", &answer, Some(json!({ "option": 0 }))).await;
    assert_eq!((status, closed["state"].as_str()), (200, Some("ANSWERED")));
    assert_eq!(closed["outcome"], "Marked the task as done.");
    let (status, problem) = api.call("POST", &answer, Some(json!({ "option": 0 }))).await;
    assert_eq!((status, problem["code"].as_str()), (409, Some("matter-closed")));
    assert_eq!(api.call("POST", "/matters/nonsense/dismiss", None).await.0, 404);
}

#[tokio::test]
async fn a_message_is_written_and_an_event_planned_from_a_matter() {
    let fakes = Fakes::new();
    let option = |label: &str, act: &str| DraftOption {
        label: label.into(),
        act: act.into(),
        ..DraftOption::default()
    };
    let draft = |title: &str, item| DraftMatter {
        items: vec![item],
        title: title.into(),
        options: vec![option("Ask the notary", "write_message"), option("Visit the notary", "plan_event")],
        ..DraftMatter::default()
    };
    fakes.model.matters_reply(Ok(vec![draft("Sign the deed?", 1), draft("See the deed first?", 2)]));
    let api = api_on(fakes);
    for title in ["Sign the deed", "See the deed"] {
        api.call("POST", "/tasks", Some(json!({ "title": title, "description": "" }))).await;
    }
    api.call("POST", "/matters/sweep", None).await;
    let (_, list) = api.call("GET", "/matters", None).await;
    let path = |index: usize, end: &str| {
        format!("/matters/{}/{end}", list["matters"][index]["id"].as_str().unwrap())
    };
    assert_eq!(list["matters"][0]["options"][0]["act"], "WRITE_MESSAGE");
    assert_eq!(list["matters"][0]["options"][1]["act"], "PLAN_EVENT");

    let (status, written) =
        api.call("POST", &path(0, "message"), Some(json!({ "option": 0, "text": "Before Friday" }))).await;
    assert_eq!(status, 200);
    assert!(!written["text"].as_str().unwrap().is_empty());
    for body in [json!({ "option": 1 }), json!({ "option": -1 }), json!({ "option": 9 })] {
        assert_eq!(api.call("POST", &path(0, "message"), Some(body)).await.0, 400);
    }
    assert_eq!(api.call("POST", "/matters/nonsense/message", Some(json!({ "option": 0 }))).await.0, 404);

    let (status, closed) =
        api.call("POST", &path(0, "answer"), Some(json!({ "option": 0, "message": "Hi there" }))).await;
    assert_eq!((status, closed["answerMessage"].as_str()), (200, Some("Hi there")));
    assert_eq!(api.call("POST", &path(0, "message"), Some(json!({ "option": 0 }))).await.0, 409);

    assert_eq!(api.call("POST", &path(1, "answer"), Some(json!({ "option": 1 }))).await.0, 400);
    let event = |end: &str| json!({ "option": 1, "event": { "start": "2030-03-05T09:00", "end": end, "allDay": false } });
    let (status, problem) = api.call("POST", &path(1, "answer"), Some(event("2030-03-05T08:00"))).await;
    assert_eq!((status, problem["code"].as_str()), (409, Some("matter-refused")));
    let (status, closed) = api.call("POST", &path(1, "answer"), Some(event("2030-03-05T10:00"))).await;
    assert_eq!((status, closed["state"].as_str()), (200, Some("ANSWERED")), "{closed}");
}

#[tokio::test]
async fn a_page_from_another_origin_cannot_start_a_round() {
    let api = trusting(&["http://localhost:[*]"]);
    let request = topcoat::router::request::Request::builder()
        .method("POST")
        .uri("/rounds/run")
        .header("origin", "https://evil.example")
        .header("sec-fetch-site", "cross-site")
        .header("content-type", "application/json")
        .body(Body::from("{}"))
        .unwrap();
    assert_eq!(api.router.handle(request).await.status().as_u16(), 403);
    assert!(api.fakes.model.round_prompts.lock().unwrap().is_empty());
}

mod sync {
    use super::*;
    use pa_domain::tasks::{RemoteProject, RemoteTask, TaskChanges};

    fn everything() -> TaskChanges {
        let project =
            |id: &str, name: &str| RemoteProject { id: id.into(), name: name.into(), archived: false };
        TaskChanges {
            everything: true,
            projects: vec![project("p1", "Shopping List"), project("p2", "Inbox")],
            tasks: vec![RemoteTask {
                id: "t1".into(),
                project_id: "p1".into(),
                parent: None,
                title: "Buy milk".into(),
                description: String::new(),
                done: false,
                due: None,
                repeats: None,
            }],
            next: "token-1".into(),
            ..TaskChanges::default()
        }
    }

    fn with_extension() -> Api {
        let api = api_on(Fakes::new().with_task_extension());
        let fake = api.fakes.task_extension.clone().unwrap();
        fake.read(everything());
        fake.read(everything());
        api
    }

    #[tokio::test]
    async fn the_sync_view_says_whether_a_token_is_set_and_lists_the_projects_with_the_choice() {
        let (_, without) = api().sync_view().await;
        assert_eq!(without["tokenSet"], false);
        assert_eq!(
            (without["connected"].clone(), without["changesApproved"].clone()),
            (json!(false), json!(false))
        );
        let api = with_extension();

        let (status, connected) = api.call("POST", "/sync/acme/connect", None).await;
        assert_eq!(status, 200);
        assert_eq!(connected["tokenSet"], true);
        assert_eq!(
            (connected["connected"].clone(), connected["changesApproved"].clone()),
            (json!(true), json!(true))
        );
        assert_eq!((connected["running"].clone(), connected["syncedAt"].clone()), (json!(true), json!(null)));
        api.services.sync.get("acme").unwrap().run().await;
        let (_, connected) = api.sync_view().await;
        assert_eq!(connected["running"], false);
        assert_eq!(connected["intervalMinutes"], 5);
        assert_eq!(connected["keepAll"], false);
        assert_eq!(connected["keptIds"], json!([]));
        assert_eq!(
            connected["projects"],
            json!([
                { "projectId": "p2", "name": "Inbox", "chosen": false },
                { "projectId": "p1", "name": "Shopping List", "chosen": false }
            ])
        );
        assert!(connected["syncedAt"].is_string());
        assert!(!connected.to_string().contains("token-1"));
        let (_, tasks) = api.call("GET", "/tasks", None).await;
        assert_eq!(tasks, json!([]));
    }

    #[tokio::test]
    async fn the_list_shows_every_task_extension_with_its_own_name_and_an_unknown_id_is_not_found() {
        let api = api_on(Fakes::new().with_task_extension().with_second_task_extension());

        let (status, list) = api.call("GET", "/sync", None).await;
        assert_eq!(status, 200);
        let shown: Vec<(&str, &str, bool)> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|v| {
                (v["id"].as_str().unwrap(), v["name"].as_str().unwrap(), v["tokenSet"].as_bool().unwrap())
            })
            .collect();
        assert_eq!(shown, [("acme", "Acme", true), ("bolt", "Bolt Tasks", true)]);

        let (status, connected) = api.call("POST", "/sync/bolt/connect", None).await;
        assert_eq!(
            (status, connected["name"].clone(), connected["connected"].clone()),
            (200, json!("Bolt Tasks"), json!(true))
        );
        let (_, list) = api.call("GET", "/sync", None).await;
        assert_eq!((list[0]["connected"].clone(), list[1]["connected"].clone()), (json!(false), json!(true)));

        let settings = json!({ "keepAll": true, "projectIds": [], "intervalMinutes": 5 });
        for (method, path, body) in [
            ("POST", "/sync/nope/connect", None),
            ("POST", "/sync/nope/disconnect", None),
            ("PUT", "/sync/nope/settings", Some(settings)),
            ("POST", "/sync/nope/run", None),
            ("PUT", "/sync/nope/token", Some(json!({ "token": "secret-value" }))),
            ("DELETE", "/sync/nope/token", None),
        ] {
            let (status, problem) = api.call(method, path, body).await;
            assert_eq!(
                (status, problem["code"].clone()),
                (404, json!("extension-not-found")),
                "{method} {path}"
            );
        }
    }

    #[tokio::test]
    async fn the_token_is_stored_and_removed_and_no_answer_shows_its_value() {
        let api = with_extension();
        let (status, view) = api.call("DELETE", "/sync/acme/token", None).await;
        assert_eq!((status, view["tokenSet"].clone()), (200, json!(false)));

        let (status, view) =
            api.call("PUT", "/sync/acme/token", Some(json!({ "token": "  secret-value\n" }))).await;
        assert_eq!((status, view["tokenSet"].clone()), (200, json!(true)));
        assert!(!view.to_string().contains("secret-value"));
        let (_, list) = api.call("GET", "/sync", None).await;
        assert_eq!(list[0]["tokenSet"], true);
        assert!(!list.to_string().contains("secret-value"));
        assert_eq!(
            pa_application::port::outbound::ExtensionStore::get(&*api.fakes.store, "acme", "token").unwrap(),
            Some("secret-value".to_string())
        );

        let (status, view) = api.call("DELETE", "/sync/acme/token", None).await;
        assert_eq!((status, view["tokenSet"].clone()), (200, json!(false)));
    }

    #[tokio::test]
    async fn a_blank_token_is_a_bad_request_and_changes_nothing() {
        let api = with_extension();
        for token in ["", "   \n"] {
            let (status, problem) =
                api.call("PUT", "/sync/acme/token", Some(json!({ "token": token }))).await;
            assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")));
        }
        let (_, view) = api.sync_view().await;
        assert_eq!(view["tokenSet"], true);
    }

    #[tokio::test]
    async fn a_token_that_is_not_a_string_is_refused_by_its_field_and_another_field_is_ignored() {
        let api = with_extension();
        api.call("DELETE", "/sync/acme/token", None).await;

        for body in [json!({ "token": 5 }), json!({ "token": null }), json!({})] {
            let (status, problem) = api.call("PUT", "/sync/acme/token", Some(body.clone())).await;
            assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")), "{body}");
        }
        let (status, problem) = api.call("PUT", "/sync/acme/token", Some(json!({ "token": 5 }))).await;
        assert_eq!((status, problem["description"].as_str()), (400, Some("token")));
        assert_eq!(api.sync_view().await.1["tokenSet"], false);
        let (status, view) =
            api.call("PUT", "/sync/acme/token", Some(json!({ "token": "secret-value", "extra": 1 }))).await;
        assert_eq!((status, view["tokenSet"].clone()), (200, json!(true)));
    }

    #[tokio::test]
    async fn the_token_cannot_be_replaced_or_removed_while_connected_and_disconnecting_keeps_it() {
        let api = with_extension();
        api.call("POST", "/sync/acme/connect", None).await;

        let (status, problem) = api.call("PUT", "/sync/acme/token", Some(json!({ "token": "other" }))).await;
        assert_eq!((status, problem["code"].as_str()), (409, Some("connected")));
        assert_eq!(problem["description"], "Disconnect before the token is replaced or removed.");
        let (status, problem) = api.call("DELETE", "/sync/acme/token", None).await;
        assert_eq!((status, problem["code"].as_str()), (409, Some("connected")));
        let (_, view) = api.sync_view().await;
        assert_eq!(view["tokenSet"], true);

        api.call("POST", "/sync/acme/disconnect", None).await;
        let (_, view) = api.sync_view().await;
        assert_eq!((view["connected"].clone(), view["tokenSet"].clone()), (json!(false), json!(true)));
        let (status, view) = api.call("DELETE", "/sync/acme/token", None).await;
        assert_eq!((status, view["tokenSet"].clone()), (200, json!(false)));
    }

    #[tokio::test]
    async fn an_answer_given_to_the_first_text_is_connected_but_does_not_approve_changes_until_confirmed_again()
     {
        use pa_application::port::outbound::SyncStore;
        use pa_domain::tasks::{ExtensionSettings, Kept};
        let api = with_extension();
        let old = ExtensionSettings {
            connected_at: Some("2026-11-18T08:00:00Z".parse().unwrap()),
            consent: None,
            kept: Kept::All,
            interval_minutes: 5,
        };
        api.fakes.store.save_extension_settings("acme", &old).unwrap();

        let (_, view) = api.sync_view().await;
        assert_eq!((view["connected"].clone(), view["changesApproved"].clone()), (json!(true), json!(false)));
        let (_, view) = api.call("POST", "/sync/acme/connect", None).await;
        assert_eq!((view["connected"].clone(), view["changesApproved"].clone()), (json!(true), json!(true)));
    }

    #[tokio::test]
    async fn connecting_with_no_token_is_a_conflict_and_saving_settings_while_not_connected_is_one_too() {
        let api = api();
        let (status, problem) = api.call("POST", "/sync/acme/connect", None).await;
        assert_eq!((status, problem["code"].as_str()), (409, Some("no-token")));

        let settings = json!({ "keepAll": true, "projectIds": [], "intervalMinutes": 5 });
        let (status, problem) = api.call("PUT", "/sync/acme/settings", Some(settings)).await;
        assert_eq!((status, problem["code"].as_str()), (409, Some("not-connected")));
    }

    #[tokio::test]
    async fn dropping_a_kept_project_with_no_choice_is_a_conflict_and_a_word_that_is_not_a_choice_is_a_bad_request()
     {
        let api = with_extension();
        api.call("POST", "/sync/acme/connect", None).await;
        api.services.sync.get("acme").unwrap().run().await;
        let keep = json!({ "keepAll": false, "projectIds": ["p1"], "intervalMinutes": 5 });
        api.call("PUT", "/sync/acme/settings", Some(keep)).await;
        api.services.sync.get("acme").unwrap().run().await;

        let drop = json!({ "keepAll": false, "projectIds": [], "intervalMinutes": 5 });
        let (status, problem) = api.call("PUT", "/sync/acme/settings", Some(drop.clone())).await;
        assert_eq!((status, problem["code"].as_str()), (409, Some("choice-needed")));
        let (_, view) = api.sync_view().await;
        assert_eq!(view["projects"].as_array().unwrap().iter().filter(|p| p["chosen"] == true).count(), 1);

        let mut bad = drop.clone();
        bad["unkept"] = json!("maybe");
        let (status, problem) = api.call("PUT", "/sync/acme/settings", Some(bad)).await;
        assert_eq!((status, problem), (400, json!({ "code": "invalid-fields", "description": "unkept" })));

        let remove = json!({ "keepAll": false, "intervalMinutes": 5, "unkept": "remove" });
        let (status, view) = api.call("PUT", "/sync/acme/settings", Some(remove)).await;
        assert_eq!((status, view["keptIds"].clone()), (200, json!([])));
        api.services.sync.get("acme").unwrap().run().await;
        let (_, tasks) = api.call("GET", "/tasks", None).await;
        assert_eq!(tasks, json!([]));
    }

    #[tokio::test]
    async fn saving_the_settings_answers_the_new_view_and_an_interval_out_of_range_is_a_bad_request() {
        let api = with_extension();
        api.call("POST", "/sync/acme/connect", None).await;
        api.services.sync.get("acme").unwrap().run().await;

        let settings = json!({ "keepAll": false, "projectIds": ["p1"], "intervalMinutes": 10 });
        let (status, _) = api.call("PUT", "/sync/acme/settings", Some(settings)).await;
        api.services.sync.get("acme").unwrap().run().await;
        let (_, view) = api.sync_view().await;

        assert_eq!(status, 200);
        assert_eq!((view["keepAll"].clone(), view["intervalMinutes"].clone()), (json!(false), json!(10)));
        let chosen: Vec<&str> = view["projects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["chosen"] == true)
            .map(|p| p["projectId"].as_str().unwrap())
            .collect();
        assert_eq!(chosen, ["p1"]);
        assert_eq!(view["keptIds"], json!(["p1"]));
        let (_, tasks) = api.call("GET", "/tasks", None).await;
        assert_eq!(tasks[0]["title"], "Buy milk");
        let bad = json!({ "keepAll": true, "projectIds": [], "intervalMinutes": 0 });
        let (status, problem) = api.call("PUT", "/sync/acme/settings", Some(bad)).await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")));
        for interval in [json!(-1), json!(u64::from(u32::MAX) + 1)] {
            let bad = json!({ "keepAll": true, "intervalMinutes": interval });
            let (status, problem) = api.call("PUT", "/sync/nope/settings", Some(bad)).await;
            assert_eq!(
                (status, problem),
                (400, json!({ "code": "invalid-fields", "description": "intervalMinutes" })),
                "{interval}"
            );
        }

        let (status, view) = api.call("POST", "/sync/acme/disconnect", None).await;
        assert_eq!((status, view["connected"].clone()), (200, json!(false)));
        let (status, _) = api.call("POST", "/sync/acme/run", None).await;
        assert_eq!(status, 200);
    }

    #[tokio::test]
    async fn after_erase_everything_the_view_still_names_the_kept_projects_so_a_save_of_the_interval_keeps_them()
     {
        let api = with_extension();
        api.call("POST", "/sync/acme/connect", None).await;
        api.services.sync.get("acme").unwrap().run().await;
        let keep = json!({ "keepAll": false, "projectIds": ["p1"], "intervalMinutes": 5 });
        api.call("PUT", "/sync/acme/settings", Some(keep)).await;
        api.services.sync.get("acme").unwrap().run().await;
        api.call("POST", "/personal-data/erase", Some(json!({ "confirmation": "ERASE" }))).await;

        let (_, view) = api.sync_view().await;
        assert_eq!((view["projects"].clone(), view["keptIds"].clone()), (json!([]), json!(["p1"])));
        let interval_only = json!({ "keepAll": false, "projectIds": view["keptIds"], "intervalMinutes": 10 });
        let (status, saved) = api.call("PUT", "/sync/acme/settings", Some(interval_only)).await;

        assert_eq!(
            (status, saved["keptIds"].clone(), saved["intervalMinutes"].clone()),
            (200, json!(["p1"]), json!(10))
        );
    }
}

/// What the routes that read their body through a request type of their own take and refuse: older clients keep
/// sending what they sent, and each refusal keeps its status.
mod request_bodies {
    use pa_application::testing::StubConnector;
    use pa_domain::model::AttachmentId;

    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-pixels-";

    async fn upload(api: &Api) -> String {
        let id = AttachmentId::mint().to_string();
        let request = topcoat::router::request::Request::builder()
            .method("PUT")
            .uri(format!("/attachments/{id}"))
            .header("content-type", "image/png")
            .header("attachment-name", "cat.png")
            .body(Body::from(PNG.to_vec()))
            .unwrap();
        assert_eq!(api.router.handle(request).await.status().as_u16(), 200);
        id
    }

    async fn post_text(api: &Api, path: &str, body: &str) -> (u16, Value) {
        let request = topcoat::router::request::Request::builder()
            .method("POST")
            .uri(path)
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = api.router.handle(request).await;
        let status = response.status().as_u16();
        let bytes = topcoat::router::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    async fn attachments_of(api: &Api, receipt: &Value) -> Value {
        let id = receipt["sessionId"].as_str().unwrap();
        let (_, session) = api.call("GET", &format!("/sessions/{id}"), None).await;
        session["messages"][0]["attachments"].clone()
    }

    #[tokio::test]
    async fn a_batch_is_taken_with_the_role_and_full_attachments_older_clients_send_and_with_ids_only() {
        let api = api();
        let (first, second) = (upload(&api).await, upload(&api).await);
        let stored = |id: &str| json!([{ "attachmentId": id, "name": "cat.png", "mediaType": "image/png", "size": PNG.len(), "kind": "IMAGE" }]);

        let (status, old) = api
            .call(
                "POST",
                "/messages",
                Some(json!({ "sessionId": null, "clientGroupRef": null, "messages": [{
                    "role": "USER", "messageId": MessageId::mint().to_string(), "authoredAt": "2026-09-24T10:00:00Z",
                    "text": "Look", "mode": null, "interrupted": null,
                    "attachments": [{ "attachmentId": first, "name": "x", "mediaType": "x/y", "size": 0, "kind": "FILE" }],
                }] })),
            )
            .await;
        assert_eq!(status, 200, "{old}");
        assert_eq!(attachments_of(&api, &old).await, stored(&first));

        let (status, new) = api
            .call(
                "POST",
                "/messages",
                Some(json!({ "messages": [{
                    "messageId": MessageId::mint().to_string(), "authoredAt": "2026-09-24T10:00:00Z", "text": "Look",
                    "attachments": [{ "attachmentId": second }],
                }] })),
            )
            .await;
        assert_eq!(status, 200, "{new}");
        assert_eq!(attachments_of(&api, &new).await, stored(&second));
    }

    #[tokio::test]
    async fn a_batch_names_every_malformed_id_and_refuses_a_time_that_is_not_rfc_3339() {
        let api = api();
        let message = |id: &str, at: &str, attachment: &str| json!({ "messages": [{ "messageId": id, "authoredAt": at, "text": "hi", "attachments": [{ "attachmentId": attachment }] }] });
        let valid = MessageId::mint().to_string();

        let (status, problem) =
            api.call("POST", "/messages", Some(message("m-1", "2026-09-24T10:00:00Z", "a-1"))).await;
        assert_eq!(
            (status, problem),
            (
                400,
                json!({ "code": "invalid-fields", "description": "messages[0].messageId, messages[0].attachments[0].attachmentId" })
            )
        );
        let (status, problem) =
            api.call("POST", "/messages", Some(message(&valid, "yesterday", &valid))).await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-authored-at")));
        let (status, problem) = api
            .call(
                "POST",
                "/messages",
                Some(json!({ "messages": [{ "messageId": valid, "authoredAt": "x" }] })),
            )
            .await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")), "{problem}");
    }

    #[tokio::test]
    async fn an_answer_to_an_approval_has_its_body_read_before_its_id_is_looked_up() {
        let api = api_on(Fakes::new().with_connector(StubConnector::new()));
        let unknown = format!("/approvals/{}/answer", MessageId::mint());

        let (status, _) = api.call("POST", "/approvals/nope/answer", Some(json!({ "choice": "ONCE" }))).await;
        assert_eq!(status, 404);
        let (status, problem) = api.call("POST", &unknown, Some(json!({ "choice": "NEVER" }))).await;
        assert_eq!((status, problem), (400, json!({ "code": "invalid-fields", "description": "choice" })));
        let (status, problem) =
            api.call("POST", &unknown, Some(json!({ "choice": "ONCE", "reason": 1 }))).await;
        assert_eq!((status, problem), (400, json!({ "code": "invalid-fields", "description": "reason" })));
        let (status, problem) =
            api.call("POST", &unknown, Some(json!({ "choice": "ONCE", "extra": 1 }))).await;
        assert_eq!((status, problem["code"].as_str()), (404, Some("approval-not-found")));
        let (status, _) = api.call("POST", "/approvals/nope/answer", Some(json!({}))).await;
        assert_eq!(status, 400);
        let (status, problem) = post_text(&api, &unknown, "not json").await;
        assert_eq!((status, problem["code"].as_str()), (400, Some("invalid-fields")));
    }

    #[tokio::test]
    async fn a_mail_act_refuses_an_unknown_choice_before_it_looks_for_the_mail() {
        let api = api();

        let (status, problem) =
            api.call("POST", "/mail/m1/archive", Some(json!({ "choice": "NEVER" }))).await;
        assert_eq!((status, problem), (400, json!({ "code": "invalid-fields", "description": "choice" })));
        for body in [json!({}), json!({ "choice": null }), json!({ "choice": "ONCE", "extra": 1 })] {
            let (status, problem) = api.call("POST", "/mail/m1/unarchive", Some(body.clone())).await;
            assert_eq!((status, problem["code"].as_str()), (424, Some("mail-unavailable")), "{body}");
        }
    }
}

/// What the types Wirespec 0.24.0 generates for Rust make of this backend's wire (PER-178).
/// Each test pins today's answer; one that flips means the emitter changed.
mod wirespec_wire {
    use pa_contract::model::assistant_role::AssistantRole;
    use pa_contract::model::context_settings::ContextSettings;
    use pa_contract::model::harness_settings::HarnessSettings;
    use pa_contract::model::harness_view::HarnessView;
    use pa_contract::model::instant::Instant;
    use pa_contract::model::message::Message;
    use pa_contract::model::message_id::MessageId as WireMessageId;
    use pa_contract::model::model_health::ModelHealth;
    use pa_contract::model::model_list::ModelList;
    use pa_contract::model::send_messages::SendMessages;
    use pa_contract::model::send_messages_receipt::SendMessagesReceipt;
    use pa_contract::model::session::Session;
    use pa_contract::model::session_summary::SessionSummary;
    use pa_contract::model::user_message_input::UserMessageInput;
    use pa_contract::model::user_role::UserRole;

    use super::*;

    fn batch() -> SendMessages {
        SendMessages {
            session_id: None,
            client_group_ref: None,
            messages: vec![UserMessageInput {
                message_id: WireMessageId { value: MessageId::mint().to_string() },
                authored_at: Instant { value: "2026-09-24T10:00:00+02:00".into() },
                text: "hi".into(),
                mode: None,
                attachments: None,
            }],
        }
    }

    #[tokio::test]
    async fn a_session_reads_its_reply_through_the_generated_message_union() {
        let api = api();
        let (_, receipt) = api.send(None, "hi").await;
        let id = receipt["sessionId"].as_str().unwrap().to_string();
        api.services.replies.idle(&SessionId(id.clone())).await;
        let (_, session) = api.call("GET", &format!("/sessions/{id}"), None).await;
        assert_eq!(session["messages"][1]["role"], "ASSISTANT", "{session}");

        let read = serde_json::from_value::<Session>(session.clone()).unwrap();

        assert!(matches!(&read.messages[0], Message::UserMessage(m) if m.role == UserRole::USER), "{read:?}");
        let Message::AssistantMessage(reply) = &read.messages[1] else { panic!("{read:?}") };
        assert_eq!(reply.role, AssistantRole::ASSISTANT);
        assert_eq!(reply.answers[0].value, session["messages"][0]["messageId"].as_str().unwrap());
        let (_, list) = api.call("GET", "/sessions", None).await;
        assert_eq!(serde_json::from_value::<Vec<SessionSummary>>(list).unwrap()[0].session_id.value, id);
    }

    #[tokio::test]
    async fn a_generated_batch_is_taken_with_its_absent_fields_sent_as_null() {
        let api = api();
        let sent = serde_json::to_value(batch()).unwrap();
        assert_eq!(sent["messages"][0]["attachments"], Value::Null);
        assert_eq!(sent["clientGroupRef"], Value::Null);

        let (status, receipt) = api.call("POST", "/messages", Some(sent)).await;

        assert_eq!(status, 200, "{receipt}");
        assert_eq!(serde_json::from_value::<SendMessagesReceipt>(receipt).unwrap().accepted.len(), 1);
    }

    #[tokio::test]
    async fn a_generated_partial_harness_save_sets_only_the_field_it_carries() {
        let api = api();
        let save = HarnessSettings {
            context: Some(ContextSettings { part5_floor: Some(2000), ..Default::default() }),
            ..Default::default()
        };

        let (status, view) = api.call("PUT", "/harness", Some(serde_json::to_value(save).unwrap())).await;

        assert_eq!(status, 200, "{view}");
        assert_eq!(view["settings"]["context"]["part5Floor"], 2000);
        assert_eq!(view["overridden"], json!(["context.part5_floor"]));
    }

    #[tokio::test]
    async fn the_leaf_views_read_as_the_generated_types() {
        let api = api();
        let (_, health) = api.call("GET", "/models/health", None).await;
        assert_eq!(serde_json::from_value::<ModelHealth>(health).unwrap().waiting, 0);
        let (_, view) = api.call("GET", "/harness", None).await;
        let view = serde_json::from_value::<HarnessView>(view).unwrap();
        assert_eq!(view.settings.context.unwrap().window, Some(16000));
        let (status, models) = api.call("GET", "/models", None).await;
        assert_eq!(status, 200, "{models}");
        serde_json::from_value::<ModelList>(models).unwrap();
    }
}

#[tokio::test]
async fn a_reply_lists_the_task_its_call_created_as_a_link() {
    let api = api();
    api.fakes.model.answer(Answer::Call("create_task".into(), r#"{"title":"Report"}"#.into()));
    api.fakes.model.answer(Answer::Text("Added.".into()));
    let (_, receipt) = api.send(None, "add the report").await;
    let id = receipt["sessionId"].as_str().unwrap().to_string();
    api.services.replies.idle(&SessionId(id.clone())).await;

    let (_, session) = api.call("GET", &format!("/sessions/{id}"), None).await;
    let (_, tasks) = api.call("GET", "/tasks", None).await;

    assert_eq!(
        session["messages"][1]["links"],
        json!([{ "kind": "TASK", "id": tasks[0]["taskId"], "title": "Report" }])
    );
}

#[tokio::test]
async fn the_undo_of_inform_answers_stays_when_the_text_cannot_be_removed_and_424_with_a_vault_word_when_the_vault_is_off()
 {
    let mut settings = Settings::default();
    settings.mail_inbox_run.enabled = true;
    settings.mail_assist.enabled = true;
    settings.vault = Some(pa_domain::vault::VaultChoice::new("/home/me/vault", None));
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.vault.folder("/home/me/vault");
    fakes.vault.put("Projects/Plan.md", "# Plan\n\nPapers.\n", "2026-09-20T10:00:00Z");
    fakes
        .model
        .proposal(Ok(pa_domain::mail::MailProposal::new(pa_domain::mail::ProposedAct::Inform, "News.")));
    let api = api_with(fakes, settings);
    api.call("POST", "/mail/runs", None).await;
    while api.call("GET", "/mail/runs/latest", None).await.1["running"] == json!(true) {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let inform = json!({ "note": "Projects/Plan.md", "text": "Viewing at 14:00.", "choice": "ONCE" });
    let (status, done) = api.call("POST", "/mail/runs/mails/m1/inform", Some(inform)).await;
    assert_eq!((status, done["status"].clone()), (200, json!("DONE")));

    api.fakes.vault.remove_folder("/home/me/vault");
    let (status, off) =
        api.call("POST", "/mail/runs/mails/m1/inform/undo", Some(json!({ "choice": "ONCE" }))).await;
    assert_eq!((status, off["code"].clone()), (424, json!("mail-unavailable")));
    assert!(!off["description"].as_str().unwrap().contains("mailbox"), "{off}");
    api.fakes.vault.folder("/home/me/vault");

    let edited = api.fakes.vault.get("Projects/Plan.md").unwrap().replace("Viewing at 14:00.", "My words.");
    api.fakes.vault.put("Projects/Plan.md", &edited, "2026-09-26T10:00:00Z");
    let (status, stays) =
        api.call("POST", "/mail/runs/mails/m1/inform/undo", Some(json!({ "choice": "ONCE" }))).await;
    assert_eq!((status, stays["status"].clone()), (200, json!("STAYS")));
    let shown: Value = serde_json::from_str(stays["arguments"].as_str().unwrap()).unwrap();
    assert_eq!(shown["note"], json!("Projects/Plan.md"));
    assert_eq!(api.fakes.vault.get("Projects/Plan.md").unwrap(), edited);
}

#[tokio::test]
async fn inform_on_a_row_whose_proposals_do_not_include_inform_is_refused_with_409_and_writes_nothing() {
    let mut settings = Settings::default();
    settings.mail_inbox_run.enabled = true;
    settings.mail_assist.enabled = true;
    settings.vault = Some(pa_domain::vault::VaultChoice::new("/home/me/vault", None));
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.vault.folder("/home/me/vault");
    fakes.vault.put("Projects/Plan.md", "# Plan\n\nPapers.\n", "2026-09-20T10:00:00Z");
    fakes
        .model
        .proposal(Ok(pa_domain::mail::MailProposal::new(pa_domain::mail::ProposedAct::Archive, "News.")));
    let api = api_with(fakes, settings);
    api.call("POST", "/mail/runs", None).await;
    while api.call("GET", "/mail/runs/latest", None).await.1["running"] == json!(true) {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let inform = json!({ "note": "Projects/Plan.md", "text": "Viewing at 14:00.", "choice": "ONCE" });

    let (status, refused) = api.call("POST", "/mail/runs/mails/m1/inform", Some(inform)).await;

    assert_eq!((status, refused["code"].clone()), (409, json!("mail-inform-refused")));
    assert_eq!(api.fakes.vault.get("Projects/Plan.md").as_deref(), Some("# Plan\n\nPapers.\n"));
}
