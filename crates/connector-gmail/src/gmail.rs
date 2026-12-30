//! Gmail REST v1. GET: users.messages.list, users.messages.get and users.labels.list. POST: users.messages.modify,
//! only to apply or remove labels that exist, to remove or add INBOX for archive and its undo (ADR 0066), to swap
//! INBOX and SPAM for report_spam and its undo (ADR 0078), and users.labels.create for the one label "Assistant"
//! (ADR 0075). Nothing else is called.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use serde_json::{Value, json};

use crate::http::HttpTransport;
use crate::message_text::{self, take};
use crate::server::Mailbox;
use crate::token::AccessTokenSource;
use crate::{Failure, invalid};

pub const MAX_BODY_CHARS: usize = 30_000;
pub const MAX_LABEL_NAMES: usize = 5;

/// The system labels modify_labels may change. INBOX, TRASH, SPAM, SENT and DRAFT are left out, so this tool cannot
/// archive or delete.
pub const ALLOWED_SYSTEM_LABELS: [&str; 3] = ["STARRED", "IMPORTANT", "UNREAD"];

/// The one label archive_message removes and unarchive_message adds. No tool reaches it any other way.
const INBOX: &str = "INBOX";

/// The one label report_spam adds and unreport_spam removes (ADR 0078). Only those two functions put it into a request.
const SPAM: &str = "SPAM";

/// The one label `label_assistant` creates and applies. The name is fixed here: no argument reaches it.
pub(crate) const ASSISTANT_LABEL: &str = "Assistant";

/// A mail with one of these labels is not archived, so unarchive_message refuses it before the POST (ADR 0066). The
/// list is only read; no request adds or removes these labels. SENT is left out: a mail sent to yourself is archived
/// and put back as any other (decision #33).
const NOT_ARCHIVED: [&str; 3] = ["TRASH", "SPAM", "DRAFT"];

pub(crate) static PAGE_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\x21-\x7E]{1,1024}$").expect("a valid pattern"));

static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new("^[A-Za-z0-9_-]{1,64}$").expect("a valid pattern"));

/// An id that starts with `mail-` is one of another mail account, so Google never sees it.
fn is_message_id(id: &str) -> bool {
    ID.is_match(id) && !id.starts_with("mail-")
}

#[derive(Debug, Serialize)]
pub struct MessageSummary {
    pub id: String,
    pub thread_id: String,
    pub from: String,
    pub subject: String,
    pub date: String,
    pub snippet: String,
}

