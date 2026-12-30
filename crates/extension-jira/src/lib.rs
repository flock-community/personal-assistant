//! The Extension for Jira Cloud (ADR 0093): a full read of the open issues assigned to the user or to nobody, one read
//! of one issue, and three writes (complete or reopen, change, create). It never deletes an issue. Jira has no change
//! feed and no write key, so every read returns everything and each write reads the issue first. The address of the
//! site, the email and the token are read from the Extension's storage on each request (ADR 0051). No log line and no
//! error names one, and the client reaches only the origin of the stored address, over HTTPS (or loopback, for tests),
//! without redirects.

mod adf;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use pa_adapters::outbound::egress::{Blocked, Egress, GuardedClient};
use pa_application::feature::Media;
use pa_application::port::outbound::{
    AccountField, BlockedCallLog, ExtensionDescription, ExtensionError, ExtensionStorage, TOKEN_KEY,
    TaskExtension,
};
use pa_domain::tasks::{Completion, NewTask, RemoteProject, RemoteTask, TaskChange, TaskChanges};
use reqwest::{RequestBuilder, Url};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

const MAX_BODY_BYTES: usize = 20_000_000;

/// The most pages of 100 issues one read takes. More is an error: a part must not pass for everything.
const MAX_PAGES: usize = 50;

/// The most pages of issues assigned to nobody. A site can have more than anyone reads: the newest are taken, and one
/// that is left out is not taken for deleted, because the core asks for each missing issue by its id.
const MAX_UNASSIGNED_PAGES: usize = 10;

const MY_ISSUES: &str = "assignee = currentUser() AND statusCategory != Done ORDER BY created ASC";
const UNASSIGNED_ISSUES: &str = "assignee IS EMPTY AND statusCategory != Done ORDER BY created DESC";
const FIELDS: [&str; 8] =
    ["summary", "description", "status", "issuetype", "project", "parent", "duedate", "assignee"];

/// The key in the storage of the creates started: each write key with the id of its issue, or null while unknown.
const CREATES_KEY: &str = "creates";
const MAX_CREATES: usize = 200;

/// How long the search is not believed about an issue written here: it can still give the issue as it was before.
const SEARCH_LAG: Duration = Duration::from_secs(600);

/// The point returned by every read. It is stored and ignored: every read returns everything.
const SYNC_POINT: &str = "all";

/// The icon of the Feature on the Features page (ADR 0069): a board with columns, not Jira's own mark.
pub const ICON: Media = Media {
    name: "icon.svg",
    content_type: "image/svg+xml",
    bytes: include_bytes!("../feature/icon.svg"),
    caption: "",
};

/// How Jira describes itself to the core. The id is what a link, a setting and a Sync point store.
pub fn description() -> ExtensionDescription {
    ExtensionDescription { id: "jira".into(), name: "Jira".into(), no_credential: false, shared: true }
}

pub const SITE_KEY: &str = "site";
pub const EMAIL_KEY: &str = "email";

const ACCOUNT: [AccountField; 2] = [
    AccountField {
        key: SITE_KEY,
        label: "Site address",
        note: "The address of your Jira Cloud site, such as https://your-site.atlassian.net.",
        check: site,
    },
    AccountField {
        key: EMAIL_KEY,
        label: "Account email",
        note: "The email of the Atlassian account the token belongs to.",
        check: email,
    },
];

/// The origin of the address: https, or http on a loopback host (for tests). A pasted path or query is left out.
fn site(entered: &str) -> Result<String, String> {
    let url = Url::parse(entered.trim())
        .map_err(|_| "Enter the full address, such as https://your-site.atlassian.net.")?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Leave the name and password out of the address.".into());
    }
    let loopback = url.host_str().is_some_and(|host| {
        host == "localhost"
            || host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
    });
    if !(url.scheme() == "https" || url.scheme() == "http" && loopback) {
        return Err("The address must start with https://.".into());
    }
    Ok(url.origin().ascii_serialization())
}

/// Basic authentication splits the email from the token at the first colon.
fn email(entered: &str) -> Result<String, String> {
    let email = entered.trim();
    let odd = |c: char| c == ':' || c.is_whitespace() || c.is_control();
    if !email.contains('@') || email.contains(odd) {
        return Err("Enter the email of your Atlassian account.".into());
    }
    Ok(email.into())
}

/// The site in use: a client that reaches only its origin, and what is remembered about its issues.
struct Site {
    base: String,
    client: GuardedClient,
    /// The issues written lately. Lost at a restart, which only brings the lag of the search back.
    written: Mutex<HashMap<String, Instant>>,
}

