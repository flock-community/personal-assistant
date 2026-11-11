use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};

use crate::port::inbound::{Mail, MailLabel, MailMessage, MailSummary, MailUnavailable};
use crate::port::outbound::Connector;

const CONNECTOR: &str = "gmail";
const INBOX: &str = "in:inbox";
const MAX_HITS: u32 = 25;

/// Reads the mailbox for the user through the Gmail Connector (ADR 0034). It names only the Connector's Lookups, so
/// the Connector's tool list stays the limit, and it writes no Approval or Disclosure: nothing goes to the model.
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

    async fn search(&self, query: &str, max: u32) -> Result<Vec<MailSummary>, MailUnavailable> {
        if !self.configured() {
            return Ok(Vec::new());
        }
        let query = if query.trim().is_empty() { INBOX } else { query.trim() };
        let found = items(
            self.lookup("search_messages", json!({ "query": query, "max_results": max.clamp(1, MAX_HITS) }))
                .await?,
        )?;
        Ok(found
            .iter()
            .filter(|hit| hit.get("id").is_some_and(Value::is_string))
            .map(|hit| MailSummary {
                id: text(hit, "id"),
                from: text(hit, "from"),
                subject: text(hit, "subject"),
                date: text(hit, "date"),
                snippet: text(hit, "snippet"),
            })
            .collect())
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
            from: text(&found, "from"),
            to: text(&found, "to"),
            subject: text(&found, "subject"),
            date: text(&found, "date"),
            body: text(&found, "body"),
            truncated: found.get("truncated").and_then(Value::as_bool).unwrap_or(false),
        }))
    }
}
