//! The Extension for Todoist (ADR 0046, ADR 0047, ADR 0049): one read of the changes through the Sync endpoint, one read
//! of one task, and the writes: a command `item_close`, `item_uncomplete`, `item_update`, `item_add` or `item_delete`
//! through the Sync endpoint. The token is read from the Extension's storage on each request (ADR 0051). It is a
//! credential, so no log line and no error names it, and its client reaches only the origin of the configured address,
//! over HTTPS (or loopback, for tests), without redirects.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime, TimeZone};
use chrono_tz::Tz;
use pa_adapters::outbound::egress::{Egress, GuardedClient};
use pa_application::feature::Media;
use pa_application::port::outbound::{
    BlockedCallLog, ExtensionDescription, ExtensionError, ExtensionStorage, TOKEN_KEY, TaskExtension,
};
use pa_domain::tasks::{Completion, NewTask, RemoteProject, RemoteTask, Removal, TaskChange, TaskChanges};
use serde::Deserialize;

const MAX_BODY_BYTES: usize = 20_000_000;

/// The icon of the Feature on the Features page (ADR 0069): a list of ticked tasks, not Todoist's own mark.
pub const ICON: Media = Media {
    name: "icon.svg",
    content_type: "image/svg+xml",
    bytes: include_bytes!("../feature/icon.svg"),
    caption: "",
};

/// How Todoist describes itself to the core. The id is what a link, a setting and a Sync point store.
pub fn description() -> ExtensionDescription {
    ExtensionDescription { id: "todoist".into(), name: "Todoist".into(), no_credential: false, shared: false }
}

/// The configuration of the Todoist Extension, the section `[connectors.todoist]`. The token is not here: the user sets it,
/// and it is kept in the Extension's storage (ADR 0051).
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct TodoistConfig {
    pub url: String,
}

impl Default for TodoistConfig {
    fn default() -> Self {
        Self { url: "https://api.todoist.com".into() }
    }
}

pub struct TodoistExtension {
    client: GuardedClient,
    base: String,
    storage: ExtensionStorage,
}

impl TodoistExtension {
    /// `base_url` must be https, or http on a loopback host (for tests). The client reaches that origin only.
    pub fn new(
        base_url: &str,
        storage: ExtensionStorage,
        blocked: Arc<dyn BlockedCallLog>,
    ) -> Result<Self, String> {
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
        Ok(Self { client, base: base_url.trim_end_matches('/').into(), storage })
    }