pub struct JiraExtension {
    storage: ExtensionStorage,
    blocked: Arc<dyn BlockedCallLog>,
    /// Built at the first request, and again when the stored address is another one.
    site: Mutex<Option<Arc<Site>>>,
}

struct Answer {
    status: u16,
    slow_down: bool,
    body: Vec<u8>,
}

impl Answer {
    /// The body of a success, None for a 404. A 403 on one issue says nothing about the token.
    fn found(self) -> Result<Option<Vec<u8>>, ExtensionError> {
        match self.status {
            200..=299 => Ok(Some(self.body)),
            404 => Ok(None),
            401 => Err(ExtensionError::credentials_refused()),
            _ if self.slow_down => Err(ExtensionError::slow_down()),
            status => Err(ExtensionError(format!("status {status}"))),
        }
    }

    /// The body of a success on an address every account may use, where a 403 refuses the account.
    fn body(self) -> Result<Vec<u8>, ExtensionError> {
        if self.status == 403 {
            return Err(ExtensionError::credentials_refused());
        }
        self.found()?.ok_or_else(|| ExtensionError("status 404".into()))
    }
}

fn blocked(_: Blocked) -> ExtensionError {
    ExtensionError("blocked".into())
}

fn storage_failed<E>(_: E) -> ExtensionError {
    ExtensionError("storage failed".into())
}

fn parsed<T: DeserializeOwned>(body: &[u8]) -> Result<T, ExtensionError> {
    serde_json::from_slice(body).map_err(|_| ExtensionError("unreadable answer".into()))
}

/// Jira's ids are numbers. Anything else could change the path it is put in.
fn check_id(id: &str) -> Result<(), ExtensionError> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err(ExtensionError("not an id".into()));
    }
    Ok(())
}

impl JiraExtension {
    pub fn new(storage: ExtensionStorage, blocked: Arc<dyn BlockedCallLog>) -> Self {
        Self { storage, blocked, site: Mutex::default() }
    }

    /// A value the user entered. A missing one is the same as one the Connector refused.
    fn stored(&self, key: &str) -> Result<String, ExtensionError> {
        self.storage.get(key).map_err(storage_failed)?.ok_or_else(ExtensionError::credentials_refused)
    }

