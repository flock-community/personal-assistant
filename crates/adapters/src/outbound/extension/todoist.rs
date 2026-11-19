//! The Extension for Todoist (ADR 0046, ADR 0047, ADR 0049): one read of the changes through the Sync endpoint, one read
//! of one task, and one write: a command `item_close` or `item_uncomplete` through the Sync endpoint. The token is a
//! credential, so no log line and no error names it, and its client reaches only the origin of the configured address,
//! over HTTPS (or loopback, for tests), without redirects.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime};
use chrono_tz::Tz;
use pa_application::port::outbound::{BlockedCallLog, ExtensionError, TaskExtension};
use pa_domain::tasks::{Completion, RemoteProject, RemoteTask, Removal, TaskChanges};
use serde::Deserialize;

use crate::outbound::egress::{Egress, GuardedClient};

const MAX_BODY_BYTES: usize = 20_000_000;
const CONNECTOR: &str = "todoist";

pub struct TodoistExtension {
    client: GuardedClient,
    base: String,
    token: String,
}

impl TodoistExtension {
    /// `base_url` must be https, or http on a loopback host (for tests). The client reaches that origin only.
    pub fn new(base_url: &str, token: &str, blocked: Arc<dyn BlockedCallLog>) -> Result<Self, String> {
        let url = reqwest::Url::parse(base_url).map_err(|_| "connectors.todoist.url is not an address")?;
        let loopback = url.host_str().is_some_and(|host| {
            host == "localhost"
                || host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
        });
        if !(url.scheme() == "https" || url.scheme() == "http" && loopback) {
            return Err("connectors.todoist.url is not an https address".into());
        }
        let client = Egress::allowing([base_url], blocked)
            .client(|builder| {
                builder.connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(30))
            })
            .map_err(|_| "could not build the HTTP client".to_string())?;
        Ok(Self { client, base: base_url.trim_end_matches('/').into(), token: token.into() })
    }

    /// The body of a 200 answer. No error carries the token or a body.
    async fn body(&self, request: reqwest::RequestBuilder) -> Result<Option<Vec<u8>>, ExtensionError> {
        let mut response =
            request.header("Authorization", format!("Bearer {}", self.token)).send().await.map_err(|e| {
                ExtensionError(if e.is_timeout() { "timed out" } else { "not reached" }.into())
            })?;
        let status = response.status().as_u16();
        if status == 404 {
            return Ok(None);
        }
        if status != 200 {
            return Err(ExtensionError(format!("status {status}")));
        }
        let mut body = Vec::new();
        while let Some(chunk) =
            response.chunk().await.map_err(|_| ExtensionError("unreadable body".into()))?
        {
            body.extend_from_slice(&chunk);
            if body.len() > MAX_BODY_BYTES {
                return Err(ExtensionError("body too long".into()));
            }
        }
        Ok(Some(body))
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Due {
    date: Option<String>,
    timezone: Option<String>,
    string: Option<String>,
    is_recurring: bool,
}

// A tombstone has an empty `content` and may lack the rest, so every field but `id` has a default.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Item {
    id: String,
    project_id: String,
    parent_id: Option<String>,
    child_order: i64,
    content: String,
    description: String,
    checked: bool,
    is_deleted: bool,
    due: Option<Due>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Project {
    id: String,
    name: String,
    is_deleted: bool,
    is_archived: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Answer {
    full_sync: bool,
    sync_token: String,
    items: Vec<Item>,
    projects: Vec<Project>,
}

fn check_id(id: &str) -> Result<(), ExtensionError> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(ExtensionError("not an id".into()));
    }
    Ok(())
}

/// The answer to a command: the status of each command by its uuid, "ok" or an error object.
#[derive(Deserialize, Default)]
#[serde(default)]
struct CommandAnswer {
    sync_status: std::collections::HashMap<String, serde_json::Value>,
}

/// The day a task is due. A time at UTC with a zone is the day in that zone; any other form is its own first ten
/// characters. A date that does not parse gives no day.
fn due_day(due: &Due) -> Option<NaiveDate> {
    let date = due.date.as_deref()?;
    let zone = due.timezone.as_deref().and_then(|name| name.parse::<Tz>().ok());
    if let (Some(instant), Some(zone)) = (date.strip_suffix('Z'), zone) {
        let utc = NaiveDateTime::parse_from_str(instant, "%Y-%m-%dT%H:%M:%S%.f").ok()?;
        return Some(utc.and_utc().with_timezone(&zone).date_naive());
    }
    date.get(..10)?.parse().ok()
}