    /// The body of a 200 answer. No error carries the token or a body.
    async fn body(&self, request: reqwest::RequestBuilder) -> Result<Option<Vec<u8>>, ExtensionError> {
        // No token stored is the same as one the Connector refused.
        let token = self
            .storage
            .get(TOKEN_KEY)
            .map_err(|_| ExtensionError("storage failed".into()))?
            .ok_or_else(ExtensionError::credentials_refused)?;
        let mut response =
            request.header("Authorization", format!("Bearer {token}")).send().await.map_err(|e| {
                ExtensionError(if e.is_timeout() { "timed out" } else { "not reached" }.into())
            })?;
        let status = response.status().as_u16();
        if status == 404 {
            return Ok(None);
        }
        // 429 is the request limit; a 503 that says when to come back is the same ask.
        if status == 429 || (status == 503 && response.headers().contains_key("retry-after")) {
            return Err(ExtensionError::slow_down());
        }
        if status == 401 || status == 403 {
            return Err(ExtensionError::credentials_refused());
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

    /// One command through the Sync endpoint, with `key` as its uuid, which Todoist does not carry out twice. A command
    /// that creates has a `temp_id`, and the answer names the id Todoist gave. Whether Todoist answered "ok" for it; any
    /// other answer is an error object, and the caller reads the task to see whether the change was made anyway.
    async fn command(
        &self,
        kind: &str,
        args: serde_json::Value,
        key: &str,
        temp_id: Option<&str>,
    ) -> Result<Answered, ExtensionError> {
        check_key(key)?;
        let mut command = serde_json::json!({ "type": kind, "uuid": key, "args": args });
        if let Some(temp_id) = temp_id {
            command["temp_id"] = temp_id.into();
        }
        let commands = serde_json::json!([command]);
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
        let status = answer.sync_status.get(key);
        Ok(Answered {
            ok: status.and_then(serde_json::Value::as_str) == Some("ok"),
            mapped: temp_id.and_then(|temp_id| answer.temp_id_mapping.get(temp_id).cloned()),
            missing: status
                .and_then(|status| serde_json::from_value::<ErrorStatus>(status.clone()).ok())
                .is_some_and(|status| status.error_tag.contains("NOT_FOUND")),
        })
    }

    /// 200 answers an item, also a completed one; 404 means it is deleted. An item marked deleted is deleted too.
    async fn item(&self, id: &str) -> Result<Option<Item>, ExtensionError> {
        check_id(id)?;
        let request = self
            .client
            .get(format!("{}/api/v1/tasks/{id}", self.base))
            .map_err(|_| ExtensionError("blocked".into()))?;
        let Some(body) = self.body(request).await? else { return Ok(None) };
        let item: Item =
            serde_json::from_slice(&body).map_err(|_| ExtensionError("unreadable answer".into()))?;
        Ok((!item.is_deleted).then_some(item))
    }
}

/// The `due` argument that moves a task to `day` and keeps the time of day it has: a day with no time stays a plain date;
/// a floating time keeps its time; a time in a fixed zone keeps its local time in that zone. A time that cannot be kept
/// (an unknown zone, a local time that does not exist or occurs twice on that day) is refused: the time is not dropped
/// silently (decision D7).
fn due_with_day(current: Option<&Due>, day: NaiveDate) -> Result<serde_json::Value, ExtensionError> {
    let refused = || ExtensionError("the time of the task cannot be kept".into());
    let Some(date) = current.and_then(|due| due.date.as_deref()).filter(|date| date.len() > 10) else {
        return Ok(serde_json::json!({ "date": day.to_string() }));
    };
    let current = current.expect("a due with a date");
    if let Some(instant) = date.strip_suffix('Z') {
        let name = current.timezone.as_deref().ok_or_else(refused)?;
        let zone: Tz = name.parse().map_err(|_| refused())?;
        let utc = NaiveDateTime::parse_from_str(instant, "%Y-%m-%dT%H:%M:%S%.f").map_err(|_| refused())?;
        let time = utc.and_utc().with_timezone(&zone).time();
        let moved = zone.from_local_datetime(&day.and_time(time)).single().ok_or_else(refused)?;
        let date = moved.with_timezone(&chrono::Utc).format("%Y-%m-%dT%H:%M:%SZ").to_string();
        return Ok(serde_json::json!({ "date": date, "timezone": name }));
    }
    let time = NaiveDateTime::parse_from_str(date, "%Y-%m-%dT%H:%M:%S%.f").map_err(|_| refused())?.time();
    Ok(serde_json::json!({ "date": day.and_time(time).format("%Y-%m-%dT%H:%M:%S").to_string() }))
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

fn check_key(key: &str) -> Result<(), ExtensionError> {
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(ExtensionError("not a key".into()));
    }
    Ok(())
}

fn check_id(id: &str) -> Result<(), ExtensionError> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(ExtensionError("not an id".into()));
    }
    Ok(())
}

/// The answer to a command: the status of each command by its uuid, "ok" or an error object, and the ids given to the
/// temp ids of the commands that create.
#[derive(Deserialize, Default)]
#[serde(default)]
struct CommandAnswer {
    sync_status: std::collections::HashMap<String, serde_json::Value>,
    temp_id_mapping: std::collections::HashMap<String, String>,
}

/// The error object a command's status holds instead of "ok".
#[derive(Deserialize, Default)]
#[serde(default)]
struct ErrorStatus {
    error_tag: String,
}

/// What a command's answer says.
struct Answered {
    ok: bool,
    /// The id Todoist gave the task a command created.
    mapped: Option<String>,
    /// The command failed because something it names is not there (a project, a parent).
    missing: bool,
}