    fn site(&self) -> Result<Arc<Site>, ExtensionError> {
        let base = self.stored(SITE_KEY)?;
        let mut current = self.site.lock().expect("site lock");
        if let Some(site) = current.as_ref().filter(|site| site.base == base) {
            return Ok(site.clone());
        }
        let client = Egress::allowing([base.as_str()], self.blocked.clone())
            .client(|builder| {
                builder.connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(30))
            })
            .map_err(|_| ExtensionError("no HTTP client".into()))?;
        Ok(current.insert(Arc::new(Site { base, client, written: Mutex::default() })).clone())
    }

    fn get(&self, path: &str) -> Result<RequestBuilder, ExtensionError> {
        let site = self.site()?;
        site.client.get(format!("{}{path}", site.base)).map_err(blocked)
    }

    fn post(&self, path: &str, body: &Value) -> Result<RequestBuilder, ExtensionError> {
        let site = self.site()?;
        Ok(site.client.post(format!("{}{path}", site.base)).map_err(blocked)?.json(body))
    }

    fn put(&self, path: &str, body: &Value) -> Result<RequestBuilder, ExtensionError> {
        let site = self.site()?;
        Ok(site.client.put(format!("{}{path}", site.base)).map_err(blocked)?.json(body))
    }

    /// Sends with the credentials. An error here means that Jira's answer is not known.
    async fn send(&self, request: RequestBuilder) -> Result<Answer, ExtensionError> {
        let mut response = request
            .basic_auth(self.stored(EMAIL_KEY)?, Some(self.stored(TOKEN_KEY)?))
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| ExtensionError(if e.is_timeout() { "timed out" } else { "not reached" }.into()))?;
        let status = response.status().as_u16();
        let slow_down = status == 429 || (status == 503 && response.headers().contains_key("retry-after"));
        let mut body = Vec::new();
        while let Some(chunk) =
            response.chunk().await.map_err(|_| ExtensionError("unreadable body".into()))?
        {
            body.extend_from_slice(&chunk);
            if body.len() > MAX_BODY_BYTES {
                return Err(ExtensionError("body too long".into()));
            }
        }
        Ok(Answer { status, slow_down, body })
    }

    /// The account id of the user. Jira answers some requests with a refused token as if nobody was signed in: an empty
    /// search and a 404 for an issue. This request answers 401 then, so it goes before every read whose empty answer
    /// would say that a task is gone.
    async fn account(&self) -> Result<String, ExtensionError> {
        let body = self.send(self.get("/rest/api/3/myself")?).await?.body()?;
        Ok(parsed::<User>(&body)?.account_id)
    }

    /// The issue when it is there and assigned to the user or to nobody. One that went to someone else is gone for the
    /// user.
    async fn issue(&self, id: &str) -> Result<Option<Issue>, ExtensionError> {
        check_id(id)?;
        let account = self.account().await?;
        let request = self.get(&format!("/rest/api/3/issue/{id}?fields={}", FIELDS.join(",")))?;
        let Some(body) = self.send(request).await?.found()? else { return Ok(None) };
        let issue: Issue = parsed(&body)?;
        Ok(Some(issue).filter(|i| i.fields.assignee.as_ref().is_none_or(|user| user.account_id == account)))
    }

    /// The issues the query finds, and whether these are all of them: false when there are more than `pages` hold.
    async fn search(&self, jql: &str, pages: usize) -> Result<(Vec<Issue>, bool), ExtensionError> {
        let mut issues = Vec::new();
        let mut body = json!({ "jql": jql, "maxResults": 100, "fields": FIELDS });
        for _ in 0..pages {
            let answer = self.send(self.post("/rest/api/3/search/jql", &body)?).await?;
            let page: Page = parsed(&answer.body()?)?;
            issues.extend(page.issues);
            match (page.next_page_token, page.is_last) {
                (_, Some(true)) | (None, None) => return Ok((issues, true)),
                (Some(token), _) => body["nextPageToken"] = token.into(),
                (None, Some(false)) => return Err(ExtensionError("unreadable answer".into())),
            }
        }
        Ok((issues, false))
    }

    /// The type of a new issue: "Task" or else the first standard type, and for a sub-task the first sub-task type.
    /// None when the project is gone.
    async fn issue_type(&self, project: &str, subtask: bool) -> Result<Option<String>, ExtensionError> {
        let request = self.get(&format!("/rest/api/3/issue/createmeta/{project}/issuetypes"))?;
        let Some(body) = self.send(request).await?.found()? else { return Ok(None) };
        // An epic has a level above 0.
        let mut types = parsed::<IssueTypes>(&body)?.issue_types;
        types.retain(|t| t.subtask == subtask && t.hierarchy_level <= 0);
        let preferred = types.iter().position(|t| t.name.eq_ignore_ascii_case("task")).unwrap_or(0);
        if types.is_empty() {
            return Err(ExtensionError("no issue type to create".into()));
        }
        Ok(Some(types.swap_remove(preferred).id))
    }

    fn mark_written(&self, id: &str) -> Result<(), ExtensionError> {
        self.site()?.written.lock().expect("written lock").insert(id.into(), Instant::now());
        Ok(())
    }

    /// Leaves out the issues written lately. The core asks for each open one by its id, and that answer has no lag.
    fn drop_stale(&self, tasks: &mut Vec<RemoteTask>) -> Result<(), ExtensionError> {
        let site = self.site()?;
        let mut written = site.written.lock().expect("written lock");
        written.retain(|_, at| at.elapsed() < SEARCH_LAG);
        tasks.retain(|task| !written.contains_key(&task.id));
        Ok(())
    }

    fn creates(&self) -> Result<Vec<(String, Option<String>)>, ExtensionError> {
        match self.storage.get(CREATES_KEY).map_err(storage_failed)? {
            Some(stored) => serde_json::from_str(&stored).map_err(storage_failed),
            None => Ok(Vec::new()),
        }
    }

    fn save_creates(&self, creates: &[(String, Option<String>)]) -> Result<(), ExtensionError> {
        let kept = &creates[creates.len().saturating_sub(MAX_CREATES)..];
        let stored = serde_json::to_string(kept).map_err(storage_failed)?;
        self.storage.set(CREATES_KEY, &stored).map_err(storage_failed)
    }
}

/// The transition that ends in a done or an open status. A done status can also mean that the work is refused, so only
/// the usual names are taken, also when there is one transition.
fn transition(transitions: Vec<Transition>, done: bool) -> Option<String> {
    let in_category = |category: &str| -> Vec<&Transition> {
        transitions.iter().filter(|t| t.to.status_category.key == category).collect()
    };
    let chosen = if done {
        let ends_done = in_category("done");
        ["Done", "Closed", "Resolved"]
            .iter()
            .find_map(|name| ends_done.iter().find(|t| t.to.name.eq_ignore_ascii_case(name)).copied())
    } else {
        in_category("new").into_iter().chain(in_category("indeterminate")).next()
    };
    chosen.map(|t| t.id.clone())
}

