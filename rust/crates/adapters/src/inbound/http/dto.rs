//! The wire types of `session.ws`.

use std::sync::LazyLock;

use chrono::{DateTime, SecondsFormat, Utc};
use pa_application::port::inbound::{SendMessages, SessionListItem, SessionView};
use pa_domain::model::{ClientGroupRef, Message, MessageId, SessionId, UserMessage};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};

static MESSAGE_ID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$").expect("valid pattern")
});

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SendMessagesDto {
    session_id: Option<String>,
    client_group_ref: Option<String>,
    messages: Vec<UserMessageDto>,
}

/// `messageId` is minted by the client and is the idempotency key. `authoredAt` is capture time on the device.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserMessageDto {
    message_id: String,
    authored_at: String,
    text: String,
    braindump: Option<bool>,
}

#[derive(Deserialize)]
pub(super) struct OpenSessionRequest {
    pub onboarding: bool,
}

impl SendMessagesDto {
    /// The command, or the code and description of the Problem that refuses it.
    pub fn into_command(self) -> Result<SendMessages, (&'static str, String)> {
        let invalid: Vec<String> = self
            .messages
            .iter()
            .enumerate()
            .filter(|(_, m)| !MESSAGE_ID.is_match(&m.message_id))
            .map(|(i, _)| format!("messages[{i}].messageId"))
            .collect();
        if !invalid.is_empty() {
            return Err(("invalid-fields", invalid.join(", ")));
        }
        let messages = self
            .messages
            .into_iter()
            .map(|m| {
                let authored_at = DateTime::parse_from_rfc3339(&m.authored_at)
                    .map_err(|e| ("invalid-authored-at", e.to_string()))?
                    .with_timezone(&Utc);
                let id = m.message_id.parse().map_err(|_| ("invalid-fields", "messageId".to_string()))?;
                Ok(UserMessage {
                    id: MessageId(id),
                    authored_at,
                    text: m.text,
                    braindump: m.braindump == Some(true),
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(SendMessages {
            session_id: self.session_id.map(SessionId),
            client_group_ref: self.client_group_ref.map(ClientGroupRef),
            messages,
        })
    }
}

pub(crate) fn instant(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

pub(super) fn session(view: &SessionView) -> Value {
    let session = &view.session;
    json!({
        "sessionId": session.id.0,
        "openedAt": instant(session.opened_at),
        "closedAt": session.closed_at.map(instant),
        "thread": view.thread,
        "title": session.title,
        "messages": session.messages.iter().filter_map(|m| message(m, view)).collect::<Vec<_>>(),
    })
}

// A Session does not list its Connector exchanges: they are not part of the client contract.
fn message(message: &Message, view: &SessionView) -> Option<Value> {
    Some(match message {
        Message::User(m) => json!({
            "role": "USER",
            "messageId": m.id.to_string(),
            "authoredAt": instant(m.authored_at),
            "text": m.text,
            "braindump": m.braindump,
        }),
        Message::Exchange(_) => return None,
        Message::Assistant(m) => json!({
            "role": "ASSISTANT",
            "messageId": m.id.to_string(),
            "authoredAt": instant(m.authored_at),
            "text": m.text,
            "answers": m.answers.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "recalled": m.recalled.iter().filter_map(|id| view.recalled.get(id)).map(|f| json!({
                "validFrom": instant(f.valid_from),
                "statement": f.statement,
            })).collect::<Vec<_>>(),
        }),
    })
}

pub(super) fn session_summary(listed: &SessionListItem) -> Value {
    json!({
        "sessionId": listed.id.0,
        "openedAt": instant(listed.opened_at),
        "closedAt": listed.closed_at.map(instant),
        "thread": listed.thread,
        "title": listed.title,
    })
}
