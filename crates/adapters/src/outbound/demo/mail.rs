use std::collections::BTreeSet;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use chrono_tz::Tz;
use pa_application::port::outbound::{CONNECTOR_REFUSED, Connector, ConnectorError};
use pa_domain::connector::ConnectorTool;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::outbound::connector::gmail_tools;

const INBOX: &str = "INBOX";
const SPAM: &str = "SPAM";
/// The system labels modify_labels may change, as the Gmail Connector allows.
const ALLOWED_SYSTEM_LABELS: [&str; 3] = ["STARRED", "IMPORTANT", "UNREAD"];
const MAX_RESULTS: usize = 25;
const DEFAULT_RESULTS: usize = 10;
const MAX_LABEL_NAMES: usize = 5;
const SNIPPET_CHARS: usize = 140;

/// `mail.json`: the user's own address, the user labels, and the mails.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MailFixture {
    me: String,
    #[serde(default)]
    labels: Vec<String>,
    messages: Vec<MailEntry>,
}

/// One mail. `hours_ago` places it before the start of the backend. `labels` holds user label names and UNREAD,
/// STARRED or IMPORTANT. `dmarc` is what the Authentication-Results header says, `pass` unless given.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MailEntry {
    id: String,
    hours_ago: f64,
    from: String,
    #[serde(default)]
    to: Option<String>,
    subject: String,
    body: String,
    #[serde(default)]
    labels: Vec<String>,
    #[serde(default)]
    archived: bool,
    #[serde(default)]
    dmarc: Option<String>,
    /// The https link of the `List-Unsubscribe` header, none unless given.
    #[serde(default)]
    unsubscribe_link: Option<String>,
}

#[derive(Clone, Debug)]
struct Mail {
    id: String,
    from: String,
    to: String,
    subject: String,
    body: String,
    date: DateTime<Utc>,
    dmarc: String,
    unsubscribe_link: Option<String>,
    /// Label names; INBOX while it is in the inbox.
    labels: BTreeSet<String>,
}

/// A Gmail Connector over the mails of `mail.json`, kept in memory (ADR 0073). It offers the tools the Gmail adapter
/// declares and answers them in the shapes the Gmail Connector answers with. Archive, its undo and label changes hold
/// until the backend stops.
pub struct DemoMailbox {
    zone: Tz,
    user_labels: Vec<String>,
    mails: Mutex<Vec<Mail>>,
}