/// A summary is one line.
fn summary(title: &str) -> Result<String, ExtensionError> {
    let summary = title.replace(['\r', '\n'], " ").trim().to_string();
    if summary.is_empty() { Err(ExtensionError("the summary is blank".into())) } else { Ok(summary) }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct User {
    account_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    issues: Vec<Issue>,
    next_page_token: Option<String>,
    is_last: Option<bool>,
}

#[derive(Deserialize)]
struct Issue {
    id: String,
    key: String,
    fields: IssueFields,
}

#[derive(Deserialize)]
struct IssueFields {
    summary: String,
    #[serde(default)]
    description: Value,
    status: Status,
    issuetype: IssueKind,
    project: Project,
    parent: Option<Reference>,
    duedate: Option<String>,
    assignee: Option<User>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    #[serde(default)]
    name: String,
    status_category: StatusCategory,
}

#[derive(Deserialize)]
struct StatusCategory {
    key: String,
}

#[derive(Deserialize)]
struct IssueKind {
    subtask: bool,
}

#[derive(Deserialize)]
struct Project {
    id: String,
    key: String,
    name: String,
}

#[derive(Deserialize)]
struct Reference {
    id: String,
}

#[derive(Deserialize)]
struct Transitions {
    transitions: Vec<Transition>,
}

#[derive(Deserialize)]
struct Transition {
    id: String,
    to: Status,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IssueTypes {
    issue_types: Vec<IssueType>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IssueType {
    id: String,
    name: String,
    subtask: bool,
    #[serde(default)]
    hierarchy_level: i64,
}

impl From<Issue> for RemoteTask {
    fn from(Issue { id, key, fields }: Issue) -> Self {
        RemoteTask {
            id,
            project_id: fields.project.id,
            // An epic is a parent too, and it is no task.
            parent: fields.parent.filter(|_| fields.issuetype.subtask).map(|parent| parent.id),
            title: format!("{key} {}", fields.summary.trim()),
            description: adf::to_text(&fields.description),
            done: fields.status.status_category.key == "done",
            due: fields.duedate.and_then(|day| day.parse().ok()),
            repeats: None,
        }
    }
}

#[async_trait]
impl TaskExtension for JiraExtension {
    fn account(&self) -> &'static [AccountField] {
        &ACCOUNT
    }

    /// Every open issue assigned to the user, the newest open ones assigned to nobody, and the projects they are in. Jira
    /// reports no changes since a point, so `since` is ignored. An issue that is missing is asked for by the core, one by
    /// one.
    async fn changes(&self, _since: Option<&str>) -> Result<TaskChanges, ExtensionError> {
        self.account().await?;
        let (mut issues, all) = self.search(MY_ISSUES, MAX_PAGES).await?;
        if !all {
            return Err(ExtensionError("too many issues".into()));
        }
        let (unassigned, all) = self.search(UNASSIGNED_ISSUES, MAX_UNASSIGNED_PAGES).await?;
        if !all {
            tracing::warn!(read = unassigned.len(), "only the newest unassigned issues were read");
        }
        issues.extend(unassigned);
        let mut changes = TaskChanges { everything: true, next: SYNC_POINT.into(), ..TaskChanges::default() };
        // An issue whose assignee changes between the two searches is in both.
        let mut seen = HashSet::new();
        for issue in issues {
            if !seen.insert(issue.id.clone()) {
                continue;
            }
            let project = &issue.fields.project;
            if !changes.projects.iter().any(|known| known.id == project.id) {
                changes.projects.push(RemoteProject {
                    id: project.id.clone(),
                    name: format!("{} ({})", project.name, project.key),
                    archived: false,
                });
            }
            changes.tasks.push(issue.into());
        }
        self.drop_stale(&mut changes.tasks)?;
        Ok(changes)
    }

    async fn task(&self, id: &str) -> Result<Option<RemoteTask>, ExtensionError> {
        Ok(self.issue(id).await?.map(Into::into))
    }

    /// Takes the transition of the project's own workflow that ends in a done or an open status, and reads the issue back.
    /// An issue already in that state is left alone, so a repeated send changes nothing.
    async fn complete(&self, id: &str, done: bool, _key: &str) -> Result<Option<Completion>, ExtensionError> {
        let Some(task) = self.task(id).await? else { return Ok(None) };
        if task.done == done {
            return Ok(Some(Completion { task, next: None }));
        }
        let path = format!("/rest/api/3/issue/{id}/transitions");
        let Some(body) = self.send(self.get(&path)?).await?.found()? else { return Ok(None) };
        let chosen = transition(parsed::<Transitions>(&body)?.transitions, done)
            .ok_or_else(|| ExtensionError("no transition to that state".into()))?;
        let request = self.post(&path, &json!({ "transition": { "id": chosen } }))?;
        self.mark_written(id)?;
        if self.send(request).await?.found()?.is_none() {
            return Ok(None);
        }
        Ok(self.task(id).await?.map(|task| Completion { task, next: None }))
    }

    /// Writes the fields that differ from the issue as it is now. The title is written without the issue's key. A
    /// description with formatting is not replaced by plain text: the other fields are written and the answer is an
    /// error, so the Sync ends up with Jira's text and names the user's as replaced.
    async fn change(
        &self,
        id: &str,
        change: &TaskChange,
        _key: &str,
    ) -> Result<Option<RemoteTask>, ExtensionError> {
        let Some(issue) = self.issue(id).await? else { return Ok(None) };
        let mut fields = serde_json::Map::new();
        let mut formatted = false;
        if let Some(title) = &change.title {
            let title = title.now.trim();
            let bare = title.strip_prefix(&issue.key).filter(|rest| rest.is_empty() || rest.starts_with(' '));
            let new = summary(bare.unwrap_or(title))?;
            if new != issue.fields.summary.trim() {
                fields.insert("summary".into(), new.into());
            }
        }
        if let Some(description) = &change.description {
            let new = adf::from_text(&description.now);
            if adf::to_text(&new) != adf::to_text(&issue.fields.description) {
                formatted = !adf::is_plain(&issue.fields.description);
                if !formatted {
                    fields.insert("description".into(), new);
                }
            }
        }
        let task = RemoteTask::from(issue);
        if let Some(due) = change.due.as_ref().filter(|due| due.now != task.due) {
            fields.insert("duedate".into(), due.now.map(|day| day.to_string()).into());
        }
        let writes = !fields.is_empty();
        if writes {
            let request = self.put(&format!("/rest/api/3/issue/{id}"), &json!({ "fields": fields }))?;
            self.mark_written(id)?;
            if self.send(request).await?.found()?.is_none() {
                return Ok(None);
            }
        }
        if formatted {
            return Err(ExtensionError("the description has formatting that would be lost".into()));
        }
        if writes { self.task(id).await } else { Ok(Some(task)) }
    }

    /// Adds an issue assigned to the user. Jira has no write key, so the key is stored as started before the request and
    /// with the id after it. A key that was started with no id is not sent again: the issue may be there, and a second
    /// one would show up for the whole team. A 4xx answer says that it is not there.
    async fn create(&self, task: &NewTask, key: &str) -> Result<Option<RemoteTask>, ExtensionError> {
        check_id(&task.project_id)?;
        let mut creates = self.creates()?;
        if let Some((_, id)) = creates.iter().find(|(started, _)| started == key) {
            let id = id.as_ref().ok_or_else(|| ExtensionError("an earlier create may be there".into()))?;
            return self.task(id).await;
        }
        let account = self.account().await?;
        if let Some(parent) = &task.parent
            && self.issue(parent).await?.is_none()
        {
            return Ok(None);
        }
        let Some(kind) = self.issue_type(&task.project_id, task.parent.is_some()).await? else {
            return Ok(None);
        };
        let mut fields = json!({
            "project": { "id": task.project_id },
            "issuetype": { "id": kind },
            "assignee": { "id": account },
            "summary": summary(&task.title)?,
        });
        if !task.description.trim().is_empty() {
            fields["description"] = adf::from_text(&task.description);
        }
        if let Some(day) = task.due {
            fields["duedate"] = day.to_string().into();
        }
        if let Some(parent) = &task.parent {
            fields["parent"] = json!({ "id": parent });
        }
        let request = self.post("/rest/api/3/issue", &json!({ "fields": fields }))?;
        creates.push((key.into(), None));
        self.save_creates(&creates)?;
        let answer = self.send(request).await?;
        // 408 is a timeout: Jira may have made the issue.
        if (400..500).contains(&answer.status) && answer.status != 408 {
            creates.pop();
            self.save_creates(&creates)?;
        }
        let body = answer.found()?.ok_or_else(|| ExtensionError("status 404".into()))?;
        let id = parsed::<Reference>(&body)?.id;
        creates.pop();
        creates.push((key.into(), Some(id.clone())));
        self.save_creates(&creates)?;
        self.task(&id).await
    }

    /// Nothing is sent: an issue belongs to a team, and Jira cannot bring a deleted one back.
    async fn delete(&self, _id: &str, _key: &str) -> Result<(), ExtensionError> {
        Err(ExtensionError("an issue is not deleted from here".into()))
    }
}
