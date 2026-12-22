//! The HTTP contract of `contract/session.ws`, through the endpoints and types Wirespec generates in `pa-contract`.

use std::collections::HashMap;
use std::time::Duration;

use chrono::{DateTime, Local};
use reqwest::{Client, Method, Url};
use serde::Deserialize;
use serde_json::Value;
use tokio_tungstenite::tungstenite::handshake::client::Response as HandshakeResponse;

use pa_contract::Wire::{self, Json};
use pa_contract::endpoint::{
    cancel_reply, cancel_reply::CancelReply, close_session, close_session::CloseSession, discuss_mail,
    discuss_mail::DiscussMail, get_assistant, get_assistant::GetAssistant, get_audit, get_audit::GetAudit,
    get_calendar, get_calendar::GetCalendar, get_mail, get_mail::GetMail, get_mail_assist,
    get_mail_assist::GetMailAssist, get_model_health, get_model_health::GetModelHealth, get_notebook,
    get_notebook::GetNotebook, get_session, get_session::GetSession, list_mail, list_mail::ListMail,
    list_mail_labels, list_mail_labels::ListMailLabels, list_models, list_models::ListModels, list_sessions,
    list_sessions::ListSessions, open_reply_stream, open_reply_stream::OpenReplyStream, open_session,
    open_session::OpenSession, post_messages, post_messages::PostMessages, rename_assistant,
    rename_assistant::RenameAssistant, retry_reply, retry_reply::RetryReply, switch_model,
    switch_model::SwitchModel,
};
use pa_contract::model::model_choice::ModelChoice;
use pa_contract::model::open_session_request::OpenSessionRequest;
use pa_contract::model::retry_request::RetryRequest;
use pa_contract::wirespec::{RawRequest, RawResponse, WirespecError};

use pa_contract::model::approval_request::ApprovalRequest;
use pa_contract::model::assistant_name::AssistantName;
#[cfg(test)]
pub use pa_contract::model::assistant_role::AssistantRole;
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
use pa_contract::model::problem::Problem;
pub use pa_contract::model::reply_event::ReplyEvent;
pub use pa_contract::model::reply_event_kind::ReplyEventKind;
pub use pa_contract::model::reply_stats::ReplyStats;
pub use pa_contract::model::send_messages::SendMessages;
pub use pa_contract::model::send_messages_receipt::SendMessagesReceipt as Receipt;
pub use pa_contract::model::session::Session;
pub use pa_contract::model::session_summary::SessionSummary;
#[cfg(test)]
pub use pa_contract::model::user_message::UserMessage;
pub use pa_contract::model::user_message_input::UserMessageInput;
#[cfg(test)]
pub use pa_contract::model::user_role::UserRole;
#[cfg(test)]
pub use pa_contract::model::{
    assistant_message::AssistantMessage, instant::Instant, recalled_fact::RecalledFact,
};
pub use pa_contract::model::{message_id::MessageId, session_id::SessionId};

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
    let request = open_reply_stream::Request::new(SessionId { value: session_id.to_string() });
    let path = OpenReplyStream::to_raw_request(&Json, request).path;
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
    matches!(OpenReplyStream::from_raw_response(&Json, raw), Ok(open_reply_stream::Response::Response404(_)))
}

#[derive(Clone)]
pub struct Backend {
    http: Client,
    base: String,
}

/// Each call builds its request with the endpoint's generated `to_raw_request` and reads the answer with its
/// `from_raw_response`; the generated `Call` traits are not used, as their futures are not Send (wirespec#803, issue 8).
impl Backend {
    pub fn new(base: &str) -> Self {
        let http = Client::builder().connect_timeout(Duration::from_secs(2)).build().unwrap_or_default();
        Self { http, base: base.to_string() }
    }

    pub async fn open_session(&self, onboarding: bool) -> Result<Session, String> {
        let request = open_session::Request::new(OpenSessionRequest { onboarding });
        match self.call(OpenSession::to_raw_request(&Json, request), OpenSession::from_raw_response).await? {
            open_session::Response::Response200(ok) => Ok(ok.body),
            open_session::Response::Response400(refused) => Err(refusal(refused.body)),
        }
    }

