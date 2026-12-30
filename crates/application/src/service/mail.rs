use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::mail::{GMAIL, account_of, is_mail_account};
use serde_json::{Value, json};

use crate::port::inbound::{
    MAIL_CAP, Mail, MailAccount, MailAct, MailLabel, MailListRefused, MailMessage, MailSearch, MailSummary,
    MailUnavailable,
};
use crate::port::outbound::{Connector, MAIL_NOT_FOUND, MAIL_SEARCH_REFUSALS, MAIL_SIGN_IN_REFUSED};

const INBOX: &str = "in:inbox";
/// The Connector's most hits for one call.
const PAGE: u32 = 25;

/// Reads the mail accounts for the user, each through its own Connector (ADR 0034). It names only the Connector's
/// Lookups, so the Connector's tool list stays the limit, and it writes no Approval or Disclosure: nothing goes to the
/// model. The Mail tab's changes to the mailbox go through `MailActService` and the OutboundPort (ADR 0066).
pub struct MailService {
    accounts: Vec<Arc<dyn Connector>>,
}

impl MailService {
    pub fn new(connectors: &[Arc<dyn Connector>]) -> Self {
        let mut accounts: Vec<_> = connectors.iter().filter(|c| is_mail_account(c.name())).cloned().collect();
        accounts.sort_by_key(|account| account.name() != GMAIL);
        Self { accounts }
    }

    fn enabled(&self) -> impl Iterator<Item = &Arc<dyn Connector>> {
        self.accounts.iter().filter(|account| account.enabled())
    }

    async fn lookup(&self, tool: &str, account: &str, arguments: Value) -> Result<Value, LookupFailed> {
        let connector = self.enabled().find(|c| c.name() == account).ok_or(LookupFailed::Unavailable)?;
        let text = connector.call(tool, &arguments.to_string()).await.map_err(|e| match e.0.as_str() {
            MAIL_NOT_FOUND => LookupFailed::NotFound,
            MAIL_SIGN_IN_REFUSED => LookupFailed::SignInRefused,
            text => match MAIL_SEARCH_REFUSALS.into_iter().find(|refusal| *refusal == text) {
                Some(refusal) => LookupFailed::SearchRefused(refusal),
                None => LookupFailed::Unavailable,
            },
        })?;
        serde_json::from_str(&text).map_err(|_| LookupFailed::Unavailable)
    }
}

/// Whether what is made about this mail may be stored: always for Gmail, and else while its account is in use. A removal
/// deletes what was stored for the account, so nothing may come after it.
pub(super) fn may_store(mail: &dyn Mail, mail_id: &str) -> bool {
    let account = account_of(mail_id);
    account == GMAIL || mail.accounts().iter().any(|own| own.id == account)
}