impl DemoMailbox {
    pub(super) fn new(fixture: MailFixture, zone: Tz, now: DateTime<Utc>) -> Result<Self, String> {
        let mut mails = Vec::new();
        for entry in fixture.messages {
            if !entry.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(format!("mail.json: the id {} is not a Gmail message id", entry.id));
            }
            if mails.iter().any(|m: &Mail| m.id == entry.id) {
                return Err(format!("mail.json: the id {} is used twice", entry.id));
            }
            let mut labels = BTreeSet::new();
            for label in entry.labels {
                if !ALLOWED_SYSTEM_LABELS.contains(&label.as_str()) && !fixture.labels.contains(&label) {
                    return Err(format!(
                        "mail.json: {} has the label {label}, which is not in labels",
                        entry.id
                    ));
                }
                labels.insert(label);
            }
            if !entry.archived {
                labels.insert(INBOX.into());
            }
            mails.push(Mail {
                id: entry.id,
                from: entry.from,
                to: entry.to.unwrap_or_else(|| fixture.me.clone()),
                subject: entry.subject,
                body: entry.body,
                date: now - Duration::seconds((entry.hours_ago * 3600.0) as i64),
                dmarc: entry.dmarc.unwrap_or_else(|| "pass".into()),
                unsubscribe_link: entry.unsubscribe_link,
                labels,
            });
        }
        mails.sort_by_key(|mail| std::cmp::Reverse(mail.date));
        Ok(Self { zone, user_labels: fixture.labels, mails: Mutex::new(mails) })
    }

    fn answer(&self, tool: &str, arguments: &Value) -> Result<Value, ConnectorError> {
        match tool {
            "search_messages" => self.search(arguments),
            "get_message" => self.get(&string(arguments, "id")?),
            "list_labels" => Ok(self.labels()),
            "modify_labels" => self.modify_labels(arguments),
            "archive_message" => self.inbox(&string(arguments, "message_id")?, false),
            "unarchive_message" => self.inbox(&string(arguments, "message_id")?, true),
            "label_assistant" => self.label_assistant(&string(arguments, "message_id")?),
            "report_spam" => self.spam(&string(arguments, "message_id")?, true),
            "unreport_spam" => self.spam(&string(arguments, "message_id")?, false),
            _ => Err(refused()),
        }
    }

    fn search(&self, arguments: &Value) -> Result<Value, ConnectorError> {
        let query = string(arguments, "query")?;
        if query.trim().is_empty() {
            return Err(refused());
        }
        let size = match arguments.get("max_results") {
            None | Some(Value::Null) => DEFAULT_RESULTS,
            Some(Value::Number(n)) => n.as_u64().ok_or_else(refused)? as usize,
            Some(Value::String(s)) => s.parse().map_err(|_| refused())?,
            Some(_) => return Err(refused()),
        }
        .clamp(1, MAX_RESULTS);
        let now = Utc::now();
        let found: Vec<Value> = self
            .mails
            .lock()
            .expect("not poisoned")
            .iter()
            .filter(|mail| matches(mail, &query, now))
            .map(|mail| self.summary(mail))
            .collect();
        // As the Gmail Connector: without a page_token the answer is the bare list of hits.
        match arguments.get("page_token") {
            None | Some(Value::Null) => Ok(Value::Array(found.into_iter().take(size).collect())),
            Some(Value::String(token)) => {
                let start = match token.as_str() {
                    "" => 0,
                    token => token.strip_prefix("after-").and_then(|n| n.parse().ok()).ok_or_else(refused)?,
                };
                let end = (start + size).min(found.len());
                let page: Vec<Value> = found.get(start..end).unwrap_or_default().to_vec();
                let next = (end < found.len()).then(|| format!("after-{end}"));
                Ok(json!({ "messages": page, "next_page_token": next }))
            }
            Some(_) => Err(refused()),
        }
    }

    fn summary(&self, mail: &Mail) -> Value {
        let snippet: String =
            mail.body.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(SNIPPET_CHARS).collect();
        json!({
            "id": mail.id,
            "from": mail.from,
            "subject": mail.subject,
            "date": mail.date.with_timezone(&self.zone).to_rfc2822(),
            "snippet": snippet,
        })
    }

    fn get(&self, id: &str) -> Result<Value, ConnectorError> {
        let mails = self.mails.lock().expect("not poisoned");
        let mail = mails.iter().find(|mail| mail.id == id).ok_or_else(refused)?;
        let domain = address(&mail.from).and_then(|a| a.split_once('@').map(|(_, d)| d.to_string()));
        let in_inbox = mail.labels.contains(INBOX);
        let in_spam = mail.labels.contains(SPAM);
        Ok(json!({
            "id": mail.id,
            "thread_id": format!("thread-{}", mail.id),
            "from": mail.from,
            "to": mail.to,
            "subject": mail.subject,
            "date": mail.date.with_timezone(&self.zone).to_rfc2822(),
            "body": mail.body,
            "authentication_results": [format!(
                "mx.google.com; dmarc={} header.from={}",
                mail.dmarc,
                domain.unwrap_or_default()
            )],
            "unsubscribe_link": mail.unsubscribe_link,
            "in_inbox": in_inbox,
            "archived": !in_inbox && !in_spam,
            "in_spam": in_spam,
        }))
    }

    fn labels(&self) -> Value {
        let system = [INBOX]
            .into_iter()
            .chain(ALLOWED_SYSTEM_LABELS)
            .map(|name| json!({ "id": name, "name": name, "type": "system" }));
        let user = self
            .user_labels
            .iter()
            .enumerate()
            .map(|(n, name)| json!({ "id": format!("Label_{}", n + 1), "name": name, "type": "user" }));
        Value::Array(system.chain(user).collect())
    }

    fn modify_labels(&self, arguments: &Value) -> Result<Value, ConnectorError> {
        let id = string(arguments, "message_id")?;
        let add = names(arguments, "add")?;
        let remove = names(arguments, "remove")?;
        if add.len() > MAX_LABEL_NAMES
            || remove.len() > MAX_LABEL_NAMES
            || add.is_empty() && remove.is_empty()
        {
            return Err(refused());
        }
        let known =
            |name: &String| ALLOWED_SYSTEM_LABELS.contains(&name.as_str()) || self.user_labels.contains(name);
        if !add.iter().chain(&remove).all(known) || add.iter().any(|name| remove.contains(name)) {
            return Err(refused());
        }
        let mut mails = self.mails.lock().expect("not poisoned");
        let mail = mails.iter_mut().find(|mail| mail.id == id).ok_or_else(refused)?;
        for name in &add {
            mail.labels.insert(name.clone());
        }
        for name in &remove {
            mail.labels.remove(name);
        }
        Ok(json!({ "id": id, "added": add, "removed": remove }))
    }

    fn label_assistant(&self, id: &str) -> Result<Value, ConnectorError> {
        let mut mails = self.mails.lock().expect("not poisoned");
        let mail = mails.iter_mut().find(|mail| mail.id == id).ok_or_else(refused)?;
        mail.labels.insert("Assistant".into());
        Ok(json!({ "id": id, "added": ["Assistant"], "removed": [] }))
    }

    fn spam(&self, id: &str, report: bool) -> Result<Value, ConnectorError> {
        let mut mails = self.mails.lock().expect("not poisoned");
        let mail = mails.iter_mut().find(|mail| mail.id == id).ok_or_else(refused)?;
        // As the Gmail Connector: the undo of a mail that is not in Spam is refused.
        if !report && !mail.labels.contains(SPAM) {
            return Err(refused());
        }
        let (add, remove) = if report { (SPAM, INBOX) } else { (INBOX, SPAM) };
        mail.labels.insert(add.into());
        mail.labels.remove(remove);
        Ok(json!({ "id": id, "in_spam": report }))
    }

    fn inbox(&self, id: &str, in_inbox: bool) -> Result<Value, ConnectorError> {
        let mut mails = self.mails.lock().expect("not poisoned");
        let mail = mails.iter_mut().find(|mail| mail.id == id).ok_or_else(refused)?;
        if in_inbox {
            mail.labels.insert(INBOX.into());
        } else {
            mail.labels.remove(INBOX);
        }
        Ok(json!({ "id": id, "in_inbox": in_inbox }))
    }
}