    pub async fn sessions(&self) -> Result<Vec<SessionSummary>, String> {
        let request = list_sessions::Request::new();
        match self.call(ListSessions::to_raw_request(&Json, request), ListSessions::from_raw_response).await?
        {
            list_sessions::Response::Response200(ok) => Ok(ok.body),
        }
    }

    pub async fn session(&self, id: &str) -> Result<Session, String> {
        let request = get_session::Request::new(SessionId { value: id.into() });
        match self.call(GetSession::to_raw_request(&Json, request), GetSession::from_raw_response).await? {
            get_session::Response::Response200(ok) => Ok(ok.body),
            get_session::Response::Response404(refused) => Err(refusal(refused.body)),
        }
    }

    pub async fn close_session(&self, id: &str) -> Result<Session, String> {
        let request = close_session::Request::new(SessionId { value: id.into() });
        match self.call(CloseSession::to_raw_request(&Json, request), CloseSession::from_raw_response).await?
        {
            close_session::Response::Response200(ok) => Ok(ok.body),
            close_session::Response::Response404(refused) => Err(refusal(refused.body)),
        }
    }

    pub async fn send(&self, batch: &SendMessages) -> Result<Receipt, String> {
        let request = post_messages::Request::new(batch.clone());
        match self.call(PostMessages::to_raw_request(&Json, request), PostMessages::from_raw_response).await?
        {
            post_messages::Response::Response200(ok) => Ok(ok.body),
            post_messages::Response::Response400(refused) => Err(refusal(refused.body)),
        }
    }

    pub async fn notebook(&self) -> Result<String, String> {
        let request = get_notebook::Request::new();
        let notebook = match self
            .call(GetNotebook::to_raw_request(&Json, request), GetNotebook::from_raw_response)
            .await?
        {
            get_notebook::Response::Response200(ok) => ok.body,
        };
        Ok(notebook.pages.iter().fold(notebook.markdown, |text, page| format!("{text}\n{}\n", page.markdown)))
    }

    pub async fn audit(&self) -> Result<Vec<AuditPage>, String> {
        let request = get_audit::Request::new();
        match self.call(GetAudit::to_raw_request(&Json, request), GetAudit::from_raw_response).await? {
            get_audit::Response::Response200(ok) => Ok(ok.body.pages),
        }
    }

    pub async fn assistant_name(&self) -> Result<String, String> {
        let request = get_assistant::Request::new();
        match self.call(GetAssistant::to_raw_request(&Json, request), GetAssistant::from_raw_response).await?
        {
            get_assistant::Response::Response200(ok) => Ok(ok.body.name),
        }
    }

    pub async fn rename_assistant(&self, name: &str) -> Result<String, String> {
        let request = rename_assistant::Request::new(AssistantName { name: name.into() });
        let raw = RenameAssistant::to_raw_request(&Json, request);
        match self.call(raw, RenameAssistant::from_raw_response).await? {
            rename_assistant::Response::Response200(ok) => Ok(ok.body.name),
            rename_assistant::Response::Response400(refused) => Err(refusal(refused.body)),
        }
    }

    pub async fn models(&self) -> Result<ModelList, String> {
        let request = list_models::Request::new();
        match self.call(ListModels::to_raw_request(&Json, request), ListModels::from_raw_response).await? {
            list_models::Response::Response200(ok) => Ok(ok.body),
            list_models::Response::Response503(refused) => Err(refusal(refused.body)),
        }
    }

    pub async fn switch_model(&self, name: &str) -> Result<ModelList, String> {
        let request = switch_model::Request::new(ModelChoice { name: name.into() });
        match self.call(SwitchModel::to_raw_request(&Json, request), SwitchModel::from_raw_response).await? {
            switch_model::Response::Response200(ok) => Ok(ok.body),
            switch_model::Response::Response400(refused) => Err(refusal(refused.body)),
            switch_model::Response::Response409(refused) => Err(refusal(refused.body)),
            switch_model::Response::Response503(refused) => Err(refusal(refused.body)),
        }
    }

