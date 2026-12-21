//! The HTTP contract of `contract/session.ws`, through the types Wirespec generates in `pa-contract`.

use std::collections::HashMap;
use std::time::Duration;

use chrono::{DateTime, Local};
use reqwest::{Client, Response, Url};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio_tungstenite::tungstenite::handshake::client::Response as HandshakeResponse;

use pa_contract::Wire;
use pa_contract::endpoint::open_reply_stream::{self, OpenReplyStream};
use pa_contract::model::approval_request::ApprovalRequest;
use pa_contract::model::assistant_name::AssistantName;
pub use pa_contract::model::audit_export::AuditExport;
pub use pa_contract::model::audit_page::AuditPage;
pub use pa_contract::model::calendar::Calendar;
pub use pa_contract::model::calendar_event::CalendarEvent;
pub use pa_contract::model::failure_reason::FailureReason;
pub use pa_contract::model::mail_assist::MailAssist;
#[cfg(test)]
pub use pa_contract::model::mail_draft::MailDraft;
pub use pa_contract::model::mail_labels::MailLabels;
pub use pa_contract::model::mail_list::MailList as MailListing;
pub use pa_contract::model::mail_message::MailMessage;
pub use pa_contract::model::mail_summary::MailSummary;
pub use pa_contract::model::mail_verdict_view::MailVerdictView as MailVerdict;
pub use pa_contract::model::memory_shortfall::MemoryShortfall;
pub use pa_contract::model::message::Message;
pub use pa_contract::model::model_health::ModelHealth;
pub use pa_contract::model::model_list::ModelList;
use pa_contract::model::notebook::Notebook;
use pa_contract::model::problem::Problem;
pub use pa_contract::model::reply_event::ReplyEvent;
pub use pa_contract::model::reply_event_kind::ReplyEventKind;
pub use pa_contract::model::reply_stats::ReplyStats;
#[cfg(test)]
pub use pa_contract::model::role::Role as Sender;
pub use pa_contract::model::send_messages::SendMessages;
pub use pa_contract::model::send_messages_receipt::SendMessagesReceipt as Receipt;
pub use pa_contract::model::session::Session;
use pa_contract::model::session_id::SessionId as WireSessionId;
pub use pa_contract::model::session_summary::SessionSummary;
#[cfg(test)]
pub use pa_contract::model::user_message::UserMessage;
pub use pa_contract::model::user_message_input::UserMessageInput;
#[cfg(test)]
pub use pa_contract::model::{
    assistant_message::AssistantMessage, instant::Instant, message_id::MessageId,
    recalled_fact::RecalledFact, session_id::SessionId,
};
use pa_contract::wirespec::RawResponse;

/// What the Session list shows of a Session, whole or as `ListSessions` sums it up.
pub trait Heading {
    fn id(&self) -> &str;

    fn is_open(&self) -> bool;

    /// The Session title; until the first Extraction gives one, the Thread (or "Session") and the time it opened.
    fn label(&self) -> String;
}

fn label(title: Option<&str>, thread: Option<&str>, opened_at: &str) -> String {
    match title {
        Some(title) => title.to_string(),
        None => format!("{} {}", thread.unwrap_or("Session"), clock_of(opened_at)),
    }
}

impl Heading for Session {
    fn id(&self) -> &str {
        &self.session_id.value
    }

    fn is_open(&self) -> bool {
        self.closed_at.is_none()
    }

    fn label(&self) -> String {
        label(self.title.as_deref(), self.thread.as_deref(), &self.opened_at.value)
    }
}

impl Heading for SessionSummary {
    fn id(&self) -> &str {
        &self.session_id.value
    }

    fn is_open(&self) -> bool {
        self.closed_at.is_none()
    }

    fn label(&self) -> String {
        label(self.title.as_deref(), self.thread.as_deref(), &self.opened_at.value)
    }
}

/// A frame the client cannot read is skipped, as the stream is a view: what is stored arrives with the next poll. The
/// client shows no Approval card, so a request it cannot read is left out rather than costing it the event.
pub fn parse_reply_event(frame: &str) -> Option<ReplyEvent> {
    let mut event: Value = serde_json::from_str(frame).ok()?;
    if let Some(approval) = event.get_mut("approval")
        && ApprovalRequest::deserialize(&*approval).is_err()
    {
        *approval = Value::Null;
    }
    ReplyEvent::deserialize(event).ok()
}