#[async_trait]
impl Connector for DemoMailbox {
    fn name(&self) -> &str {
        "gmail"
    }

    fn tools(&self) -> Vec<ConnectorTool> {
        gmail_tools()
    }

    async fn call(&self, tool: &str, arguments: &str) -> Result<String, ConnectorError> {
        let text = if arguments.trim().is_empty() { "{}" } else { arguments };
        let parsed: Value = serde_json::from_str(text)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(|| ConnectorError("The arguments are not a JSON object".into()))?;
        let answer = self.answer(tool, &parsed);
        tracing::debug!(connector = "gmail", demo = true, tool, ok = answer.is_ok(), "connector call");
        answer.map(|value| value.to_string())
    }
}

fn refused() -> ConnectorError {
    ConnectorError(CONNECTOR_REFUSED.into())
}

fn string(arguments: &Value, name: &str) -> Result<String, ConnectorError> {
    arguments.get(name).and_then(Value::as_str).map(str::to_string).ok_or_else(refused)
}

fn names(arguments: &Value, name: &str) -> Result<Vec<String>, ConnectorError> {
    match arguments.get(name) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => {
            items.iter().map(|item| item.as_str().map(str::to_string).ok_or_else(refused)).collect()
        }
        Some(_) => Err(refused()),
    }
}

/// The address in `Name <address>`, or the whole text when it has no angle brackets, in lower case.
fn address(header: &str) -> Option<String> {
    let inner = match (header.rfind('<'), header.rfind('>')) {
        (Some(open), Some(close)) if open < close => &header[open + 1..close],
        _ => header,
    };
    let inner = inner.trim().to_lowercase();
    inner.contains('@').then_some(inner)
}

/// A small part of Gmail's search syntax: alternatives joined by `OR`, each a list of terms that must all hold. A term
/// is `in:inbox`, `in:anywhere`, `is:unread`, `is:read`, `is:starred`, `is:important`, `label:`, `from:`, `to:`,
/// `subject:`, `newer_than:` or `older_than:` (with d, h, m or y), or a word or quoted phrase to find in the sender,
/// subject or body. `-` before a term negates it. An operator it does not know holds for every mail.
fn matches(mail: &Mail, query: &str, now: DateTime<Utc>) -> bool {
    let query = query.replace(['(', ')', '{', '}'], " ");
    query.split(" OR ").any(|alternative| terms(alternative).iter().all(|term| holds(mail, term, now)))
}

fn terms(text: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    terms.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        terms.push(current);
    }
    terms
}