enum LookupFailed {
    Unavailable,
    SearchRefused(&'static str),
    SignInRefused,
    NotFound,
}

impl From<LookupFailed> for MailUnavailable {
    fn from(_: LookupFailed) -> Self {
        MailUnavailable
    }
}

fn view(account: &dyn Connector) -> MailAccount {
    let tools = account.tools();
    let offers = |name: &str| tools.iter().any(|tool| tool.name == name);
    let id = account.name();
    MailAccount {
        id: id.into(),
        name: id.strip_prefix("mail-").unwrap_or("Gmail").into(),
        address: account.address().map(str::to_string),
        labels: offers("list_labels"),
        archive: offers(MailAct::Archive.tool()),
        spam: offers(MailAct::ReportSpam.tool()),
    }
}

fn text(item: &Value, key: &str) -> String {
    item.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn items(value: Value) -> Result<Vec<Value>, MailUnavailable> {
    match value {
        Value::Array(items) => Ok(items),
        _ => Err(MailUnavailable),
    }
}

#[async_trait]
impl Mail for MailService {
    fn configured(&self) -> bool {
        self.accounts.iter().any(|account| account.name() == GMAIL)
    }

    async fn labels(&self) -> Result<Vec<MailLabel>, MailUnavailable> {
        if !self.configured() {
            return Ok(Vec::new());
        }
        let found = items(self.lookup("list_labels", GMAIL, json!({})).await?)?;
        Ok(found
            .iter()
            .filter(|label| label.get("id").is_some_and(Value::is_string))
            .map(|label| MailLabel {
                id: text(label, "id"),
                name: text(label, "name"),
                kind: text(label, "type"),
            })
            .collect())
    }

    async fn search(&self, query: &str, after: Option<&str>) -> Result<MailSearch, MailUnavailable> {
        if !self.configured() {
            return Ok(MailSearch { messages: Vec::new(), next: None, capped: false });
        }
        self.list(GMAIL, query, after).await.map_err(|_| MailUnavailable)
    }

    fn accounts(&self) -> Vec<MailAccount> {
        self.enabled().map(|account| view(account.as_ref())).collect()
    }

    async fn list(
        &self,
        account: &str,
        query: &str,
        after: Option<&str>,
    ) -> Result<MailSearch, MailListRefused> {
        let query = if query.trim().is_empty() { INBOX } else { query.trim() };
        // `after` is "<mails read so far>:<Gmail page token>". The count keeps the cap across pages; a token that does
        // not read that way starts again from the newest mail.
        let (read, token) = after
            .and_then(|after| after.split_once(':'))
            .and_then(|(read, token)| Some((read.parse::<u32>().ok()?, token)))
            .unwrap_or((0, ""));
        if read >= MAIL_CAP {
            return Ok(MailSearch { messages: Vec::new(), next: None, capped: true });
        }
        let take = PAGE.min(MAIL_CAP - read);
        let arguments = json!({ "query": query, "max_results": take, "page_token": token });
        let page = self.lookup("search_messages", account, arguments).await.map_err(|e| match e {
            LookupFailed::SearchRefused(why) => MailListRefused::Query(why),
            LookupFailed::SignInRefused => MailListRefused::SignIn,
            LookupFailed::Unavailable | LookupFailed::NotFound => MailUnavailable.into(),
        })?;
        let found = items(page.get("messages").cloned().unwrap_or(Value::Null))?;
        let messages: Vec<MailSummary> = found
            .iter()
            .filter(|hit| hit.get("id").is_some_and(Value::is_string))
            .map(|hit| MailSummary {
                id: text(hit, "id"),
                thread_id: text(hit, "thread_id"),
                from: text(hit, "from"),
                subject: text(hit, "subject"),
                date: text(hit, "date"),
                snippet: text(hit, "snippet"),
            })
            .take(take as usize)
            .collect();
        let read = read + found.len().min(take as usize) as u32;
        let more = page.get("next_page_token").and_then(Value::as_str).filter(|t| !t.is_empty());
        Ok(match more {
            Some(_) if read >= MAIL_CAP => MailSearch { messages, next: None, capped: true },
            Some(more) => MailSearch { messages, next: Some(format!("{read}:{more}")), capped: false },
            None => MailSearch { messages, next: None, capped: false },
        })
    }

    async fn message(&self, id: &str) -> Result<Option<MailMessage>, MailUnavailable> {
        let account = account_of(id);
        if account == GMAIL && !self.configured() {
            return Ok(None);
        }
        let found = match self.lookup("get_message", account, json!({ "id": id })).await {
            Err(LookupFailed::NotFound) => return Ok(None),
            found => found?,
        };
        if !found.get("id").is_some_and(Value::is_string) {
            return Ok(None);
        }
        Ok(Some(MailMessage {
            id: text(&found, "id"),
            thread_id: text(&found, "thread_id"),
            from: text(&found, "from"),
            to: text(&found, "to"),
            subject: text(&found, "subject"),
            date: text(&found, "date"),
            body: text(&found, "body"),
            authentication_results: found
                .get("authentication_results")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect(),
            unsubscribe_link: found.get("unsubscribe_link").and_then(Value::as_str).map(str::to_string),
            truncated: found.get("truncated").and_then(Value::as_bool).unwrap_or(false),
            in_inbox: found.get("in_inbox").and_then(Value::as_bool).unwrap_or(false),
            archived: found.get("archived").and_then(Value::as_bool).unwrap_or(false),
            in_spam: found.get("in_spam").and_then(Value::as_bool).unwrap_or(false),
        }))
    }
}
