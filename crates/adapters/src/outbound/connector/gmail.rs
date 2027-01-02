use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use async_trait::async_trait;
use pa_application::port::outbound::{CONNECTOR_REFUSED, Connector, ConnectorError};
use pa_domain::connector::{ApprovalChoice, ConnectorTool, ToolKind};
use serde_json::Value;

use super::ConnectorProcess;
use super::process::ToolResult;

pub(super) const LOOKUP: [ApprovalChoice; 3] =
    [ApprovalChoice::Once, ApprovalChoice::Session, ApprovalChoice::Always];
pub(super) const OUTWARD_ACT: [ApprovalChoice; 2] = [ApprovalChoice::Once, ApprovalChoice::Session];

/// The Connector's error text when Google does not take the refresh token or the app password. Nothing was changed.
pub(super) const SIGN_IN_REFUSED: &str = "Google refused the sign-in";

/// Starts the Connector's texts for a folder the user hid from IMAP. It looks for the folder before any change.
pub(super) const HIDDEN_FOLDER: &str = "Gmail hides ";

/// Gmail (ADR 0022). The tool list is fixed here and not read from the process: the process cannot offer the model a
/// tool this adapter does not name. Three tools are Lookups. Applying and removing labels, archive and its undo, and
/// the label "Assistant" are the Outward Acts, and the model is never offered Always for them (ADR 0020, ADR 0066,
/// ADR 0075).
pub struct GmailConnector {
    process: ConnectorProcess,
    sign_in: SignIn,
}

/// The number of the credentials in use, and whether the service refused them (ADR 0088).
#[derive(Default)]
pub(super) struct SignIn(Mutex<(u64, bool)>);

impl SignIn {
    fn now(&self) -> MutexGuard<'_, (u64, bool)> {
        self.0.lock().expect("the lock is not poisoned")
    }

    /// To give to [`SignIn::answered`] after the call that starts now.
    pub(super) fn number(&self) -> u64 {
        self.now().0
    }

    pub(super) fn refused(&self) -> bool {
        self.now().1
    }

    /// `change` gives the process other credentials.
    pub(super) fn renew(&self, change: impl FnOnce()) {
        let mut now = self.now();
        change();
        *now = (now.0 + 1, false);
    }

    /// Another error says nothing about the credentials, and a call from before a new sign-in nothing about the new ones.
    pub(super) fn answered(&self, number: u64, result: &ToolResult) {
        let refused = result.is_error && result.text == SIGN_IN_REFUSED;
        let mut now = self.now();
        if now.0 == number && (refused || !result.is_error) {
            now.1 = refused;
        }
    }
}

impl GmailConnector {
    pub fn new(process: ConnectorProcess) -> Self {
        Self { process, sign_in: SignIn::default() }
    }

    /// Goes on with other credentials, from the next call on.
    pub(super) fn use_environment(&self, environment: HashMap<String, String>) {
        self.sign_in.renew(|| self.process.use_environment(environment));
    }

    pub(super) fn sign_in_refused(&self) -> bool {
        self.sign_in.refused()
    }

    pub async fn stop(&self) {
        self.process.stop().await;
    }
}

pub(super) fn tool(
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
        editable: false,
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
        let number = self.sign_in.number();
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
        self.sign_in.answered(number, &result);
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
                || text.starts_with(HIDDEN_FOLDER)
                || text == "message_id is not a Gmail message id"
                || text == "the mail is in Trash, Spam or Drafts, not archived"
                || text == "the mail is not in Spam"
                || (text.starts_with("Tool ") && text.ends_with(" not found"))
        }
    }
}