fn holds(mail: &Mail, term: &str, now: DateTime<Utc>) -> bool {
    if let Some(negated) = term.strip_prefix('-').filter(|rest| !rest.is_empty()) {
        return !holds(mail, negated, now);
    }
    let has = |label: &str| mail.labels.iter().any(|l| l.eq_ignore_ascii_case(label));
    let contains = |text: &str, needle: &str| text.to_lowercase().contains(&needle.to_lowercase());
    match term.split_once(':') {
        Some(("in", "inbox")) => has(INBOX),
        Some(("in", "spam")) => has(SPAM),
        Some(("in", _)) => true,
        Some(("is", "unread")) => has("UNREAD"),
        Some(("is", "read")) => !has("UNREAD"),
        Some(("is", "starred")) => has("STARRED"),
        Some(("is", "important")) => has("IMPORTANT"),
        Some(("label", name)) => mail.labels.iter().any(|l| l.replace(' ', "-").eq_ignore_ascii_case(name)),
        Some(("from", who)) => contains(&mail.from, who),
        Some(("to", who)) => contains(&mail.to, who),
        Some(("subject", words)) => contains(&mail.subject, words),
        Some(("newer_than", span)) => age(span).is_some_and(|span| mail.date > now - span),
        Some(("older_than", span)) => age(span).is_some_and(|span| mail.date < now - span),
        Some((operator, _)) if operator.chars().all(|c| c.is_ascii_lowercase() || c == '_') => true,
        _ => contains(&mail.from, term) || contains(&mail.subject, term) || contains(&mail.body, term),
    }
}