/// The temp id of a create, made from its key so every send of one create carries the same one. The key is a UUID; the
/// temp id is another, and Todoist maps it to the id of the task it made.
fn temp_id(key: &str) -> String {
    uuid::Uuid::parse_str(key)
        .map(|uuid| uuid::Uuid::from_bytes(uuid.as_bytes().map(|byte| !byte)).to_string())
        .unwrap_or_else(|_| format!("t-{key}"))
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

    async fn task(&self, id: &str) -> Result<Option<RemoteTask>, ExtensionError> {
        Ok(self.item(id).await?.map(Into::into))
    }

    /// `item_close` completes the task as the Todoist apps do: a task that repeats stays not done and moves to its next
    /// day. `item_uncomplete` reopens it. The key is the command's uuid, which Todoist does not carry out twice. The
    /// task is then read back by id and returned as it is. A command that is not "ok" is accepted only when the task
    /// already is in the state asked for, such as a reopen of a task that is open. 404 on the read back means gone.
    async fn complete(&self, id: &str, done: bool, key: &str) -> Result<Option<Completion>, ExtensionError> {
        check_id(id)?;
        let kind = if done { "item_close" } else { "item_uncomplete" };
        let accepted = self.command(kind, serde_json::json!({ "id": id }), key, None).await?.ok;
        match self.task(id).await? {
            None => Ok(None),
            Some(task) if accepted || task.done == done => Ok(Some(Completion { task, next: None })),
            Some(_) => Err(ExtensionError("command refused".into())),
        }
    }

    /// `item_update` with the id and only the fields in `change`: `content`, `description`, `due`. A due day is sent as a
    /// plain date, or with the time the task has (`due_with_day`), or as null to remove it. The task is read first for
    /// that: one that repeats gets no `due` at all, as a plain date would remove its rule. A due day that can never be
    /// taken (the task repeats, its time cannot be kept) is left out and is no error: the other fields are written, and
    /// the task answered has the due day it had, which is how the Sync sees the refusal. With nothing left to write, no
    /// command is sent. The key is the command's uuid. The task is then read back and returned as it is. A command that
    /// is not "ok" is accepted only when the task already holds every new value. 404 on a read means gone.
    async fn change(
        &self,
        id: &str,
        change: &TaskChange,
        key: &str,
    ) -> Result<Option<RemoteTask>, ExtensionError> {
        check_id(id)?;
        check_key(key)?;
        let mut args = serde_json::json!({ "id": id });
        let mut asked = change.clone();
        if let Some(title) = &change.title {
            args["content"] = title.now.clone().into();
        }
        if let Some(description) = &change.description {
            args["description"] = description.now.clone().into();
        }
        if let Some(due) = &change.due {
            let Some(item) = self.item(id).await? else { return Ok(None) };
            let value = if item.due.as_ref().is_some_and(|due| due.is_recurring) {
                None
            } else {
                match due.now {
                    Some(day) => due_with_day(item.due.as_ref(), day).ok(),
                    None => Some(serde_json::Value::Null),
                }
            };
            match value {
                Some(value) => args["due"] = value,
                None => asked.due = None,
            }
        }
        if args.as_object().is_some_and(|args| args.len() == 1) {
            return self.task(id).await;
        }
        let accepted = self.command("item_update", args, key, None).await?.ok;
        match self.task(id).await? {
            None => Ok(None),
            Some(task) if accepted || holds(&task, &asked) => Ok(Some(task)),
            Some(_) => Err(ExtensionError("command refused".into())),
        }
    }

    /// `item_add` with the content, description, project, the parent for a sub-task and the due day as a plain date. No
    /// `child_order`, priority or label: Todoist puts the task last in its project. The `temp_id` is made from the key and
    /// the key is the command's uuid, so a create sent again is not carried out again and answers the same id. The task
    /// is then read back by id. An error object that names a missing project or parent is None; any other is an error,
    /// and so is an answer with no id.
    async fn create(&self, task: &NewTask, key: &str) -> Result<Option<RemoteTask>, ExtensionError> {
        check_id(&task.project_id)?;
        let mut args = serde_json::json!({
            "content": task.title,
            "description": task.description,
            "project_id": task.project_id,
        });
        if let Some(parent) = &task.parent {
            check_id(parent)?;
            args["parent_id"] = parent.clone().into();
        }
        if let Some(day) = task.due {
            args["due"] = serde_json::json!({ "date": day.to_string() });
        }
        let temp = temp_id(key);
        let answered = self.command("item_add", args, key, Some(&temp)).await?;
        if !answered.ok {
            if answered.missing {
                return Ok(None);
            }
            return Err(ExtensionError("command refused".into()));
        }
        let id = answered.mapped.ok_or_else(|| ExtensionError("unreadable answer".into()))?;
        // A task that is gone again the moment it is made is no task to link.
        self.task(&id).await?.map(Some).ok_or_else(|| ExtensionError("unreadable answer".into()))
    }

    /// `item_delete` with the id: Todoist deletes the task and its sub-tasks. A command that is not "ok" is accepted
    /// only when the task is gone anyway (404 on the read). The key is the command's uuid.
    async fn delete(&self, id: &str, key: &str) -> Result<(), ExtensionError> {
        check_id(id)?;
        if self.command("item_delete", serde_json::json!({ "id": id }), key, None).await?.ok {
            return Ok(());
        }
        match self.task(id).await? {
            None => Ok(()),
            Some(_) => Err(ExtensionError("command refused".into())),
        }
    }
}

/// The task already has every new value of the change.
fn holds(task: &RemoteTask, change: &TaskChange) -> bool {
    change.title.as_ref().is_none_or(|t| task.title == t.now)
        && change.description.as_ref().is_none_or(|d| task.description == d.now)
        && change.due.as_ref().is_none_or(|d| task.due == d.now)
}
