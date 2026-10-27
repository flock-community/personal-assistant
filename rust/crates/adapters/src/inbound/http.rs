//! The JSON API the React client speaks (`session.ws`), and the reply stream over a WebSocket at
//! `/sessions/{id}/stream`.

mod dto;

use pa_application::port::inbound::SendOutcome;
use pa_domain::model::SessionId;
use serde_json::{Value, json};
use tokio::sync::broadcast::error::RecvError;
use topcoat::Result;
use topcoat::context::{Cx, app_context};
use topcoat::router::content::Json;
use topcoat::router::content::websocket::{Message as Frame, WebSocketUpgrade};
use topcoat::router::response::Response;
use topcoat::router::{RouterBuilder, StatusCode, path_param, route};

use super::Inbound;
use dto::{OpenSessionRequest, SendMessagesDto};

mod params {
    topcoat::router::path_param!(pub id);
}

/// Registers the API's routes. The router's app context must hold an [`Inbound`].
pub fn routes(builder: RouterBuilder) -> RouterBuilder {
    builder
        .route(post_messages)
        .route(open_session)
        .route(list_sessions)
        .route(get_session)
        .route(close_session)
        .route(get_notebook)
        .route(get_audit)
        .route(reply_stream)
}

type JsonResponse = (StatusCode, Json<Value>);

fn ok(value: Value) -> JsonResponse {
    (StatusCode::OK, Json(value))
}

fn problem(status: StatusCode, code: &str, description: Option<String>) -> JsonResponse {
    (status, Json(json!({ "code": code, "description": description })))
}

fn inbound(cx: &Cx) -> &Inbound {
    app_context::<Inbound>(cx)
}

fn session_id(cx: &Cx) -> SessionId {
    SessionId(path_param::<params::Id>(cx).to_string())
}

/// The ack is a durable-write acknowledgement (ADR 0010); it does not wait for the reply (ADR 0011).
#[route(POST "/messages")]
async fn post_messages(cx: &Cx, Json(body): Json<SendMessagesDto>) -> Result<JsonResponse> {
    let command = match body.into_command() {
        Ok(command) => command,
        Err((code, description)) => return Ok(problem(StatusCode::BAD_REQUEST, code, Some(description))),
    };
    Ok(match inbound(cx).sessions.send(command).await? {
        SendOutcome::Accepted { session_id, accepted } => ok(json!({
            "sessionId": session_id.0,
            "accepted": accepted.iter().map(ToString::to_string).collect::<Vec<_>>(),
        })),
        SendOutcome::ClosedSession(id) => {
            problem(StatusCode::BAD_REQUEST, "session-closed", Some(format!("Session {id} is closed")))
        }
        SendOutcome::UnknownSession(id) => {
            problem(StatusCode::BAD_REQUEST, "unknown-session", Some(format!("No session with id {id}")))
        }
    })
}

/// The user opens a Session (ADR 0011); `onboarding` asks for the Onboarding Session.
#[route(POST "/sessions")]
async fn open_session(cx: &Cx, Json(body): Json<OpenSessionRequest>) -> Result<JsonResponse> {
    Ok(ok(dto::session(&inbound(cx).sessions.open(body.onboarding).await?)))
}

#[route(GET "/sessions")]
async fn list_sessions(cx: &Cx) -> Result<JsonResponse> {
    let listed = inbound(cx).sessions.list().await?;
    Ok(ok(Value::Array(listed.iter().map(dto::session_summary).collect())))
}

#[route(GET "/sessions/{id}")]
async fn get_session(cx: &Cx) -> Result<JsonResponse> {
    Ok(match inbound(cx).sessions.get(&session_id(cx)).await? {
        Some(view) => ok(dto::session(&view)),
        None => problem(StatusCode::NOT_FOUND, "session-not-found", None),
    })
}

/// Only the user closes a Session (ADR 0011). Closing twice keeps the first close time.
#[route(POST "/sessions/{id}/close")]
async fn close_session(cx: &Cx) -> Result<JsonResponse> {
    Ok(match inbound(cx).sessions.close(&session_id(cx)).await? {
        Some(view) => ok(dto::session(&view)),
        None => problem(StatusCode::NOT_FOUND, "session-not-found", None),
    })
}

#[route(GET "/notebook")]
async fn get_notebook(cx: &Cx) -> Result<JsonResponse> {
    Ok(ok(json!({ "markdown": inbound(cx).sessions.notebook().await? })))
}

#[route(GET "/audit")]
async fn get_audit(cx: &Cx) -> Result<JsonResponse> {
    let pages = inbound(cx).sessions.audit().await?;
    Ok(ok(json!({
        "pages": pages.iter().map(|p| json!({ "path": p.path, "title": p.title, "markdown": p.markdown })).collect::<Vec<_>>(),
    })))
}

/// The ReplyStream channel. A client that connects mid-reply gets a SNAPSHOT first; one that falls behind is closed
/// and reconnects. The router's origin policy refuses a handshake from a page of another origin.
#[route(GET "/sessions/{id}/stream")]
async fn reply_stream(cx: &Cx, upgrade: WebSocketUpgrade) -> Result<Response> {
    let mut subscription = inbound(cx).streams.subscribe(&session_id(cx));
    upgrade.on_upgrade(move |mut socket| async move {
        if let Some(snapshot) = subscription.snapshot.take()
            && socket.send(frame(&snapshot)).await.is_err()
        {
            return;
        }
        loop {
            tokio::select! {
                event = subscription.events.recv() => match event {
                    Ok(event) => {
                        if socket.send(frame(&event)).await.is_err() {
                            return;
                        }
                    }
                    Err(RecvError::Lagged(_)) | Err(RecvError::Closed) => {
                        tracing::debug!("closing a slow reply stream");
                        let _ = socket.close().await;
                        return;
                    }
                },
                incoming = socket.recv() => if incoming.is_none() {
                    return;
                },
            }
        }
    })
}

fn frame(event: &super::stream::ReplyEvent) -> Frame {
    Frame::text(serde_json::to_string(event).expect("a reply event serialises"))
}