fn age(span: &str) -> Option<Duration> {
    let (number, unit) = span.split_at(span.len().checked_sub(1)?);
    let n: i64 = number.parse().ok()?;
    Some(match unit {
        "h" => Duration::hours(n),
        "d" => Duration::days(n),
        "m" => Duration::days(30 * n),
        "y" => Duration::days(365 * n),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mailbox() -> DemoMailbox {
        let fixture: MailFixture = serde_json::from_value(json!({
            "me": "Sam <sam@example.com>",
            "labels": ["Housing"],
            "messages": [
                { "id": "m1", "hours_ago": 1, "from": "Anouk <anouk@example.org>", "subject": "Dinner", "body": "Friday at seven?", "labels": ["UNREAD"], "unsubscribe_link": "https://example.org/unsubscribe?u=1" },
                { "id": "m2", "hours_ago": 30, "from": "Landlord <verhuur@example.net>", "subject": "Boiler check", "body": "The engineer comes Tuesday.", "labels": ["Housing"] },
                { "id": "m3", "hours_ago": 200, "from": "News <news@example.com>", "subject": "Weekly", "body": "Old news.", "archived": true, "dmarc": "fail" }
            ]
        }))
        .unwrap();
        DemoMailbox::new(fixture, chrono_tz::Europe::Amsterdam, Utc::now()).unwrap()
    }

    async fn call(mailbox: &DemoMailbox, tool: &str, arguments: Value) -> Result<Value, ConnectorError> {
        let text = mailbox.call(tool, &arguments.to_string()).await?;
        Ok(serde_json::from_str(&text).unwrap())
    }

    fn ids(found: &Value) -> Vec<&str> {
        found.as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap()).collect()
    }

    #[tokio::test]
    async fn a_search_answers_newest_first_and_reads_the_gmail_operators() {
        let mailbox = mailbox();
        assert_eq!(
            ids(&call(&mailbox, "search_messages", json!({ "query": "in:inbox" })).await.unwrap()),
            ["m1", "m2"]
        );
        let read = |q: &str| call(&mailbox, "search_messages", json!({ "query": q }));
        assert_eq!(ids(&read("in:anywhere").await.unwrap()), ["m1", "m2", "m3"]);
        assert_eq!(ids(&read("is:unread").await.unwrap()), ["m1"]);
        assert_eq!(ids(&read("label:housing engineer").await.unwrap()), ["m2"]);
        assert_eq!(ids(&read("from:anouk@example.org OR to:anouk@example.org").await.unwrap()), ["m1"]);
        assert_eq!(ids(&read("newer_than:2d").await.unwrap()), ["m1", "m2"]);
        assert_eq!(ids(&read("-from:anouk boiler").await.unwrap()), ["m2"]);
    }

    #[tokio::test]
    async fn a_search_with_a_page_token_answers_in_pages() {
        let mailbox = mailbox();
        let first = call(
            &mailbox,
            "search_messages",
            json!({ "query": "in:anywhere", "max_results": 2, "page_token": "" }),
        )
        .await
        .unwrap();
        assert_eq!(ids(&first["messages"]), ["m1", "m2"]);
        let token = first["next_page_token"].as_str().unwrap();
        let second = call(
            &mailbox,
            "search_messages",
            json!({ "query": "in:anywhere", "max_results": 2, "page_token": token }),
        )
        .await
        .unwrap();
        assert_eq!(ids(&second["messages"]), ["m3"]);
        assert!(second["next_page_token"].is_null());
    }

    #[tokio::test]
    async fn archive_takes_a_mail_out_of_the_inbox_and_its_undo_puts_it_back() {
        let mailbox = mailbox();
        call(&mailbox, "archive_message", json!({ "message_id": "m1" })).await.unwrap();
        let mail = call(&mailbox, "get_message", json!({ "id": "m1" })).await.unwrap();
        assert_eq!((mail["in_inbox"].as_bool(), mail["archived"].as_bool()), (Some(false), Some(true)));
        call(&mailbox, "unarchive_message", json!({ "message_id": "m1" })).await.unwrap();
        let inbox = call(&mailbox, "search_messages", json!({ "query": "in:inbox" })).await.unwrap();
        assert_eq!(ids(&inbox), ["m1", "m2"]);
    }

    #[tokio::test]
    async fn report_spam_moves_a_mail_to_spam_and_its_undo_puts_it_back_and_refuses_a_mail_not_in_spam() {
        let mailbox = mailbox();
        assert!(call(&mailbox, "unreport_spam", json!({ "message_id": "m1" })).await.is_err());
        call(&mailbox, "report_spam", json!({ "message_id": "m1" })).await.unwrap();
        let mail = call(&mailbox, "get_message", json!({ "id": "m1" })).await.unwrap();
        assert_eq!(
            (mail["in_inbox"].as_bool(), mail["archived"].as_bool(), mail["in_spam"].as_bool()),
            (Some(false), Some(false), Some(true))
        );
        let spam = call(&mailbox, "search_messages", json!({ "query": "in:spam" })).await.unwrap();
        assert_eq!(ids(&spam), ["m1"]);
        call(&mailbox, "unreport_spam", json!({ "message_id": "m1" })).await.unwrap();
        let inbox = call(&mailbox, "search_messages", json!({ "query": "in:inbox" })).await.unwrap();
        assert_eq!(ids(&inbox), ["m1", "m2"]);
        assert!(call(&mailbox, "report_spam", json!({ "message_id": "m9" })).await.is_err());
    }

    #[tokio::test]
    async fn label_assistant_puts_the_label_on_the_mail_and_keeps_it_in_the_inbox() {
        let mailbox = mailbox();
        call(&mailbox, "label_assistant", json!({ "message_id": "m2" })).await.unwrap();
        let found = call(&mailbox, "search_messages", json!({ "query": "label:assistant" })).await.unwrap();
        assert_eq!(ids(&found), ["m2"]);
        let inbox = call(&mailbox, "search_messages", json!({ "query": "in:inbox" })).await.unwrap();
        assert_eq!(ids(&inbox), ["m1", "m2"]);
        assert!(call(&mailbox, "label_assistant", json!({ "message_id": "m9" })).await.is_err());
    }

    #[tokio::test]
    async fn a_mail_carries_its_unsubscribe_link_or_null() {
        let mailbox = mailbox();
        let with = call(&mailbox, "get_message", json!({ "id": "m1" })).await.unwrap();
        assert_eq!(with["unsubscribe_link"], "https://example.org/unsubscribe?u=1");
        let without = call(&mailbox, "get_message", json!({ "id": "m2" })).await.unwrap();
        assert_eq!(without["unsubscribe_link"], json!(null));
    }

    #[tokio::test]
    async fn a_mail_says_what_its_dmarc_check_found_for_the_sender_domain() {
        let mailbox = mailbox();
        let mail = call(&mailbox, "get_message", json!({ "id": "m1" })).await.unwrap();
        assert_eq!(mail["authentication_results"][0], "mx.google.com; dmarc=pass header.from=example.org");
        let spoofed = call(&mailbox, "get_message", json!({ "id": "m3" })).await.unwrap();
        assert_eq!(spoofed["authentication_results"][0], "mx.google.com; dmarc=fail header.from=example.com");
    }

    #[tokio::test]
    async fn labels_change_only_to_labels_that_exist() {
        let mailbox = mailbox();
        let changed = call(
            &mailbox,
            "modify_labels",
            json!({ "message_id": "m1", "add": ["Housing", "STARRED"], "remove": ["UNREAD"] }),
        )
        .await
        .unwrap();
        assert_eq!(changed["added"], json!(["Housing", "STARRED"]));
        let starred = call(&mailbox, "search_messages", json!({ "query": "is:starred" })).await.unwrap();
        assert_eq!(ids(&starred), ["m1"]);
        let refused =
            mailbox.call("modify_labels", r#"{"message_id":"m1","add":["INBOX"]}"#).await.unwrap_err();
        assert_eq!(refused.0, CONNECTOR_REFUSED);
        let unknown = mailbox.call("get_message", r#"{"id":"nope"}"#).await.unwrap_err();
        assert_eq!(unknown.0, CONNECTOR_REFUSED);
    }
}