    pub async fn model_health(&self) -> Result<ModelHealth, String> {
        let request = get_model_health::Request::new();
        let raw = GetModelHealth::to_raw_request(&Json, request);
        match self.call(raw, GetModelHealth::from_raw_response).await? {
            get_model_health::Response::Response200(ok) => Ok(ok.body),
        }
    }

    /// Asks for a failed reply again (ADR 0052). None when nothing was left to answer (409 nothing-to-retry).
    pub async fn retry_reply(&self, session_id: &str, answers: &[String]) -> Result<Option<Receipt>, String> {
        let answers = answers.iter().map(|id| MessageId { value: id.clone() }).collect();
        let request =
            retry_reply::Request::new(SessionId { value: session_id.into() }, RetryRequest { answers });
        match self.call(RetryReply::to_raw_request(&Json, request), RetryReply::from_raw_response).await? {
            retry_reply::Response::Response200(ok) => Ok(Some(ok.body)),
            retry_reply::Response::Response409(refused) if refused.body.code == "nothing-to-retry" => {
                Ok(None)
            }
            retry_reply::Response::Response400(refused) => Err(refusal(refused.body)),
            retry_reply::Response::Response404(refused) => Err(refusal(refused.body)),
            retry_reply::Response::Response409(refused) => Err(refusal(refused.body)),
        }
    }

    /// Stops the reply being written in the Session; nothing running is fine.
    pub async fn cancel_reply(&self, session_id: &str) -> Result<(), String> {
        let request = cancel_reply::Request::new(SessionId { value: session_id.into() });
        match self.call(CancelReply::to_raw_request(&Json, request), CancelReply::from_raw_response).await? {
            cancel_reply::Response::Response204(_) => Ok(()),
        }
    }

    pub async fn calendar(&self) -> Result<Calendar, String> {
        let request = get_calendar::Request::new(None, None);
        match self.call(GetCalendar::to_raw_request(&Json, request), GetCalendar::from_raw_response).await? {
            get_calendar::Response::Response200(ok) => Ok(ok.body),
            get_calendar::Response::Response400(refused) => Err(refusal(refused.body)),
        }
    }

    /// A page of the mail matching a Gmail `query`; the inbox when it is blank. `after` is the `next` of the page before.
    pub async fn mail(&self, query: &str, after: Option<&str>) -> Result<MailListing, String> {
        let query = Some(query.trim()).filter(|query| !query.is_empty()).map(str::to_string);
        let request = list_mail::Request::new(query, after.map(str::to_string));
        match self.call(ListMail::to_raw_request(&Json, request), ListMail::from_raw_response).await? {
            list_mail::Response::Response200(ok) => Ok(ok.body),
            list_mail::Response::Response424(refused) => Err(refusal(refused.body)),
        }
    }

    #[allow(dead_code)]
    pub async fn mail_labels(&self) -> Result<MailLabels, String> {
        let request = list_mail_labels::Request::new();
        let raw = ListMailLabels::to_raw_request(&Json, request);
        match self.call(raw, ListMailLabels::from_raw_response).await? {
            list_mail_labels::Response::Response200(ok) => Ok(ok.body),
            list_mail_labels::Response::Response424(refused) => Err(refusal(refused.body)),
        }
    }

    pub async fn mail_message(&self, id: &str) -> Result<MailMessage, String> {
        let request = get_mail::Request::new(id.into());
        match self.call(GetMail::to_raw_request(&Json, request), GetMail::from_raw_response).await? {
            get_mail::Response::Response200(ok) => Ok(ok.body),
            get_mail::Response::Response404(refused) => Err(refusal(refused.body)),
            get_mail::Response::Response424(refused) => Err(refusal(refused.body)),
        }
    }

    /// What is stored for the mail; no model call.
    pub async fn mail_assist(&self, id: &str) -> Result<MailAssist, String> {
        let request = get_mail_assist::Request::new(id.into());
        let raw = GetMailAssist::to_raw_request(&Json, request);
        match self.call(raw, GetMailAssist::from_raw_response).await? {
            get_mail_assist::Response::Response200(ok) => Ok(ok.body),
        }
    }

