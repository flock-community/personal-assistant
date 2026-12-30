use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use pa_application::port::outbound::{
    CONNECTOR_REFUSED, Connector, ConnectorError, ExtensionStorage, MAIL_NOT_FOUND, MAIL_SEARCH_REFUSED,
    StoreError,
};
use pa_domain::connector::{ConnectorTool, ToolKind};
use pa_domain::mail::is_mail_account;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::ConnectorProcess;
use super::gmail::{LOOKUP, OUTWARD_ACT, SIGN_IN_REFUSED, tool};

/// Whose storage holds the mail accounts that are not Gmail.
pub const MAIL_ACCOUNTS: &str = "mail-accounts";
/// The key of the accounts in that storage, a JSON list of [`MailAccountEntry`]. Every value in the storage is a secret.
const ACCOUNTS_KEY: &str = "accounts";

/// One mail account at an IMAP server, as the user gave it. Its Connector is called `mail-<name>`. No Debug: it would
/// print the password.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailAccountEntry {
    pub name: String,
    pub address: String,
    pub server: String,
    pub password: String,
}

/// The mail accounts in `storage`; none when nothing is stored.
pub fn mail_accounts(storage: &ExtensionStorage) -> Result<Vec<MailAccountEntry>, StoreError> {
    let Some(text) = storage.get(ACCOUNTS_KEY)? else { return Ok(Vec::new()) };
    serde_json::from_str(&text).map_err(|_| StoreError("the mail accounts could not be read".into()))
}

pub fn save_mail_accounts(
    storage: &ExtensionStorage,
    accounts: &[MailAccountEntry],
) -> Result<(), StoreError> {
    let text = serde_json::to_string(accounts)
        .map_err(|_| StoreError("the mail accounts could not be written".into()))?;
    storage.set(ACCOUNTS_KEY, &text)
}

/// A mail account at an IMAP server: the same program as Gmail's, in a process of its own that gets only this account
/// (ADR 0022, ADR 0089). It searches and reads, and moves a mail between the inbox, the archive and Spam; the model is
/// offered the two Lookups only (`button_only` of the OutboundPort). The program starts every mail id with the name of
/// the account.
pub struct ImapMailConnector {
    name: String,
    address: String,
    process: ConnectorProcess,
}

impl ImapMailConnector {
    /// None for an entry whose name is not one of a mail account. `test_server` is a fake server on this machine, in
    /// the place of the server of the entry.
    pub fn new(program: String, entry: MailAccountEntry, test_server: Option<String>) -> Option<Self> {
        let name = format!("mail-{}", entry.name);
        if !is_mail_account(&name) {
            return None;
        }
        let variables = [
            ("PATH", "/usr/bin:/bin".to_string()),
            ("MAIL_ACCOUNT", name.clone()),
            ("MAIL_ADDRESS", entry.address.clone()),
            ("MAIL_IMAP_HOST", entry.server),
            ("MAIL_PASSWORD", entry.password),
        ];
        let test_server = test_server.map(|url| ("MAIL_IMAP_URL", url));
        let environment: HashMap<String, String> =
            variables.into_iter().chain(test_server).map(|(name, value)| (name.to_string(), value)).collect();
        let process = ConnectorProcess::new(vec![program], environment, Duration::from_secs(30));
        Some(Self { name, address: entry.address, process })
    }
}

#[async_trait]
impl Connector for ImapMailConnector {
    fn name(&self) -> &str {
        &self.name
    }

    fn address(&self) -> Option<&str> {
        Some(&self.address)
    }

    fn tools(&self) -> Vec<ConnectorTool> {
        let address = &self.address;
        let act = |name: &str, what: &str| {
            tool(
                name,
                &format!("{what} Of the user's mail account {address}. Changes nothing else."),
                r#"{"type":"object","properties":{"message_id":{"type":"string","description":"Mail id from search_messages of this account"}},"required":["message_id"]}"#,
                ToolKind::OutwardAct,
                &OUTWARD_ACT,
            )
        };
        vec![
            tool(
                "search_messages",
                &format!(
                    "Search the user's mail account {address}, newest first. Returns id, thread_id, from, subject, date and snippet per mail."
                ),
                r#"{"type":"object","properties":{"query":{"type":"string","description":"One or more of: words, \"a phrase\", from:, to:, subject:, is:unread, is:read, newer_than:7d, older_than:7d, OR between two terms, and in: with inbox, sent, archive, spam or trash. No other term works. Without in:, it looks in the inbox, the archive and the sent mail. Example: from:anna newer_than:7d"},"max_results":{"type":"integer","description":"Number of mails, 1 to 25. Default 10."}},"required":["query"]}"#,
                ToolKind::Lookup,
                &LOOKUP,
            ),
            tool(
                "get_message",
                &format!(
                    "Read one mail of the user's mail account {address} by id. Returns its headers and plain-text body."
                ),
                r#"{"type":"object","properties":{"id":{"type":"string","description":"Mail id from search_messages of this account"}},"required":["id"]}"#,
                ToolKind::Lookup,
                &LOOKUP,
            ),
            act("archive_message", "Move one mail from the inbox to the archive folder."),
            act("unarchive_message", "Move one mail from the archive folder to the inbox."),
            act("report_spam", "Move one mail to the spam folder."),
            act("unreport_spam", "Move one mail from the spam folder to the inbox."),
        ]
    }

    async fn call(&self, tool: &str, arguments: &str) -> Result<String, ConnectorError> {
        let text = if arguments.trim().is_empty() { "{}" } else { arguments };
        let arguments: Value = serde_json::from_str(text)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(|| ConnectorError("The arguments are not a JSON object".into()))?;
        let result = self.process.call_tool(tool, arguments).await?;
        tracing::debug!(connector = self.name, tool, ok = !result.is_error, "connector call");
        if !result.is_error {
            return Ok(result.text);
        }
        let reads = ["search_messages", "get_message"].contains(&tool);
        if !reads && refused(&result.text) {
            return Err(ConnectorError(CONNECTOR_REFUSED.into()));
        }
        // The program's own two sentences; any other text could hold what the server said.
        let known = [MAIL_SEARCH_REFUSED, MAIL_NOT_FOUND].into_iter().find(|text| *text == result.text);
        Err(ConnectorError(known.unwrap_or("The Connector reported an error").into()))
    }
}

/// The program's error texts for an act that changed nothing. Every other text, including one this list does not know,
/// may follow a change. `tests/mail_imap_connector.rs` pins them.
fn refused(text: &str) -> bool {
    const TEXTS: [&str; 8] = [
        MAIL_NOT_FOUND,
        SIGN_IN_REFUSED,
        "This mail account does not offer that",
        "id is not a mail of this account",
        "the mail account cannot move a mail",
        "the mail account has no folder for that",
        "the mail is in a folder it is not moved from",
        "the mail is not in Spam",
    ];
    TEXTS.contains(&text) || (text.starts_with("Tool ") && text.ends_with(" not found"))
}
