//! The HTTP contract of `contract/session.ws`. The leaf types come from `pa-contract`, which Wirespec generates; the
//! rest is written out by hand until the emitter can say what the wire says (docs/research/wirespec-rust-story.md):
//! `Message` is told apart by `role`, not a `type` tag, and an absent optional field is left out, not sent as null.

use std::any::{Any, TypeId};
use std::time::Duration;

use chrono::{DateTime, Local};
use reqwest::{Client, Response, Url};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use pa_contract::endpoint::list_mail::{self, ListMail};
use pa_contract::endpoint::list_models::{self, ListModels};
use pa_contract::model::assistant_name::AssistantName;
pub use pa_contract::model::audit_export::AuditExport;
pub use pa_contract::model::audit_page::AuditPage;
pub use pa_contract::model::calendar::Calendar;
pub use pa_contract::model::calendar_event::CalendarEvent;
pub use pa_contract::model::mail_assist::MailAssist;
#[cfg(test)]
pub use pa_contract::model::mail_draft::MailDraft;
pub use pa_contract::model::mail_labels::MailLabels;
pub use pa_contract::model::mail_list::MailList as MailListing;
pub use pa_contract::model::mail_message::MailMessage;
pub use pa_contract::model::mail_summary::MailSummary;
pub use pa_contract::model::mail_verdict_view::MailVerdictView as MailVerdict;
pub use pa_contract::model::memory_shortfall::MemoryShortfall;
pub use pa_contract::model::model_health::ModelHealth;
pub use pa_contract::model::model_list::ModelList;
use pa_contract::model::notebook::Notebook;
use pa_contract::model::problem::Problem;
pub use pa_contract::model::send_messages_receipt::SendMessagesReceipt as Receipt;
#[cfg(test)]
pub use pa_contract::model::{instant::Instant, message_id::MessageId, session_id::SessionId};
use pa_contract::wirespec::{
    BodyDeserializer, BodySerializer, Deserializer, ParamDeserializer, ParamSerializer, PathDeserializer,
    PathSerializer, RawRequest, Serialization, Serializer,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecalledFact {
    pub valid_from: String,
    pub statement: String,
}

/// Both sides of the `Message` union: `role` tells them apart, and a user Message has no answers or recalled Facts.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub role: Role,
    pub message_id: String,
    pub authored_at: String,
    pub text: String,
    #[serde(default)]
    pub answers: Vec<String>,
    #[serde(default)]
    pub recalled: Vec<RecalledFact>,
}

/// A `Session`, or a `SessionSummary` when `messages` is empty.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub session_id: String,
    pub opened_at: String,
    pub closed_at: Option<String>,
    pub thread: Option<String>,
    pub title: Option<String>,
    #[serde(default)]
    pub messages: Vec<Message>,
}

impl Session {
    pub fn is_open(&self) -> bool {
        self.closed_at.is_none()
    }