    /// Opens a new Session with the mail attached (ADR 0058).
    pub async fn discuss_mail(&self, id: &str) -> Result<Session, String> {
        let request = discuss_mail::Request::new(id.into());
        match self.call(DiscussMail::to_raw_request(&Json, request), DiscussMail::from_raw_response).await? {
            discuss_mail::Response::Response200(ok) => Ok(ok.body),
            discuss_mail::Response::Response404(refused) => Err(refusal(refused.body)),
            discuss_mail::Response::Response424(refused) => Err(refusal(refused.body)),
        }
    }

    /// Sends the raw request and reads the answer into the endpoint's Response. A 5xx the contract does not declare says
    /// the request failed, not what the backend thinks of it: a proxy in front of a sleeping laptop answers 502.
    async fn call<R>(
        &self,
        raw: RawRequest,
        read: fn(&Wire, RawResponse) -> Result<R, WirespecError>,
    ) -> Result<R, String> {
        let response = self.transport(raw).await?;
        let status = response.status_code;
        read(&Wire::by_content_type(&response.headers), response).map_err(|error| match error {
            _ if status >= 500 => format!("the backend failed the request (HTTP {status})"),
            WirespecError::UnexpectedStatus(response) => {
                let body = response.body.as_deref().and_then(|body| serde_json::from_slice(body).ok());
                body.map(refusal).unwrap_or_else(|| {
                    format!("the backend refused the request (HTTP {})", response.status_code)
                })
            }
            error => format!("unexpected answer from the backend: {error}"),
        })
    }

    /// The path segments come percent-encoded from the generated code, so they are joined as they are. A body without a
    /// `Content-Type` of its own is JSON.
    async fn transport(&self, raw: RawRequest) -> Result<RawResponse, String> {
        let not_a_url = || format!("not a backend URL: {}", self.base);
        let mut url = Url::parse(&format!("{}/{}", self.base.trim_end_matches('/'), raw.path.join("/")))
            .map_err(|_| not_a_url())?;
        if !raw.queries.is_empty() {
            let mut pairs = url.query_pairs_mut();
            for (name, values) in &raw.queries {
                for value in values {
                    pairs.append_pair(name, value);
                }
            }
        }
        let method = Method::from_bytes(raw.method.as_bytes()).map_err(|e| e.to_string())?;
        let mut request = self.http.request(method, url);
        let typed = raw.headers.keys().any(|name| name.eq_ignore_ascii_case("content-type"));
        for (name, values) in &raw.headers {
            for value in values {
                request = request.header(name, value);
            }
        }
        if let Some(body) = raw.body {
            if !typed {
                request = request.header("Content-Type", Json.content_type());
            }
            request = request.body(body);
        }
        let response =
            request.send().await.map_err(|_| format!("the backend at {} does not answer", self.base))?;
        let status_code = i32::from(response.status().as_u16());
        let mut headers: HashMap<String, Vec<String>> = HashMap::new();
        for (name, value) in response.headers() {
            if let Ok(value) = value.to_str() {
                headers.entry(name.as_str().to_string()).or_default().push(value.to_string());
            }
        }
        let body = response.bytes().await.map_err(|e| e.to_string())?;
        Ok(RawResponse { status_code, headers, body: Some(body.to_vec()) })
    }
}

fn refusal(p: Problem) -> String {
    match p.description {
        Some(d) => format!("{}: {d}", p.code),
        None => p.code,
    }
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
    fn a_batch_leaves_out_the_absent_group_mode_and_attachments() {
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
            Wire::value(&batch),
            serde_json::json!({"sessionId": "s-1", "messages": [
                {"messageId": "m", "authoredAt": "t", "text": "hi"}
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
        let problem = |code: &str, description: Option<&str>| Problem {
            code: code.into(),
            description: description.map(str::to_string),
        };
        assert_eq!(
            refusal(problem("session-closed", Some("Session s is closed"))),
            "session-closed: Session s is closed"
        );
        assert_eq!(refusal(problem("session-not-found", None)), "session-not-found");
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