/// A search result with a page token, for a client that reads more than one page. A search without a `page_token`
/// argument answers with the bare list of hits.
#[derive(Debug, Serialize)]
pub struct SearchPage {
    pub messages: Vec<MessageSummary>,
    pub next_page_token: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MessageDetail {
    pub id: String,
    pub thread_id: String,
    pub from: String,
    pub to: String,
    pub subject: String,
    pub date: String,
    pub body: String,
    pub authentication_results: Vec<String>,
    /// The https link of the `List-Unsubscribe` header, checked by [`message_text::unsubscribe_link`].
    pub unsubscribe_link: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
    pub in_inbox: bool,
    /// Out of the inbox and in none of Trash, Spam and Drafts: Move to inbox applies to it.
    pub archived: bool,
    pub in_spam: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Label {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
}

/// What archive_message and unarchive_message did: the mail is now out of the inbox, or in it.
#[derive(Debug, Serialize)]
pub struct InboxChange {
    pub id: String,
    pub in_inbox: bool,
}

/// What report_spam and unreport_spam did: the mail is now in Spam, or back in the inbox.
#[derive(Debug, Serialize)]
pub struct SpamChange {
    pub id: String,
    pub in_spam: bool,
}

#[derive(Debug, Serialize)]
pub struct LabelChange {
    pub id: String,
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

pub struct GmailApi {
    base_url: String,
    tokens: AccessTokenSource,
    http: HttpTransport,
}

impl GmailApi {
    pub fn new(base_url: &str, tokens: AccessTokenSource, http: HttpTransport) -> Self {
        Self { base_url: base_url.trim_end_matches('/').to_string(), tokens, http }
    }
}

impl Mailbox for GmailApi {
    /// Listed ids that are not message ids are skipped.
    ///
    /// One page of a search. `page_token` is the `next_page_token` of the page before; an empty one asks for the first.
    async fn search_page(
        &self,
        query: &str,
        max_results: u32,
        page_token: Option<&str>,
    ) -> Result<SearchPage, Failure> {
        let query: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
        let token = match page_token.filter(|token| !token.is_empty()) {
            None => String::new(),
            Some(token) if PAGE_TOKEN.is_match(token) => {
                format!(
                    "&pageToken={}",
                    url::form_urlencoded::byte_serialize(token.as_bytes()).collect::<String>()
                )
            }
            Some(_) => return Err(invalid("page_token is not a Gmail page token")),
        };
        let listing = self
            .get_json(&format!("/gmail/v1/users/me/messages?q={query}&maxResults={max_results}{token}"))
            .await?;
        let next_page_token = listing
            .get("nextPageToken")
            .and_then(Value::as_str)
            .filter(|t| PAGE_TOKEN.is_match(t))
            .map(str::to_string);
        let mut hits = Vec::new();
        for entry in listing.get("messages").and_then(Value::as_array).into_iter().flatten() {
            let id = entry.get("id").and_then(Value::as_str).ok_or(Failure::Unusable)?;
            if !is_message_id(id) {
                continue;
            }
            let message = self
                .get_json(&format!(
                    "/gmail/v1/users/me/messages/{id}?format=metadata&metadataHeaders=From&metadataHeaders=Subject&metadataHeaders=Date"
                ))
                .await?;
            let payload = message.get("payload").cloned().unwrap_or(Value::Null);
            hits.push(MessageSummary {
                id: id.to_string(),
                thread_id: message.get("threadId").and_then(Value::as_str).unwrap_or_default().to_string(),
                from: message_text::header(&payload, "From"),
                subject: message_text::header(&payload, "Subject"),
                date: message_text::header(&payload, "Date"),
                snippet: message.get("snippet").and_then(Value::as_str).unwrap_or_default().to_string(),
            });
        }
        Ok(SearchPage { messages: hits, next_page_token })
    }

    /// The body is cut at [`MAX_BODY_CHARS`] characters, and `truncated` says so.
    async fn get(&self, id: &str) -> Result<MessageDetail, Failure> {
        if !is_message_id(id) {
            return Err(invalid("id is not a Gmail message id"));
        }
        let message = self.get_json(&format!("/gmail/v1/users/me/messages/{id}?format=full")).await?;
        let payload = message.get("payload").cloned().unwrap_or(Value::Null);
        let body = message_text::body(&payload)?;
        let kept = take(&body, MAX_BODY_CHARS);
        let labels = label_ids(&message);
        Ok(MessageDetail {
            id: id.to_string(),
            thread_id: message.get("threadId").and_then(Value::as_str).unwrap_or_default().to_string(),
            from: message_text::header(&payload, "From"),
            to: message_text::header(&payload, "To"),
            subject: message_text::header(&payload, "Subject"),
            date: message_text::header(&payload, "Date"),
            authentication_results: message_text::headers(&payload, "Authentication-Results"),
            unsubscribe_link: message_text::unsubscribe_link(&payload),
            truncated: kept.len() < body.len(),
            body: kept.to_string(),
            in_inbox: labels.contains(&INBOX),
            archived: is_archived(&labels),
            in_spam: is_in_spam(&labels),
        })
    }

    /// A label that does not say it is a user label is listed as a system label, which modify_labels refuses.
    async fn list_labels(&self) -> Result<Vec<Label>, Failure> {
        let listing = self.get_json("/gmail/v1/users/me/labels").await?;
        listing
            .get("labels")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|label| {
                let text = |key: &str| label.get(key).and_then(Value::as_str).map(str::to_string);
                Ok(Label {
                    id: text("id").ok_or(Failure::Unusable)?,
                    name: text("name").ok_or(Failure::Unusable)?,
                    kind: text("type").unwrap_or_else(|| "system".into()),
                })
            })
            .collect()
    }

    /// Names are resolved to ids first, and every check is made before the one POST is sent.
    async fn modify_labels(
        &self,
        message_id: &str,
        add: &[String],
        remove: &[String],
    ) -> Result<LabelChange, Failure> {
        if !is_message_id(message_id) {
            return Err(invalid("message_id is not a Gmail message id"));
        }
        label_names_accepted(add, remove)?;
        let (adding, removing) = named_labels(self.list_labels().await?, add, remove)?;
        let ids = |labels: &[Label]| labels.iter().map(|l| l.id.clone()).collect::<Vec<_>>();
        self.modify(message_id, &ids(&adding), &ids(&removing)).await?;
        let names = |labels: Vec<Label>| labels.into_iter().map(|l| l.name).collect();
        Ok(LabelChange { id: message_id.to_string(), added: names(adding), removed: names(removing) })
    }

    /// Applies the label "Assistant" to the message, and creates the label first when the user has none by that name
    /// (Gmail compares label names without regard to case). Nothing else is added or removed. The labels are listed on
    /// every call and no id is kept, so a label the user renamed or deleted is never written.
    async fn label_assistant(&self, message_id: &str) -> Result<LabelChange, Failure> {
        if !is_message_id(message_id) {
            return Err(invalid("message_id is not a Gmail message id"));
        }
        let done = LabelChange {
            id: message_id.to_string(),
            added: vec![ASSISTANT_LABEL.to_string()],
            removed: Vec::new(),
        };
        let existing = self
            .list_labels()
            .await?
            .into_iter()
            .find(|label| label.kind == "user" && label.name.eq_ignore_ascii_case(ASSISTANT_LABEL));
        let (id, created) = match existing {
            Some(label) => (label.id, false),
            None => {
                let body = json!({
                    "name": ASSISTANT_LABEL,
                    "labelListVisibility": "labelShow",
                    "messageListVisibility": "show"
                })
                .to_string();
                let label = self.post("/gmail/v1/users/me/labels", body).await?;
                (label.get("id").and_then(Value::as_str).ok_or(Failure::Unusable)?.to_string(), true)
            }
        };
        // A 4xx here would read as "Gmail changed nothing", which is false once the label was created.
        match self.modify(message_id, &[id], &[]).await {
            Err(_) if created => Err(Failure::Unusable),
            other => other.map(|()| done),
        }
    }

    /// Removes INBOX from the message, and nothing else.
    async fn archive(&self, message_id: &str) -> Result<InboxChange, Failure> {
        self.inbox(message_id, false).await
    }

    /// Adds INBOX to an archived message, and nothing else. Reads its labels first, and refuses a mail in Trash, Spam
    /// or Drafts before the POST.
    async fn unarchive(&self, message_id: &str) -> Result<InboxChange, Failure> {
        if !is_message_id(message_id) {
            return Err(invalid("message_id is not a Gmail message id"));
        }
        let message =
            self.get_json(&format!("/gmail/v1/users/me/messages/{message_id}?format=minimal")).await?;
        if label_ids(&message).iter().any(|id| NOT_ARCHIVED.contains(id)) {
            return Err(invalid("the mail is in Trash, Spam or Drafts, not archived"));
        }
        self.inbox(message_id, true).await
    }

    /// Adds SPAM and removes INBOX, and nothing else. Reads nothing first.
    async fn report_spam(&self, message_id: &str) -> Result<SpamChange, Failure> {
        if !is_message_id(message_id) {
            return Err(invalid("message_id is not a Gmail message id"));
        }
        self.modify(message_id, &[SPAM.to_string()], &[INBOX.to_string()]).await?;
        Ok(SpamChange { id: message_id.to_string(), in_spam: true })
    }

    /// Adds INBOX and removes SPAM, and nothing else. Reads the labels first and refuses a mail without SPAM before
    /// the POST.
    async fn unreport_spam(&self, message_id: &str) -> Result<SpamChange, Failure> {
        if !is_message_id(message_id) {
            return Err(invalid("message_id is not a Gmail message id"));
        }
        let message =
            self.get_json(&format!("/gmail/v1/users/me/messages/{message_id}?format=minimal")).await?;
        if !label_ids(&message).contains(&SPAM) {
            return Err(invalid("the mail is not in Spam"));
        }
        self.modify(message_id, &[INBOX.to_string()], &[SPAM.to_string()]).await?;
        Ok(SpamChange { id: message_id.to_string(), in_spam: false })
    }
}

impl GmailApi {
    async fn inbox(&self, message_id: &str, in_inbox: bool) -> Result<InboxChange, Failure> {
        if !is_message_id(message_id) {
            return Err(invalid("message_id is not a Gmail message id"));
        }
        let inbox = [INBOX.to_string()];
        let (add, remove): (&[String], &[String]) = if in_inbox { (&inbox, &[]) } else { (&[], &inbox) };
        self.modify(message_id, add, remove).await?;
        Ok(InboxChange { id: message_id.to_string(), in_inbox })
    }

    /// The POST of users.messages.modify. `message_id` is checked by the caller.
    async fn modify(&self, message_id: &str, add: &[String], remove: &[String]) -> Result<(), Failure> {
        let body = json!({ "addLabelIds": add, "removeLabelIds": remove }).to_string();
        self.post(&format!("/gmail/v1/users/me/messages/{message_id}/modify"), body).await.map(drop)
    }

    /// The one place the Connector sends a POST. Its callers are `modify` and `label_assistant`.
    async fn post(&self, path: &str, body: String) -> Result<Value, Failure> {
        let token = self.tokens.current().await?;
        let response = self.http.post_json(&format!("{}{path}", self.base_url), &token, body).await?;
        if response.status != 200 {
            return Err(Failure::Gmail(response.status));
        }
        serde_json::from_str::<Value>(&response.body).ok().filter(Value::is_object).ok_or(Failure::Unusable)
    }

    async fn get_json(&self, path: &str) -> Result<Value, Failure> {
        let token = self.tokens.current().await?;
        let response = self.http.get(&format!("{}{path}", self.base_url), &token).await?;
        if response.status != 200 {
            return Err(Failure::Gmail(response.status));
        }
        serde_json::from_str::<Value>(&response.body).ok().filter(Value::is_object).ok_or(Failure::Unusable)
    }
}

/// The checks of modify_labels that need no label list.
pub(crate) fn label_names_accepted(add: &[String], remove: &[String]) -> Result<(), Failure> {
    if add.len() > MAX_LABEL_NAMES || remove.len() > MAX_LABEL_NAMES {
        return Err(invalid(format!("add and remove take at most {MAX_LABEL_NAMES} label names each")));
    }
    if add.is_empty() && remove.is_empty() {
        return Err(invalid("add or remove must name at least one label"));
    }
    Ok(())
}

/// The labels of `listed` that `add` and `remove` name. Fails on a name that is not listed, on a system label
/// modify_labels does not change, and on a label named on both sides.
pub(crate) fn named_labels(
    listed: Vec<Label>,
    add: &[String],
    remove: &[String],
) -> Result<(Vec<Label>, Vec<Label>), Failure> {
    let known: HashMap<String, Label> = listed.into_iter().map(|label| (label.name.clone(), label)).collect();
    let resolve = |names: &[String]| -> Result<Vec<Label>, Failure> {
        let mut resolved: Vec<Label> = Vec::new();
        for name in names {
            if resolved.iter().any(|label| &label.name == name) {
                continue;
            }
            let label = known.get(name).ok_or_else(|| invalid("a label name is not an existing label"))?;
            if label.kind != "user" && !ALLOWED_SYSTEM_LABELS.contains(&label.name.as_str()) {
                return Err(invalid("a label name is a system label this tool does not change"));
            }
            resolved.push(label.clone());
        }
        Ok(resolved)
    };
    let (adding, removing) = (resolve(add)?, resolve(remove)?);
    if adding.iter().any(|a| removing.iter().any(|r| r.id == a.id)) {
        return Err(invalid("a label is both added and removed"));
    }
    Ok((adding, removing))
}

fn label_ids(message: &Value) -> Vec<&str> {
    message
        .get("labelIds")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn is_archived(labels: &[&str]) -> bool {
    !labels.contains(&INBOX) && !labels.iter().any(|id| NOT_ARCHIVED.contains(id))
}

fn is_in_spam(labels: &[&str]) -> bool {
    labels.contains(&SPAM)
}
