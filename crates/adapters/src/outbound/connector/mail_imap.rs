use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use pa_application::feature::{Outcome, Refusal};
use pa_application::port::outbound::{
    CONNECTOR_REFUSED, Connector, ConnectorError, ExtensionStorage, MAIL_NOT_FOUND, MAIL_SEARCH_REFUSALS,
    MAIL_SIGN_IN_REFUSED, StoreError,
};
use pa_domain::connector::{ConnectorTool, ToolKind};
use pa_domain::mail::is_mail_account;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::watch;

use super::ConnectorProcess;
use super::gmail::{HIDDEN_FOLDER, LOOKUP, OUTWARD_ACT, SIGN_IN_REFUSED, SignIn, tool};
use super::gmail_sign_in::login_answer;

/// Whose storage holds the mail accounts the user added.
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
/// (ADR 0022, ADR 0096). It searches and reads, and moves a mail between the inbox, the archive and Spam; the model is
/// offered the two Lookups only (`button_only` of the OutboundPort). The program starts every mail id with the name of
/// the account.
pub struct ImapMailConnector {
    name: String,
    address: String,
    process: ConnectorProcess,
    sign_in: SignIn,
    /// While it is off the account is on offer nowhere and its process does not run.
    on: watch::Sender<bool>,
}

/// What the program gets: this account, and nothing of Gmail or of another account.
fn environment(entry: &MailAccountEntry, test_server: Option<&str>) -> HashMap<String, String> {
    let name = connector_name(&entry.name);
    let variables = [
        ("PATH", "/usr/bin:/bin"),
        ("MAIL_ACCOUNT", &name),
        ("MAIL_ADDRESS", &entry.address),
        ("MAIL_IMAP_HOST", &entry.server),
        ("MAIL_PASSWORD", &entry.password),
    ];
    let test_server = test_server.map(|url| ("MAIL_IMAP_URL", url));
    variables
        .into_iter()
        .chain(test_server)
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

/// The Connector of the account the user gave this name.
pub(super) fn connector_name(account: &str) -> String {
    format!("mail-{account}")
}

/// Has the program log in once at the server of the account. The refusal is one of the program's fixed texts.
pub(super) async fn try_login(program: &str, entry: &MailAccountEntry, test_server: Option<&str>) -> Outcome {
    let answer = login_answer(program, &environment(entry, test_server)).await;
    if answer["ok"] == true {
        return Ok(());
    }
    let key = if answer["about"] == "password" { "password" } else { "server" };
    let reason = answer["error"].as_str().unwrap_or("The login could not be tried. Try again.");
    Err(Refusal::Invalid { key: key.into(), reason: reason.into() })
}

impl ImapMailConnector {
    /// None for an entry whose name is not one of a mail account. `test_server` is a fake server on this machine, in
    /// the place of the server of the entry.
    pub fn new(program: String, entry: MailAccountEntry, test_server: Option<&str>) -> Option<Self> {
        let name = connector_name(&entry.name);
        if !is_mail_account(&name) {
            return None;
        }
        let environment = environment(&entry, test_server);
        let process = ConnectorProcess::new(vec![program], environment, Duration::from_secs(30));
        let sign_in = SignIn::default();
        Some(Self { name, address: entry.address, process, sign_in, on: watch::Sender::new(true) })
    }

    /// Off ends the call under way, and no call starts the process until it is on again.
    pub(super) fn turn(&self, on: bool) {
        self.on.send_replace(on);
    }

    /// Stops the process of an account that is off.
    pub(super) async fn stop(&self) {
        self.process.stop().await;
    }

    /// Goes on with the password of `entry`, from the next call on.
    pub(super) fn renew(&self, entry: &MailAccountEntry, test_server: Option<&str>) {
        self.sign_in.renew(|| self.process.use_environment(environment(entry, test_server)));
    }

    pub(super) fn password_refused(&self) -> bool {
        self.sign_in.refused()
    }

    #[cfg(test)]
    pub(super) async fn runs(&self) -> bool {
        self.process.runs().await
    }

    /// Forgets the password, for an account that was removed.
    pub(super) fn forget(&self) {
        self.process.use_environment(HashMap::new());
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

    fn enabled(&self) -> bool {
        *self.on.borrow()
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
            act("archive_message", "Archive one mail: take it out of the inbox."),
            act("unarchive_message", "Move one archived mail to the inbox."),
            act("report_spam", "Move one mail to Spam."),
            act("unreport_spam", "Move one mail from Spam to the inbox."),
        ]
    }

    async fn call(&self, tool: &str, arguments: &str) -> Result<String, ConnectorError> {
        let text = if arguments.trim().is_empty() { "{}" } else { arguments };
        let arguments: Value = serde_json::from_str(text)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(|| ConnectorError("The arguments are not a JSON object".into()))?;
        let number = self.sign_in.number();
        let mut on = self.on.subscribe();
        let result = tokio::select! {
            biased;
            () = async { on.wait_for(|on| !on).await.map(drop).unwrap_or_default() } => {
                return Err(ConnectorError("The mail account is off".into()));
            }
            result = self.process.call_tool(tool, arguments) => result?,
        };
        self.sign_in.answered(number, &result);
        tracing::debug!(connector = self.name, tool, ok = !result.is_error, "connector call");
        if !result.is_error {
            return Ok(result.text);
        }
        // A password is refused at the login, before any change.
        if result.text == SIGN_IN_REFUSED {
            return Err(ConnectorError(MAIL_SIGN_IN_REFUSED.into()));
        }
        let reads = ["search_messages", "get_message"].contains(&tool);
        if !reads && refused(&result.text) {
            return Err(ConnectorError(CONNECTOR_REFUSED.into()));
        }
        // The program's own sentences; any other text could hold what the server said.
        let mut known = MAIL_SEARCH_REFUSALS.into_iter().chain([MAIL_NOT_FOUND]);
        let known = known.find(|text| *text == result.text);
        Err(ConnectorError(known.unwrap_or("The Connector reported an error").into()))
    }
}

/// The program's error texts for an act that changed nothing. Every other text, including one this list does not know,
/// may follow a change. `tests/mail_imap_connector.rs` pins them.
fn refused(text: &str) -> bool {
    const TEXTS: [&str; 9] = [
        MAIL_NOT_FOUND,
        "the mail server does not take a password",
        "This mail account does not offer that",
        "id is not a mail of this account",
        "the mail account cannot move a mail",
        "the mail account has no folder for that",
        "the mail is in a folder it is not moved from",
        "the mail is not in Spam",
        "the mail is in Trash, Spam or Drafts, not archived",
    ];
    TEXTS.contains(&text)
        || text.starts_with(HIDDEN_FOLDER)
        || (text.starts_with("Tool ") && text.ends_with(" not found"))
}
