use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use async_trait::async_trait;
use pa_application::port::outbound::{CONNECTOR_REFUSED, Connector, ConnectorError};
use pa_domain::connector::{ApprovalChoice, ConnectorTool, ToolKind};
use serde_json::Value;

use super::ConnectorProcess;

const LOOKUP: [ApprovalChoice; 3] = [ApprovalChoice::Once, ApprovalChoice::Session, ApprovalChoice::Always];
const OUTWARD_ACT: [ApprovalChoice; 2] = [ApprovalChoice::Once, ApprovalChoice::Session];

/// The Connector's error text when Google no longer takes the refresh token. No request reached Gmail.
const SIGN_IN_REFUSED: &str = "Google refused the refresh token";

/// Gmail (ADR 0022). The tool list is fixed here and not read from the process: the process cannot offer the model a
/// tool this adapter does not name. Three tools are Lookups. Applying and removing labels, archive and its undo, and
/// the label "Assistant" are the Outward Acts, and the model is never offered Always for them (ADR 0020, ADR 0066,
/// ADR 0075).
pub struct GmailConnector {
    process: ConnectorProcess,
    /// Google refused the refresh token at the last call that reached it (ADR 0088).
    sign_in_refused: AtomicBool,
}

impl GmailConnector {
    pub fn new(process: ConnectorProcess) -> Self {
        Self { process, sign_in_refused: AtomicBool::new(false) }
    }

    /// Goes on with other credentials, from the next call on.
    pub(super) async fn restart_with(&self, environment: HashMap<String, String>) {
        self.process.restart_with(environment).await;
        self.sign_in_refused.store(false, Ordering::Relaxed);
    }

    pub(super) fn sign_in_refused(&self) -> bool {
        self.sign_in_refused.load(Ordering::Relaxed)
    }

    pub async fn stop(&self) {
        self.process.stop().await;
    }
}

fn tool(
    name: &str,
    description: &str,
    schema: &str,
    kind: ToolKind,
    choices: &[ApprovalChoice],
) -> ConnectorTool {
    ConnectorTool {
        name: name.into(),
        description: description.into(),
        parameters_schema: schema.into(),
        kind,
        choices: choices.to_vec(),
    }
}

/// The tools of Gmail, as this adapter declares them. The demo mailbox (ADR 0073) offers the same ones.
pub(crate) fn tools() -> Vec<ConnectorTool> {
    vec![
        tool(
            "search_messages",
            "Search the user's Gmail with Gmail search syntax. Returns id, thread_id, from, subject, date and snippet per hit.",
            r#"{"type":"object","properties":{"query":{"type":"string","description":"Gmail search query, for example: from:anna newer_than:7d"},"max_results":{"type":"integer","description":"Number of hits, 1 to 25. Default 10."}},"required":["query"]}"#,
            ToolKind::Lookup,
            &LOOKUP,
        ),
        tool(
            "get_message",
            "Read one Gmail message by id. Returns its headers and plain-text body.",
            r#"{"type":"object","properties":{"id":{"type":"string","description":"Message id from search_messages"}},"required":["id"]}"#,
            ToolKind::Lookup,
            &LOOKUP,
        ),
        tool(
            "list_labels",
            "List the user's Gmail labels. Returns id, name and type (system or user) per label.",
            r#"{"type":"object","properties":{}}"#,
            ToolKind::Lookup,
            &LOOKUP,
        ),
        tool(
            "modify_labels",
            "Apply and remove existing Gmail labels on one message, by label name. User labels, STARRED, IMPORTANT and UNREAD are allowed. Cannot create labels, archive or delete.",
            r#"{"type":"object","properties":{"message_id":{"type":"string","description":"Message id from search_messages"},"add":{"type":"array","items":{"type":"string"},"description":"Names of labels to apply, at most 5"},"remove":{"type":"array","items":{"type":"string"},"description":"Names of labels to remove, at most 5"}},"required":["message_id"]}"#,
            ToolKind::OutwardAct,
            &OUTWARD_ACT,
        ),
        tool(
            "archive_message",
            "Archive one Gmail message: remove it from the inbox. It stays in All Mail. Changes nothing else.",
            r#"{"type":"object","properties":{"message_id":{"type":"string","description":"Message id from search_messages"}},"required":["message_id"]}"#,
            ToolKind::OutwardAct,
            &OUTWARD_ACT,
        ),
        tool(
            "unarchive_message",
            "Move one archived Gmail message back to the inbox. Changes nothing else.",
            r#"{"type":"object","properties":{"message_id":{"type":"string","description":"Message id from search_messages"}},"required":["message_id"]}"#,
            ToolKind::OutwardAct,
            &OUTWARD_ACT,
        ),
        tool(
            "label_assistant",
            "Apply the Gmail label \"Assistant\" to one message, and create the label when it does not exist. Takes no label name. Changes nothing else.",
            r#"{"type":"object","properties":{"message_id":{"type":"string","description":"Message id from search_messages"}},"required":["message_id"]}"#,
            ToolKind::OutwardAct,
            &OUTWARD_ACT,
        ),
        tool(
            "report_spam",
            "Move one Gmail message to Spam: take it out of the inbox. Gmail deletes mail in Spam after 30 days. Changes nothing else.",
            r#"{"type":"object","properties":{"message_id":{"type":"string","description":"Message id from search_messages"}},"required":["message_id"]}"#,
            ToolKind::OutwardAct,
            &OUTWARD_ACT,
        ),
        tool(
            "unreport_spam",
            "Move one Gmail message in Spam back to the inbox. Changes nothing else.",
            r#"{"type":"object","properties":{"message_id":{"type":"string","description":"Message id from search_messages"}},"required":["message_id"]}"#,
            ToolKind::OutwardAct,
            &OUTWARD_ACT,
        ),
    ]
}

#[async_trait]
impl Connector for GmailConnector {
    fn name(&self) -> &str {
        "gmail"
    }

    fn tools(&self) -> Vec<ConnectorTool> {
        tools()
    }

    async fn call(&self, tool: &str, arguments: &str) -> Result<String, ConnectorError> {
        let started = Instant::now();
        let text = if arguments.trim().is_empty() { "{}" } else { arguments };
        let parsed: Value = serde_json::from_str(text)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(|| ConnectorError("The arguments are not a JSON object".into()))?;
        let result = self.process.call_tool(tool, parsed).await;
        let ok = matches!(&result, Ok(r) if !r.is_error);
        tracing::debug!(
            connector = "gmail",
            tool,
            ok,
            ms = started.elapsed().as_millis() as u64,
            "connector call"
        );
        let result = result?;
        self.sign_in_refused.store(result.is_error && result.text == SIGN_IN_REFUSED, Ordering::Relaxed);
        if result.is_error {
            let text =
                if refused(&result.text) { CONNECTOR_REFUSED } else { "The Connector reported an error" };
            return Err(ConnectorError(text.into()));
        }
        Ok(result.text)
    }
}

/// The Connector's error texts that mean Gmail changed nothing: a 4xx, or its own refusal before any request. Every
/// other text, including one this list does not know, may follow a change. `tests/gmail_connector.rs` pins each text.
fn refused(text: &str) -> bool {
    match text.strip_prefix("Gmail answered HTTP ") {
        Some(status) => status.starts_with('4'),
        None => {
            text == SIGN_IN_REFUSED
                || text == "message_id is not a Gmail message id"
                || text == "the mail is in Trash, Spam or Drafts, not archived"
                || text == "the mail is not in Spam"
                || (text.starts_with("Tool ") && text.ends_with(" not found"))
        }
    }
}