impl From<Item> for RemoteTask {
    fn from(item: Item) -> Self {
        let due = item.due.unwrap_or_default();
        RemoteTask {
            id: item.id,
            project_id: item.project_id,
            parent: item.parent_id,
            title: item.content,
            description: item.description,
            done: item.checked,
            due: due_day(&due),
            repeats: due.string.filter(|_| due.is_recurring),
        }
    }
}

#[async_trait]
impl TaskExtension for TodoistExtension {
    fn connector(&self) -> &str {
        CONNECTOR
    }

    async fn changes(&self, since: Option<&str>) -> Result<TaskChanges, ExtensionError> {
        // reqwest is built without its form feature, so the form body is written with the URL serializer.
        let mut form = reqwest::Url::parse("http://form.invalid/").expect("a fixed address");
        form.query_pairs_mut()
            .append_pair("sync_token", since.unwrap_or("*"))
            .append_pair("resource_types", r#"["items","projects"]"#);
        let request = self
            .client
            .post(format!("{}/api/v1/sync", self.base))
            .map_err(|_| ExtensionError("blocked".into()))?
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(form.query().unwrap_or_default().to_string());
        let body = self.body(request).await?.ok_or_else(|| ExtensionError("status 404".into()))?;
        let answer: Answer =
            serde_json::from_slice(&body).map_err(|_| ExtensionError("unreadable answer".into()))?;
        // An answer with no point would be stored as the point and make the next read start from nothing.
        if answer.sync_token.is_empty() {
            return Err(ExtensionError("unreadable answer".into()));
        }
        let mut changes =
            TaskChanges { everything: answer.full_sync, next: answer.sync_token, ..Default::default() };
        for project in answer.projects {
            if project.is_deleted {
                changes.removed_projects.push(project.id);
            } else {
                changes.projects.push(RemoteProject {
                    id: project.id,
                    name: project.name,
                    archived: project.is_archived,
                });
            }
        }
        let mut items = answer.items;
        items.sort_by_key(|item| item.child_order);
        for item in items {
            if item.is_deleted {
                changes.removed.push((item.id, Removal::Deleted));
            } else {
                changes.tasks.push(item.into());
            }
        }
        Ok(changes)
    }

    /// 200 answers a task, also a completed one; 404 means it is deleted. An item marked deleted is deleted too.
    async fn task(&self, id: &str) -> Result<Option<RemoteTask>, ExtensionError> {
        check_id(id)?;
        let request = self
            .client
            .get(format!("{}/api/v1/tasks/{id}", self.base))
            .map_err(|_| ExtensionError("blocked".into()))?;
        let Some(body) = self.body(request).await? else { return Ok(None) };
        let item: Item =
            serde_json::from_slice(&body).map_err(|_| ExtensionError("unreadable answer".into()))?;
        Ok((!item.is_deleted).then(|| item.into()))
    }

    /// `item_close` completes the task as the Todoist apps do: a task that repeats stays not done and moves to its next
    /// day. `item_uncomplete` reopens it. The key is the command's uuid, which Todoist does not carry out twice. The
    /// task is then read back by id and returned as it is. A command that is not "ok" is accepted only when the task
    /// already is in the state asked for, such as a reopen of a task that is open. 404 on the read back means gone.
    async fn complete(&self, id: &str, done: bool, key: &str) -> Result<Option<Completion>, ExtensionError> {
        check_id(id)?;
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(ExtensionError("not a key".into()));
        }
        let commands = serde_json::json!([{
            "type": if done { "item_close" } else { "item_uncomplete" },
            "uuid": key,
            "args": { "id": id },
        }]);
        let mut form = reqwest::Url::parse("http://form.invalid/").expect("a fixed address");
        form.query_pairs_mut().append_pair("commands", &commands.to_string());
        let request = self
            .client
            .post(format!("{}/api/v1/sync", self.base))
            .map_err(|_| ExtensionError("blocked".into()))?
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(form.query().unwrap_or_default().to_string());
        let body = self.body(request).await?.ok_or_else(|| ExtensionError("status 404".into()))?;
        let answer: CommandAnswer =
            serde_json::from_slice(&body).map_err(|_| ExtensionError("unreadable answer".into()))?;
        let accepted = answer.sync_status.get(key).and_then(serde_json::Value::as_str) == Some("ok");
        match self.task(id).await? {
            None => Ok(None),
            Some(task) if accepted || task.done == done => Ok(Some(Completion { task, next: None })),
            Some(_) => Err(ExtensionError("command refused".into())),
        }
    }
}
