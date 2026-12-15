use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};

use crate::port::inbound::{
    MAIL_CAP, Mail, MailLabel, MailMessage, MailSearch, MailSummary, MailUnavailable,
};
use crate::port::outbound::Connector;

pub(crate) const CONNECTOR: &str = "gmail";
const INBOX: &str = "in:inbox";
/// The Connector's most hits for one call.
const PAGE: u32 = 25;

/// Reads the mailbox for the user through the Gmail Connector (ADR 0034). It names only the Connector's Lookups, so
/// the Connector's tool list stays the limit, and it writes no Approval or Disclosure: nothing goes to the model. The
/// Mail tab's changes to the mailbox go through `MailActService` and the OutboundPort (ADR 0066).
pub struct MailService {
    gmail: Option<Arc<dyn Connector>>,
}

impl MailService {
    pub fn new(connectors: &[Arc<dyn Connector>]) -> Self {
        Self { gmail: connectors.iter().find(|c| c.name() == CONNECTOR).cloned() }
    }

    async fn lookup(&self, tool: &str, arguments: Value) -> Result<Value, MailUnavailable> {
        let gmail = self.gmail.as_ref().ok_or(MailUnavailable)?;
        let text = gmail.call(tool, &arguments.to_string()).await.map_err(|_| MailUnavailable)?;
        serde_json::from_str(&text).map_err(|_| MailUnavailable)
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
        self.gmail.is_some()
    }

    async fn labels(&self) -> Result<Vec<MailLabel>, MailUnavailable> {
        if !self.configured() {
            return Ok(Vec::new());
        }
        let found = items(self.lookup("list_labels", json!({})).await?)?;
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
        let page = self
            .lookup("search_messages", json!({ "query": query, "max_results": take, "page_token": token }))
            .await?;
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
        if !self.configured() {
            return Ok(None);
        }
        let found = self.lookup("get_message", json!({ "id": id })).await?;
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
