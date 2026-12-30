//! SPIKE, not wired into the app: an Extension for Vikunja (ADR 0046, ADR 0047, ADR 0050), written to find out whether
//! the contract for Tasks serves a Connector that only lists. Vikunja has no "changes since" and names no deleted
//! task, so every read of the changes is a read of every project and every open task, page by page. It never writes.
//! Checked against Vikunja v2.8.0; see docs/plans/second-extension-findings.md.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Datelike, NaiveDate};
use chrono_tz::Tz;
use pa_adapters::outbound::egress::{Egress, GuardedClient};
use pa_application::port::outbound::{BlockedCallLog, ExtensionDescription, ExtensionError, TaskExtension};
use pa_domain::tasks::{Completion, NewTask, RemoteProject, RemoteTask, TaskChange, TaskChanges};
use serde::Deserialize;
use serde::de::DeserializeOwned;

const MAX_BODY_BYTES: usize = 20_000_000;
const CONNECTOR: &str = "vikunja";
/// Vikunja answers at most `max_items_per_page` items, 50 unless the server is configured otherwise.
const PER_PAGE: &str = "50";
/// shortcut: a list longer than this many pages fails the read, raise it when someone has over 10,000 open tasks.
const MAX_PAGES: usize = 200;

pub fn description() -> ExtensionDescription {
    ExtensionDescription { id: CONNECTOR.into(), name: "Vikunja".into(), no_credential: false, shared: false }
}

/// The writes of the contract came after this spike, which only reads.
fn never_writes<T>() -> Result<T, ExtensionError> {
    Err(ExtensionError("the Vikunja spike never writes".into()))
}

pub struct VikunjaExtension {
    client: GuardedClient,
    base: String,
    token: String,
    /// Vikunja gives a due time as an instant with no zone of the user, so the day is taken in this zone.
    zone: Tz,
}

impl VikunjaExtension {
    /// `base_url` must be https, or http on a loopback host. The client reaches that origin only.
    pub fn new(
        base_url: &str,
        token: &str,
        zone: Tz,
        blocked: Arc<dyn BlockedCallLog>,
    ) -> Result<Self, String> {
        let url = reqwest::Url::parse(base_url).map_err(|_| "connectors.vikunja.url is not an address")?;
        let loopback = url.host_str().is_some_and(|host| {
            host == "localhost"
                || host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
        });
        if !(url.scheme() == "https" || url.scheme() == "http" && loopback) {
            return Err("connectors.vikunja.url is not an https address".into());
        }
        let client = Egress::allowing([base_url], blocked)
            .client(|builder| {
                builder.connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(30))
            })
            .map_err(|_| "could not build the HTTP client".to_string())?;
        Ok(Self { client, base: base_url.trim_end_matches('/').into(), token: token.into(), zone })
    }

    /// The body of a 200 answer and its count of pages when the answer names one; None for 404. No error carries the
    /// token or a body.
    async fn get(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Option<(Vec<u8>, Option<usize>)>, ExtensionError> {
        let mut address = reqwest::Url::parse(&format!("{}/api/v1/{path}", self.base))
            .map_err(|_| ExtensionError("blocked".into()))?;
        if !query.is_empty() {
            address.query_pairs_mut().extend_pairs(query);
        }
        let mut response = self
            .client
            .get(address)
            .map_err(|_| ExtensionError("blocked".into()))?
            .header("Authorization", format!("Bearer {}", self.token))
            .send()
            .await
            .map_err(|e| ExtensionError(if e.is_timeout() { "timed out" } else { "not reached" }.into()))?;
        let status = response.status().as_u16();
        if status == 404 {
            return Ok(None);
        }
        if status != 200 {
            return Err(ExtensionError(format!("status {status}")));
        }
        let pages = response
            .headers()
            .get("x-pagination-total-pages")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok());
        let mut body = Vec::new();
        while let Some(chunk) =
            response.chunk().await.map_err(|_| ExtensionError("unreadable body".into()))?
        {
            body.extend_from_slice(&chunk);
            if body.len() > MAX_BODY_BYTES {
                return Err(ExtensionError("body too long".into()));
            }
        }
        Ok(Some((body, pages)))
    }

    /// Every item of a list, read page by page until the count of pages the answer names, or an empty page.
    async fn all<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Vec<T>, ExtensionError> {
        let mut items = Vec::new();
        for page in 1..=MAX_PAGES {
            let number = page.to_string();
            let mut paged = query.to_vec();
            paged.extend([("per_page", PER_PAGE), ("page", number.as_str())]);
            let (body, pages) =
                self.get(path, &paged).await?.ok_or_else(|| ExtensionError("status 404".into()))?;
            let mut read: Vec<T> =
                serde_json::from_slice(&body).map_err(|_| ExtensionError("unreadable answer".into()))?;
            let last = read.is_empty() || pages.is_some_and(|pages| page >= pages);
            items.append(&mut read);
            if last {
                return Ok(items);
            }
        }
        Err(ExtensionError("too many pages".into()))
    }
}