/// HH:MM on this machine's clock; what the backend sent when it is not RFC 3339.
pub fn clock_of(at: &str) -> String {
    DateTime::parse_from_rfc3339(at)
        .map(|t| t.with_timezone(&Local).format("%H:%M").to_string())
        .unwrap_or_else(|_| at.to_string())
}

/// The socket a Session's replies stream on: OpenReplyStream's path under the backend's URL, with `ws` for `http`.
pub fn stream_url(base: &str, session_id: &str) -> Option<Url> {
    let request = open_reply_stream::Request::new(WireSessionId { value: session_id.to_string() });
    let path = OpenReplyStream::to_raw_request(&Wire, request).path;
    let mut url = Url::parse(base).ok()?;
    url.set_path(&format!("{}/{}", url.path().trim_end_matches('/'), path.join("/")));
    let scheme = match url.scheme() {
        "http" => "ws",
        "https" => "wss",
        _ => return None,
    };
    url.set_scheme(scheme).ok()?;
    Some(url)
}

/// The backend refused the handshake as OpenReplyStream says it does when the Session is gone, so reconnecting is
/// pointless.
pub fn stream_refused(response: &HandshakeResponse) -> bool {
    let raw = RawResponse {
        status_code: response.status().as_u16().into(),
        headers: HashMap::new(),
        body: response.body().clone(),
    };
    matches!(OpenReplyStream::from_raw_response(&Wire, raw), Ok(open_reply_stream::Response::Response404(_)))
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

    pub async fn sessions(&self) -> Result<Vec<SessionSummary>, String> {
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
        let notebook = self.call::<Notebook>(self.http.get(self.url(&["notebook"])?)).await?;
        Ok(notebook.pages.iter().fold(notebook.markdown, |text, page| format!("{text}\n{}\n", page.markdown)))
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
        self.call(self.http.get(self.url(&["models"])?)).await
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

    /// Stops the reply being written in the Session; nothing running is fine.
    pub async fn cancel_reply(&self, session_id: &str) -> Result<(), String> {
        self.answer(self.http.post(self.url(&["sessions", session_id, "cancel"])?)).await.map(|_| ())
    }

    pub async fn calendar(&self) -> Result<Calendar, String> {
        self.call(self.http.get(self.url(&["calendar"])?)).await
    }

    /// A page of the mail matching a Gmail `query`; the inbox when it is blank. `after` is the `next` of the page before.
    pub async fn mail(&self, query: &str, after: Option<&str>) -> Result<MailListing, String> {
        let mut url = self.url(&["mail"])?;
        {
            let mut pairs = url.query_pairs_mut();
            if !query.trim().is_empty() {
                pairs.append_pair("q", query.trim());
            }
            if let Some(after) = after {
                pairs.append_pair("after", after);
            }
        }
        self.call(self.http.get(url)).await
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

    fn url(&self, segments: &[&str]) -> Result<Url, String> {
        endpoint(&self.base, segments).ok_or_else(|| format!("not a backend URL: {}", self.base))
    }

    async fn call<T: DeserializeOwned>(&self, request: reqwest::RequestBuilder) -> Result<T, String> {
        let body = self.answer(request).await?;
        serde_json::from_str(&body).map_err(|e| format!("unexpected answer from the backend: {e}"))
    }

    async fn answer(&self, request: reqwest::RequestBuilder) -> Result<String, String> {
        let response =
            request.send().await.map_err(|_| format!("the backend at {} does not answer", self.base))?;
        success(response).await
    }
}

/// A 5xx says the request failed, not what the backend thinks of it: a proxy in front of a sleeping laptop answers 502.
async fn success(response: Response) -> Result<String, String> {
    let status = response.status();
    let body = response.text().await.map_err(|e| e.to_string())?;
    if status.is_server_error() {
        return Err(format!("the backend failed the request (HTTP {})", status.as_u16()));
    }
    if !status.is_success() {
        return Err(problem(&body)
            .unwrap_or_else(|| format!("the backend refused the request (HTTP {})", status.as_u16())));
    }
    Ok(body)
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
    use tokio_tungstenite::tungstenite::http;

    use super::*;

    #[test]
    fn a_session_reads_both_kinds_of_message_and_null_fields() {
        let json = r#"{
            "sessionId": "s-1", "openedAt": "2026-10-25T09:00:00Z", "closedAt": null, "thread": null, "title": null,
            "messages": [
                {"role": "USER", "messageId": "m-1", "authoredAt": "2026-10-25T09:01:00Z", "text": "I bike to work"},
                {"role": "ASSISTANT", "messageId": "m-2", "authoredAt": "2026-10-25T09:01:05Z", "text": "Why?",
                 "answers": ["m-1"], "recalled": [{"validFrom": "2026-01-01T00:00:00Z", "statement": "I live in Utrecht"}],
                 "links": []}
            ]
        }"#;
        let session: Session = serde_json::from_str(json).unwrap();
        assert!(session.is_open());
        assert!(matches!(&session.messages[0], Message::UserMessage(m) if m.text == "I bike to work"));
        let Message::AssistantMessage(reply) = &session.messages[1] else {
            panic!("{:?}", session.messages[1])
        };
        assert_eq!(reply.answers[0].value, "m-1");
        assert_eq!(reply.recalled[0].statement, "I live in Utrecht");
    }

    #[test]
    fn the_session_list_reads_as_summaries() {
        let json = r#"[{"sessionId": "s-2", "openedAt": "x", "closedAt": "y", "thread": "Work", "title": "Pay rise",
            "lastActivityAt": "z"}]"#;
        let list: Vec<SessionSummary> = serde_json::from_str(json).unwrap();
        assert!(!list[0].is_open());
        assert_eq!((list[0].id(), list[0].label()), ("s-2", "Pay rise".to_string()));
    }

    #[test]
    fn an_untitled_session_is_labelled_by_thread_and_time() {
        let s = Session {
            thread: Some("Work".into()),
            opened_at: Instant { value: "x".into() },
            ..Default::default()
        };
        assert_eq!(s.label(), "Work x");
        let summary = SessionSummary { opened_at: Instant { value: "x".into() }, ..Default::default() };
        assert_eq!(summary.label(), "Session x");
    }

    #[test]
    fn a_batch_sends_the_absent_group_mode_and_attachments_as_null() {
        let batch = SendMessages {
            session_id: Some(SessionId { value: "s-1".into() }),
            client_group_ref: None,
            messages: vec![UserMessageInput {
                message_id: MessageId { value: "m".into() },
                authored_at: Instant { value: "t".into() },
                text: "hi".into(),
                mode: None,
                attachments: None,
            }],
        };
        assert_eq!(
            serde_json::to_value(&batch).unwrap(),
            serde_json::json!({"sessionId": "s-1", "clientGroupRef": null, "messages": [
                {"messageId": "m", "authoredAt": "t", "text": "hi", "mode": null, "attachments": null}
            ]})
        );
    }

    #[test]
    fn reply_frames_parse_and_garbage_is_dropped() {
        let frame = r#"{"kind": "DELTA", "sessionId": "s", "answers": ["m"], "text": "Wh",
            "stats": {"promptTokens": 800, "completionTokens": 1, "window": 16000, "tokensPerSecond": 23.4}}"#;
        let event = parse_reply_event(frame).unwrap();
        assert_eq!((event.kind, event.text.as_str()), (ReplyEventKind::DELTA, "Wh"));
        assert_eq!(event.stats.window, 16000);
        assert!(parse_reply_event("{}").is_none());
    }

    #[test]
    fn a_frame_that_asks_for_an_approval_parses_and_a_request_the_client_cannot_read_is_left_out() {
        let frame = r#"{"kind": "APPROVAL_NEEDED", "sessionId": "s", "answers": ["m"], "text": "",
            "stats": {"promptTokens": 0, "completionTokens": 0, "window": 0, "tokensPerSecond": 0.0},
            "approval": {"approvalId": "a1", "group": "a1", "sessionId": "s", "connector": "gmail",
                         "tool": "search_messages", "kind": "LOOKUP", "arguments": "{}", "diff": null,
                         "offered": ["ONCE", "DENY"], "requestedAt": "2026-11-06T13:44:25Z"}}"#;
        let event = parse_reply_event(frame).unwrap();
        assert_eq!(event.kind, ReplyEventKind::APPROVALNEEDED);
        assert_eq!(event.approval.unwrap().tool, "search_messages");
        let half = r#"{"kind": "APPROVAL_NEEDED", "sessionId": "s", "answers": ["m"], "text": "",
            "stats": {"promptTokens": 0, "completionTokens": 0, "window": 0, "tokensPerSecond": 0.0},
            "approval": {"approvalId": "a1", "tool": "search_messages"}}"#;
        let event = parse_reply_event(half).unwrap();
        assert_eq!((event.kind, event.approval), (ReplyEventKind::APPROVALNEEDED, None));
    }

    const STATS: &str =
        r#""stats": {"promptTokens": 0, "completionTokens": 0, "window": 0, "tokensPerSecond": 0.0}"#;

    #[test]
    fn a_frame_of_a_kind_or_failure_the_client_does_not_know_is_not_read() {
        let kind =
            format!(r#"{{"kind": "PAUSED", "sessionId": "s", "answers": ["m"], "text": "", {STATS}}}"#);
        let failure = format!(
            r#"{{"kind": "FAILED", "sessionId": "s", "answers": ["m"], "text": "", {STATS}, "failure": "TIMEOUT"}}"#
        );
        assert_eq!(parse_reply_event(&kind), None);
        assert_eq!(parse_reply_event(&failure), None);
    }

    #[test]
    fn a_cancelled_reply_is_read() {
        let frame = format!(
            r#"{{"kind": "FAILED", "sessionId": "s", "answers": ["m"], "text": "", {STATS}, "failure": "CANCELLED"}}"#
        );
        assert_eq!(parse_reply_event(&frame).unwrap().failure, Some(FailureReason::CANCELLED));
    }

    #[test]
    fn a_user_message_reads_whether_it_was_interrupted() {
        let json =
            r#"{"role": "USER", "messageId": "m-1", "authoredAt": "t", "text": "hi", "interrupted": true}"#;
        let Message::UserMessage(m) = serde_json::from_str(json).unwrap() else { panic!() };
        assert_eq!(m.interrupted, Some(true));
    }

    #[test]
    fn a_null_approval_failure_and_shortfall_read_as_left_out() {
        let with_nulls = format!(
            r#"{{"kind": "DONE", "sessionId": "s", "answers": ["m"], "text": "Hi", {STATS},
                "approval": null, "failure": null, "shortfall": null}}"#
        );
        let without =
            format!(r#"{{"kind": "DONE", "sessionId": "s", "answers": ["m"], "text": "Hi", {STATS}}}"#);
        assert_eq!(parse_reply_event(&with_nulls), parse_reply_event(&without));
        assert_eq!(parse_reply_event(&with_nulls).unwrap().failure, None);
    }

    #[test]
    fn a_frame_that_failed_for_memory_carries_the_shortfall() {
        let frame = r#"{"kind": "FAILED", "sessionId": "s", "answers": ["m"], "text": "",
            "stats": {"promptTokens": 0, "completionTokens": 0, "window": 0, "tokensPerSecond": 0.0},
            "failure": "OUT_OF_MEMORY",
            "shortfall": {"model": "gemma", "modelGb": 15.0, "ceilingGb": 14.64, "fits": ["small"],
                          "sizeUnknown": [], "at": "2026-11-06T13:44:25Z"}}"#;
        let event = parse_reply_event(frame).unwrap();
        assert_eq!(event.failure, Some(FailureReason::OUTOFMEMORY));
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
    fn only_the_refusal_the_contract_declares_stops_the_stream() {
        let refusal = |status: u16, body: &str| {
            let response =
                http::Response::builder().status(status).body(Some(body.as_bytes().to_vec())).unwrap();
            stream_refused(&response)
        };
        assert!(refusal(404, r#"{"code":"session-not-found","description":null}"#));
        assert!(!refusal(404, "Not Found"));
        assert!(!refusal(502, ""));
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
            r#"{"id":"m1","from":"A","to":"B","subject":"Hi","date":"d","body":"Hello","truncated":false,"inInbox":true,"archived":false,"inSpam":false}"#,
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
        let json = r#"{"configured": true, "events": [{"id": "e1", "calendarId": "personal", "title": "Dentist", "start": "2026-10-27T14:00:00+01:00", "end": "2026-10-27T15:00:00+01:00", "allDay": false, "location": null, "writable": true}]}"#;
        let calendar: Calendar = serde_json::from_str(json).unwrap();
        assert_eq!(calendar.events.unwrap()[0].start.value, "2026-10-27T14:00:00+01:00");
        let calendar: Calendar = serde_json::from_str(r#"{"configured": false, "events": null}"#).unwrap();
        assert!(!calendar.configured && calendar.events.is_none());
    }

    #[test]
    fn clock_falls_back_to_what_was_sent() {
        assert_eq!(clock_of("yesterday"), "yesterday");
        assert_eq!(clock_of("2026-10-25T09:01:00Z").len(), 5);
    }
}