    /// The Session title; until the first Extraction gives one, the Thread (or "Session") and the time it opened.
    pub fn label(&self) -> String {
        match &self.title {
            Some(title) => title.clone(),
            None => format!("{} {}", self.thread.as_deref().unwrap_or("Session"), clock_of(&self.opened_at)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserMessage {
    pub role: Role,
    pub message_id: String,
    pub authored_at: String,
    pub text: String,
}

/// At most one of `session_id` and `client_group_ref`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendMessages {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_group_ref: Option<String>,
    pub messages: Vec<UserMessage>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ReplyKind {
    #[default]
    Snapshot,
    Delta,
    Done,
    Failed,
    /// The model asked for a Connector call that waits for the user's Approval (ADR 0020); the reply follows the answer.
    #[serde(rename = "APPROVAL_NEEDED")]
    ApprovalNeeded,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyStats {
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub window: i64,
    pub tokens_per_second: f64,
}

/// Why a reply FAILED (ADR 0052).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FailureReason {
    OutOfMemory,
    Other,
}

/// One frame of the ReplyStream channel (docs/spec/streaming.md).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyEvent {
    pub kind: ReplyKind,
    pub session_id: String,
    pub answers: Vec<String>,
    pub text: String,
    pub stats: ReplyStats,
    /// With FAILED: why.
    #[serde(default)]
    pub failure: Option<FailureReason>,
    /// With FAILED for OUT_OF_MEMORY: what did not fit.
    #[serde(default)]
    pub shortfall: Option<MemoryShortfall>,
}

pub fn parse_reply_event(frame: &str) -> Option<ReplyEvent> {
    serde_json::from_str(frame).ok()
}

/// HH:MM on this machine's clock; what the backend sent when it is not RFC 3339.
pub fn clock_of(at: &str) -> String {
    DateTime::parse_from_rfc3339(at)
        .map(|t| t.with_timezone(&Local).format("%H:%M").to_string())
        .unwrap_or_else(|_| at.to_string())
}

/// The socket a Session's replies stream on: the backend's URL with `ws` for `http`.
pub fn stream_url(base: &str, session_id: &str) -> Option<Url> {
    let mut url = endpoint(base, &["sessions", session_id, "stream"])?;
    let scheme = match url.scheme() {
        "http" => "ws",
        "https" => "wss",
        _ => return None,
    };
    url.set_scheme(scheme).ok()?;
    Some(url)
}

fn endpoint(base: &str, segments: &[&str]) -> Option<Url> {
    let mut url = Url::parse(base).ok()?;
    url.path_segments_mut().ok()?.pop_if_empty().extend(segments);
    Some(url)
}

#[derive(Clone)]
pub struct Backend {
    http: Client,
    base: String,
}

impl Backend {
    pub fn new(base: &str) -> Self {
        let http = Client::builder().connect_timeout(Duration::from_secs(2)).build().unwrap_or_default();
        Self { http, base: base.to_string() }
    }

    pub async fn open_session(&self, onboarding: bool) -> Result<Session, String> {
        let body = serde_json::json!({ "onboarding": onboarding });
        self.call(self.http.post(self.url(&["sessions"])?).json(&body)).await
    }

    pub async fn sessions(&self) -> Result<Vec<Session>, String> {
        self.call(self.http.get(self.url(&["sessions"])?)).await
    }

    pub async fn session(&self, id: &str) -> Result<Session, String> {
        self.call(self.http.get(self.url(&["sessions", id])?)).await
    }

    pub async fn close_session(&self, id: &str) -> Result<Session, String> {
        self.call(self.http.post(self.url(&["sessions", id, "close"])?)).await
    }

    pub async fn send(&self, batch: &SendMessages) -> Result<Receipt, String> {
        self.call(self.http.post(self.url(&["messages"])?).json(batch)).await
    }

    pub async fn notebook(&self) -> Result<String, String> {
        self.call::<Notebook>(self.http.get(self.url(&["notebook"])?)).await.map(|n| n.markdown)
    }

    pub async fn audit(&self) -> Result<Vec<AuditPage>, String> {
        self.call::<AuditExport>(self.http.get(self.url(&["audit"])?)).await.map(|a| a.pages)
    }

    pub async fn assistant_name(&self) -> Result<String, String> {
        let named: AssistantName = self.call(self.http.get(self.url(&["assistant"])?)).await?;
        Ok(named.name)
    }

    pub async fn rename_assistant(&self, name: &str) -> Result<String, String> {
        let body = serde_json::json!({ "name": name });
        let named: AssistantName =
            self.call(self.http.put(self.url(&["assistant", "name"])?).json(&body)).await?;
        Ok(named.name)
    }

    pub async fn models(&self) -> Result<ModelList, String> {
        self.send_raw(ListModels::to_raw_request(&Json, list_models::Request::new())).await
    }

    pub async fn switch_model(&self, name: &str) -> Result<ModelList, String> {
        let body = serde_json::json!({ "name": name });
        self.call(self.http.put(self.url(&["models", "current"])?).json(&body)).await
    }

    pub async fn model_health(&self) -> Result<ModelHealth, String> {
        self.call(self.http.get(self.url(&["models", "health"])?)).await
    }

    /// Asks for a failed reply again (ADR 0052). None when nothing was left to answer (409 nothing-to-retry).
    pub async fn retry_reply(&self, session_id: &str, answers: &[String]) -> Result<Option<Receipt>, String> {
        let body = serde_json::json!({ "answers": answers });
        match self.call(self.http.post(self.url(&["sessions", session_id, "retry"])?).json(&body)).await {
            Ok(receipt) => Ok(Some(receipt)),
            Err(e) if e.starts_with("nothing-to-retry") => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub async fn calendar(&self) -> Result<Calendar, String> {
        self.call(self.http.get(self.url(&["calendar"])?)).await
    }

    /// A page of the mail matching a Gmail `query`; the inbox when it is blank. `after` is the `next` of the page before.
    pub async fn mail(&self, query: &str, after: Option<&str>) -> Result<MailListing, String> {
        let q = Some(query.trim()).filter(|q| !q.is_empty()).map(str::to_string);
        self.send_raw(ListMail::to_raw_request(&Json, list_mail::Request::new(q, after.map(str::to_string))))
            .await
    }

    #[allow(dead_code)]
    pub async fn mail_labels(&self) -> Result<MailLabels, String> {
        self.call(self.http.get(self.url(&["mail", "labels"])?)).await
    }

    pub async fn mail_message(&self, id: &str) -> Result<MailMessage, String> {
        self.call(self.http.get(self.url(&["mail", id])?)).await
    }

    /// What is stored for the mail; no model call.
    pub async fn mail_assist(&self, id: &str) -> Result<MailAssist, String> {
        self.call(self.http.get(self.url(&["mail", id, "assist"])?)).await
    }

    /// Opens a new Session with the mail attached (ADR 0058).
    pub async fn discuss_mail(&self, id: &str) -> Result<Session, String> {
        self.call(self.http.post(self.url(&["mail", id, "discuss"])?)).await
    }

    /// Sends a request the generated endpoint built. The endpoint's own `from_raw_response` is not used: it panics on
    /// a status the contract does not list (a proxy's 502) and on a body that does not parse.
    async fn send_raw<T: DeserializeOwned>(&self, raw: RawRequest) -> Result<T, String> {
        let segments: Vec<&str> = raw.path.iter().map(String::as_str).collect();
        let mut url = self.url(&segments)?;
        for (name, values) in &raw.queries {
            for value in values {
                url.query_pairs_mut().append_pair(name, value);
            }
        }
        let method = reqwest::Method::from_bytes(raw.method.as_bytes()).map_err(|e| e.to_string())?;
        let mut request = self.http.request(method, url);
        if let Some(body) = raw.body {
            request = request.header("content-type", "application/json").body(body);
        }
        self.call(request).await
    }

    fn url(&self, segments: &[&str]) -> Result<Url, String> {
        endpoint(&self.base, segments).ok_or_else(|| format!("not a backend URL: {}", self.base))
    }

    async fn call<T: DeserializeOwned>(&self, request: reqwest::RequestBuilder) -> Result<T, String> {
        let response =
            request.send().await.map_err(|_| format!("the backend at {} does not answer", self.base))?;
        decode(response).await
    }
}

/// The JSON Wirespec's generated endpoints serialize with. Every method is infallible in the generated traits, so a
/// path or parameter that does not parse panics; only the request side is used here, where that cannot happen.
struct Json;

impl BodySerializer for Json {
    fn serialize_body<T: Serialize + 'static>(&self, t: &T, _: TypeId) -> Vec<u8> {
        serde_json::to_vec(t).unwrap_or_default()
    }
}

impl BodyDeserializer for Json {
    fn deserialize_body<T: DeserializeOwned + 'static>(&self, raw: &[u8], _: TypeId) -> T {
        serde_json::from_slice(raw).expect("a body the contract describes")
    }
}

impl PathSerializer for Json {
    fn serialize_path<T: std::fmt::Display>(&self, t: &T, _: TypeId) -> String {
        t.to_string()
    }
}

impl PathDeserializer for Json {
    fn deserialize_path<T: std::str::FromStr>(&self, raw: &str, _: TypeId) -> T
    where
        T::Err: std::fmt::Debug,
    {
        raw.parse().expect("a path segment the contract describes")
    }
}

/// shortcut: only String parameters, which is all the endpoints the terminal client calls through Json take.
impl ParamSerializer for Json {
    fn serialize_param<T: 'static>(&self, value: &T, _: TypeId) -> Vec<String> {
        (value as &dyn Any).downcast_ref::<String>().map(|s| vec![s.clone()]).unwrap_or_default()
    }
}

impl ParamDeserializer for Json {
    fn deserialize_param<T: 'static>(&self, values: &[String], _: TypeId) -> T {
        let first: Box<dyn Any> = Box::new(values.first().cloned().unwrap_or_default());
        *first.downcast::<T>().expect("a String parameter")
    }
}

impl Serializer for Json {}
impl Deserializer for Json {}
impl Serialization for Json {}

/// A 5xx says the request failed, not what the backend thinks of it: a proxy in front of a sleeping laptop answers 502.
async fn decode<T: DeserializeOwned>(response: Response) -> Result<T, String> {
    let status = response.status();
    let body = response.text().await.map_err(|e| e.to_string())?;
    if status.is_server_error() {
        return Err(format!("the backend failed the request (HTTP {})", status.as_u16()));
    }
    if !status.is_success() {
        return Err(problem(&body)
            .unwrap_or_else(|| format!("the backend refused the request (HTTP {})", status.as_u16())));
    }
    serde_json::from_str(&body).map_err(|e| format!("unexpected answer from the backend: {e}"))
}

fn problem(body: &str) -> Option<String> {
    let p: Problem = serde_json::from_str(body).ok()?;
    Some(match p.description {
        Some(d) => format!("{}: {d}", p.code),
        None => p.code,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_reads_both_kinds_of_message_and_null_fields() {
        let json = r#"{
            "sessionId": "s-1", "openedAt": "2026-10-25T09:00:00Z", "closedAt": null, "thread": null, "title": null,
            "messages": [
                {"role": "USER", "messageId": "m-1", "authoredAt": "2026-10-25T09:01:00Z", "text": "I bike to work"},
                {"role": "ASSISTANT", "messageId": "m-2", "authoredAt": "2026-10-25T09:01:05Z", "text": "Why?",
                 "answers": ["m-1"], "recalled": [{"validFrom": "2026-01-01T00:00:00Z", "statement": "I live in Utrecht"}]}
            ]
        }"#;
        let session: Session = serde_json::from_str(json).unwrap();
        assert!(session.is_open());
        assert_eq!(session.messages[0].role, Role::User);
        assert!(session.messages[0].answers.is_empty());
        assert_eq!(session.messages[1].answers, vec!["m-1"]);
        assert_eq!(session.messages[1].recalled[0].statement, "I live in Utrecht");
    }

    #[test]
    fn a_summary_has_no_messages() {
        let json = r#"[{"sessionId": "s-2", "openedAt": "x", "closedAt": "y", "thread": "Work", "title": "Pay rise"}]"#;
        let list: Vec<Session> = serde_json::from_str(json).unwrap();
        assert!(!list[0].is_open() && list[0].messages.is_empty());
        assert_eq!(list[0].label(), "Pay rise");
    }

    #[test]
    fn an_untitled_session_is_labelled_by_thread_and_time() {
        let s = Session { thread: Some("Work".into()), opened_at: "x".into(), ..Default::default() };
        assert_eq!(s.label(), "Work x");
        assert_eq!(Session { opened_at: "x".into(), ..Default::default() }.label(), "Session x");
    }

    #[test]
    fn a_batch_leaves_out_the_absent_group() {
        let batch = SendMessages {
            session_id: Some("s-1".into()),
            client_group_ref: None,
            messages: vec![UserMessage {
                role: Role::User,
                message_id: "m".into(),
                authored_at: "t".into(),
                text: "hi".into(),
            }],
        };
        assert_eq!(
            serde_json::to_value(&batch).unwrap(),
            serde_json::json!({"sessionId": "s-1", "messages": [
                {"role": "USER", "messageId": "m", "authoredAt": "t", "text": "hi"}
            ]})
        );
    }

    #[test]
    fn reply_frames_parse_and_garbage_is_dropped() {
        let frame = r#"{"kind": "DELTA", "sessionId": "s", "answers": ["m"], "text": "Wh",
            "stats": {"promptTokens": 800, "completionTokens": 1, "window": 16000, "tokensPerSecond": 23.4}}"#;
        let event = parse_reply_event(frame).unwrap();
        assert_eq!((event.kind, event.text.as_str()), (ReplyKind::Delta, "Wh"));
        assert_eq!(event.stats.window, 16000);
        assert!(parse_reply_event("{}").is_none());
    }

    #[test]
    fn a_frame_that_asks_for_an_approval_parses() {
        let frame = r#"{"kind": "APPROVAL_NEEDED", "sessionId": "s", "answers": ["m"], "text": "",
            "stats": {"promptTokens": 0, "completionTokens": 0, "window": 0, "tokensPerSecond": 0.0},
            "approval": {"approvalId": "a1", "tool": "search_messages"}}"#;
        assert_eq!(parse_reply_event(frame).unwrap().kind, ReplyKind::ApprovalNeeded);
    }