#[derive(Deserialize)]
struct Related {
    id: i64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Relations {
    parenttask: Vec<Related>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Item {
    id: i64,
    project_id: i64,
    title: String,
    description: String,
    done: bool,
    due_date: Option<String>,
    repeat_after: i64,
    repeat_mode: i64,
    // Vikunja writes `null` for a task with no relation.
    related_tasks: Option<Relations>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Project {
    id: i64,
    title: String,
    is_archived: bool,
}

/// Vikunja's rule as text: it has an interval in seconds and a mode, and no text of its own.
fn rule(after: i64, mode: i64) -> Option<String> {
    if mode == 1 {
        return Some("every month".into());
    }
    if after <= 0 {
        return None;
    }
    let every = [(604_800, "week"), (86_400, "day"), (3_600, "hour")]
        .into_iter()
        .find(|(seconds, _)| after % seconds == 0)
        .map_or_else(
            || format!("every {after} seconds"),
            |(seconds, unit)| match after / seconds {
                1 => format!("every {unit}"),
                count => format!("every {count} {unit}s"),
            },
        );
    Some(if mode == 2 { format!("{every} after it is completed") } else { every })
}

impl VikunjaExtension {
    /// The day of a due time in the user's zone. Vikunja writes year 1 for no due time.
    fn due_day(&self, due: Option<&str>) -> Option<NaiveDate> {
        let instant = DateTime::parse_from_rfc3339(due?).ok()?;
        (instant.year() > 1).then(|| instant.with_timezone(&self.zone).date_naive())
    }

    fn remote(&self, item: Item) -> RemoteTask {
        RemoteTask {
            id: item.id.to_string(),
            project_id: item.project_id.to_string(),
            // A Vikunja task can have several parents; the first is taken.
            parent: item.related_tasks.and_then(|r| r.parenttask.first().map(|p| p.id.to_string())),
            title: item.title,
            description: item.description,
            done: item.done,
            due: self.due_day(item.due_date.as_deref()),
            repeats: rule(item.repeat_after, item.repeat_mode),
        }
    }
}

#[async_trait]
impl TaskExtension for VikunjaExtension {
    /// Always everything: Vikunja keeps no point to read from, so `since` is not used and `next` is empty.
    async fn changes(&self, _since: Option<&str>) -> Result<TaskChanges, ExtensionError> {
        let projects: Vec<Project> = self.all("projects", &[("is_archived", "true")]).await?;
        let items: Vec<Item> = self.all("tasks", &[("filter", "done = false"), ("sort_by", "id")]).await?;
        Ok(TaskChanges {
            everything: true,
            // A saved filter is listed as a project with a negative id.
            projects: projects
                .into_iter()
                .filter(|project| project.id > 0)
                .map(|project| RemoteProject {
                    id: project.id.to_string(),
                    name: project.title,
                    archived: project.is_archived,
                })
                .collect(),
            tasks: items.into_iter().map(|item| self.remote(item)).collect(),
            ..TaskChanges::default()
        })
    }

    /// 200 answers a task, also a completed one and one in an archived project; 404 means it is deleted (in the trash
    /// or gone), or its project is.
    async fn task(&self, id: &str) -> Result<Option<RemoteTask>, ExtensionError> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
            return Err(ExtensionError("not an id".into()));
        }
        let Some((body, _)) = self.get(&format!("tasks/{id}"), &[]).await? else { return Ok(None) };
        let item: Item =
            serde_json::from_slice(&body).map_err(|_| ExtensionError("unreadable answer".into()))?;
        Ok(Some(self.remote(item)))
    }

    async fn complete(
        &self,
        _id: &str,
        _done: bool,
        _key: &str,
    ) -> Result<Option<Completion>, ExtensionError> {
        never_writes()
    }

    async fn change(
        &self,
        _id: &str,
        _change: &TaskChange,
        _key: &str,
    ) -> Result<Option<RemoteTask>, ExtensionError> {
        never_writes()
    }

    async fn create(&self, _task: &NewTask, _key: &str) -> Result<Option<RemoteTask>, ExtensionError> {
        never_writes()
    }

    async fn delete(&self, _id: &str, _key: &str) -> Result<(), ExtensionError> {
        never_writes()
    }
}