    #[test]
    fn a_frame_that_failed_for_memory_carries_the_shortfall() {
        let frame = r#"{"kind": "FAILED", "sessionId": "s", "answers": ["m"], "text": "",
            "stats": {"promptTokens": 0, "completionTokens": 0, "window": 0, "tokensPerSecond": 0.0},
            "failure": "OUT_OF_MEMORY",
            "shortfall": {"model": "gemma", "modelGb": 15.0, "ceilingGb": 14.64, "fits": ["small"],
                          "sizeUnknown": [], "at": "2026-11-06T13:44:25Z"}}"#;
        let event = parse_reply_event(frame).unwrap();
        assert_eq!(event.failure, Some(FailureReason::OutOfMemory));
        let shortfall = event.shortfall.unwrap();
        assert_eq!(
            (shortfall.model.as_str(), shortfall.model_gb, shortfall.ceiling_gb),
            ("gemma", Some(15.0), Some(14.64))
        );
        assert_eq!(shortfall.fits, vec!["small"]);
        let plain = r#"{"kind": "FAILED", "sessionId": "s", "answers": [], "text": "",
            "stats": {"promptTokens": 0, "completionTokens": 0, "window": 0, "tokensPerSecond": 0.0}}"#;
        assert_eq!(parse_reply_event(plain).unwrap().failure, None);
    }

    #[test]
    fn model_health_reads_with_and_without_a_shortfall() {
        let health: ModelHealth = serde_json::from_str(r#"{"shortfall": null, "waiting": 0}"#).unwrap();
        assert!(health.shortfall.is_none());
        let health: ModelHealth = serde_json::from_str(
            r#"{"shortfall": {"model": "gemma", "modelGb": null, "ceilingGb": null, "fits": [], "sizeUnknown": ["q"], "at": "x"}, "waiting": 3}"#,
        )
        .unwrap();
        assert_eq!(health.waiting, 3);
        assert_eq!(health.shortfall.unwrap().size_unknown, vec!["q"]);
    }

    #[test]
    fn the_stream_lives_beside_the_api() {
        assert_eq!(
            stream_url("http://127.0.0.1:8080", "s 1").unwrap().as_str(),
            "ws://127.0.0.1:8080/sessions/s%201/stream"
        );
        assert_eq!(
            stream_url("https://box.tail.ts.net/", "s").unwrap().as_str(),
            "wss://box.tail.ts.net/sessions/s/stream"
        );
        assert!(stream_url("not a url", "s").is_none());
    }

    #[test]
    fn a_problem_reads_as_code_and_description() {
        assert_eq!(
            problem(r#"{"code": "session-closed", "description": "Session s is closed"}"#).as_deref(),
            Some("session-closed: Session s is closed")
        );
        assert_eq!(
            problem(r#"{"code": "session-not-found", "description": null}"#).as_deref(),
            Some("session-not-found")
        );
        assert_eq!(problem("<html>"), None);
    }

    #[test]
    fn a_model_list_reads_current_and_available_models() {
        let json = r#"{"current": "gemma-4", "available": ["gemma-4", "qwen3"]}"#;
        let list: ModelList = serde_json::from_str(json).unwrap();
        assert_eq!(list.current.as_deref(), Some("gemma-4"));
        assert_eq!(list.available, vec!["gemma-4", "qwen3"]);
        let json = r#"{"current": null, "available": ["gemma-4"]}"#;
        let list: ModelList = serde_json::from_str(json).unwrap();
        assert!(list.current.is_none());
    }

    #[test]
    fn a_mail_page_reads_its_next_token_and_the_cap_and_a_message_its_body() {
        let page: MailListing = serde_json::from_str(
            r#"{"configured":true,"messages":[{"id":"m1","from":"A <a@x.nl>","subject":"Hi","date":"d","snippet":"s"}],"next":null,"capped":true}"#,
        )
        .unwrap();
        assert_eq!((page.messages[0].id.as_str(), page.next, page.capped), ("m1", None, true));
        let mail: MailMessage = serde_json::from_str(
            r#"{"id":"m1","from":"A","to":"B","subject":"Hi","date":"d","body":"Hello","truncated":false}"#,
        )
        .unwrap();
        assert_eq!(mail.body, "Hello");
        let assist: MailAssist = serde_json::from_str(
            r#"{"summary":null,"verdict":{"spamOrPhishing":false,"assistantInstructions":true,"auth":"pass","authDomain":null,"reason":"r"},"draft":{"body":"b","keptUntil":"2026-11-25T10:00:00Z"}}"#,
        )
        .unwrap();
        assert!(assist.summary.is_none() && assist.verdict.unwrap().assistant_instructions);
        assert_eq!(assist.draft.unwrap().kept_until.value, "2026-11-25T10:00:00Z");
        let labels: MailLabels = serde_json::from_str(r#"{"configured":false,"labels":[]}"#).unwrap();
        assert!(!labels.configured && labels.labels.is_empty());
    }

    #[test]
    fn a_calendar_reads_its_events_and_an_absent_list() {
        let json = r#"{"configured": true, "events": [{"title": "Dentist", "start": "2026-10-27T14:00:00+01:00", "end": "2026-10-27T15:00:00+01:00", "allDay": false, "location": null}]}"#;
        let calendar: Calendar = serde_json::from_str(json).unwrap();
        assert_eq!(calendar.events.unwrap()[0].start.value, "2026-10-27T14:00:00+01:00");
        let calendar: Calendar = serde_json::from_str(r#"{"configured": false, "events": null}"#).unwrap();
        assert!(!calendar.configured && calendar.events.is_none());
    }

    #[test]
    fn the_generated_endpoint_builds_the_mail_request_and_leaves_out_an_absent_query() {
        let raw = ListMail::to_raw_request(&Json, list_mail::Request::new(None, Some("p2".into())));
        assert_eq!((raw.method.as_str(), raw.path.as_slice()), ("GET", ["mail".to_string()].as_slice()));
        assert_eq!(raw.queries["q"], Vec::<String>::new());
        assert_eq!(raw.queries["after"], vec!["p2"]);
        assert!(raw.body.is_none());
    }

    #[test]
    fn clock_falls_back_to_what_was_sent() {
        assert_eq!(clock_of("yesterday"), "yesterday");
        assert_eq!(clock_of("2026-10-25T09:01:00Z").len(), 5);
    }
}
