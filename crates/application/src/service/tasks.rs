use async_trait::async_trait;
use chrono::NaiveDate;
use pa_domain::connector::{
    ApprovalChoice, ApprovalStatus, LinkKind, ModelTool, PendingApproval, ToolCall, ToolExchange, ToolKind,
    wrap_connector_content,
};
use pa_domain::model::{ApprovalId, ProjectId, SubtaskId, TaskId};
use pa_domain::tasks::{Author, Change, Fields, Link, PendingChange, Project, Replaced, Subtask, Task};

use std::collections::{HashMap, HashSet};

use super::Ports;
use super::outbound::{NOT_ON_OFFER, TurnInProgress, canonical_json, hash};
use super::sync::below_of;
use crate::port::inbound::{
    Linked, SubtaskCreation, TaskAssignment, TaskCreation, TaskEdit, TaskError, Tasks,
};
use crate::port::outbound::{RegisteredExtension, StoreError, in_transaction};
use serde_json::{Value, json};

/// The user's Projects in their order of priority, and every Task in one global rank across Projects. A Task has
/// Subtasks; the model reaches them through the task tools' optional `subtask` and `subtask_of` arguments.
pub struct TaskService {
    ports: Ports,
}

impl TaskService {
    pub fn new(ports: Ports) -> Self {
        Self { ports }
    }

    /// What the user calls the Connector with this id: its Extension's display name, else the id.
    fn name_of(&self, connector: &str) -> String {
        name_in(&self.ports.task_extensions, connector)
    }
}

fn name_in(extensions: &[RegisteredExtension], connector: &str) -> String {
    extensions
        .iter()
        .find(|e| e.description.id == connector)
        .map_or_else(|| connector.to_string(), |e| e.description.name.clone())
}

/// The tools the model calls to see and change the user's Projects and Tasks. Not Connectors: nothing leaves the
/// machine. A write asks for an Approval only in a turn that holds Connector content (ADR 0065). A Task or Project is
/// named by its title, in any case.
pub const CREATE_PROJECT_TOOL: &str = "create_project";
pub const CREATE_TASK_TOOL: &str = "create_task";
pub const LIST_TASKS_TOOL: &str = "list_tasks";
pub const EDIT_TASK_TOOL: &str = "edit_task";
pub const MARK_TASK_DONE_TOOL: &str = "mark_task_done";
pub const DELETE_TASK_TOOL: &str = "delete_task";
pub const EDIT_PROJECT_TOOL: &str = "edit_project";
pub const DELETE_PROJECT_TOOL: &str = "delete_project";
pub const ARCHIVE_PROJECT_TOOL: &str = "archive_project";
/// The name a task write's Approval carries in the place of a Connector's.
pub const TASKS_APPROVAL: &str = "tasks";

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> ModelTool {
    let mut schema = json!({ "type": "object", "properties": properties });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    ModelTool { name: name.into(), description: description.into(), parameters_schema: schema.to_string() }
}

fn text_property(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

/// What a task write does, in words, for its Approval. Display only: the arguments stay the authority. A line that
/// starts with `+` adds and one with `-` removes, as in a Vault diff (ADR 0064).
fn described(call: &ToolCall) -> String {
    let arguments = serde_json::from_str::<Value>(&call.arguments).unwrap_or_default();
    let text = |key: &str| {
        arguments
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    let quoted = |key: &str| format!("'{}'", text(key).unwrap_or_default());
    let flag = |key: &str| arguments.get(key).and_then(Value::as_bool);
    let target = || match text("subtask") {
        Some(subtask) => format!("subtask '{subtask}' of task {}", quoted("task")),
        None => format!("task {}", quoted("task")),
    };
    let changes = |keys: &[&str]| {
        let changed: Vec<String> = keys
            .iter()
            .filter_map(|key| match arguments.get(*key).and_then(Value::as_str) {
                Some("") if *key == "due" => Some("no due day".to_string()),
                Some(value) => Some(format!("{key} '{}'", value.trim())),
                None => None,
            })
            .collect();
        if changed.is_empty() { "nothing".to_string() } else { changed.join(", ") }
    };
    match call.name.as_str() {
        CREATE_PROJECT_TOOL => format!("+ Create project {}", quoted("title")),
        CREATE_TASK_TOOL => {
            let mut line = match text("subtask_of") {
                Some(parent) => format!("+ Create subtask {} of task '{parent}'", quoted("title")),
                None => format!("+ Create task {}", quoted("title")),
            };
            if let Some(project) = text("project") {
                line.push_str(&format!(" in project '{project}'"));
            }
            if let Some(due) = text("due") {
                line.push_str(&format!(" due {due}"));
            }
            line
        }
        EDIT_TASK_TOOL => format!("Change {}: {}", target(), changes(&["title", "description", "due"])),
        MARK_TASK_DONE_TOOL => match flag("done") {
            Some(false) => format!("Reopen {}", target()),
            _ => format!("Mark {} done", target()),
        },
        DELETE_TASK_TOOL => format!("- Delete task {} and its subtasks", quoted("task")),
        EDIT_PROJECT_TOOL => {
            format!("Change project {}: {}", quoted("project"), changes(&["title", "description"]))
        }
        ARCHIVE_PROJECT_TOOL => match flag("archived") {
            Some(false) => format!("Bring back project {}", quoted("project")),
            _ => format!("Archive project {}", quoted("project")),
        },
        DELETE_PROJECT_TOOL => {
            format!("- Delete project {}; its tasks stay, without a project", quoted("project"))
        }
        other => format!("Run {other}"),
    }
}

/// The Task, Project or Subtask whose title is `wanted` in any case, among those that are not linked first. Err tells the
/// model why there is not exactly one, or that the one there is comes from a Connector and cannot be changed here.
fn one_named<T>(
    items: Vec<T>,
    title: impl Fn(&T) -> &str,
    link: impl Fn(&T) -> Option<&Link>,
    wanted: &str,
    noun: &str,
    name_of: impl Fn(&str) -> String,
) -> Result<T, String> {
    let lower = wanted.to_lowercase();
    let found: Vec<T> = items.into_iter().filter(|item| title(item).to_lowercase() == lower).collect();
    let (own, linked): (Vec<T>, Vec<T>) = found.into_iter().partition(|item| link(item).is_none());
    let all_linked = own.is_empty();
    let mut found = if all_linked { linked } else { own };
    match found.len() {
        0 => Err(format!("Not changed: no {noun} is called {wanted}. List the tasks to see the titles.")),
        1 => {
            let item = found.remove(0);
            match link(&item) {
                Some(link) => Err(format!(
                    "Not changed: {} is from {name} and read-only here. Tell the user to change it in {name}.",
                    title(&item),
                    name = name_of(&link.connector)
                )),
                None => Ok(item),
            }
        }
        n if all_linked => {
            let name = link(&found[0]).map(|l| name_of(&l.connector)).unwrap_or_default();
            Err(format!(
                "Not changed: {n} {noun}s are called {wanted}, all from {name} and read-only here. Tell the user to change them in {name}."
            ))
        }
        n => Err(format!(
            "Not changed: {n} {noun}s are called {wanted}. The user can change the right one in Tasks."
        )),
    }
}

fn left_out_line(count: usize, connector: Option<String>) -> String {
    match connector {
        Some(connector) if count > 0 => {
            format!("\n{count} done tasks and subtasks from {connector} are left out.")
        }
        _ => String::new(),
    }
}

/// The due day the model gives: None when it leaves `due` out, Some(None) for an empty one, which clears it. Err for a
/// day not written YYYY-MM-DD.
fn due_argument(arguments: &Value) -> Result<Option<Option<NaiveDate>>, String> {
    match arguments.get("due").and_then(Value::as_str).map(str::trim) {
        None => Ok(None),
        Some("") => Ok(Some(None)),
        Some(day) => NaiveDate::parse_from_str(day, "%Y-%m-%d")
            .map(|day| Some(Some(day)))
            .map_err(|_| format!("{day} is not a day written YYYY-MM-DD.")),
    }
}

/// The values an edit stores: for each field whose submitted value is the one the form was opened with (`base`), the
/// value stored now, which a Sync may have changed meanwhile. Without a base, the submitted values.
fn against_base(base: Option<&Fields>, submitted: Fields, stored: Fields) -> Fields {
    let Some(base) = base else { return submitted };
    Fields {
        title: if submitted.title.trim() == base.title.trim() { stored.title } else { submitted.title },
        description: if submitted.description.trim() == base.description.trim() {
            stored.description
        } else {
            submitted.description
        },
        due: if submitted.due == base.due { stored.due } else { submitted.due },
    }
}

/// The changes stored for an item: those keyed by its id at the Connector when it is linked, else by its local id.
fn of_item<'a>(
    changes: &'a [PendingChange],
    link: Option<&'a Link>,
    local_id: &'a str,
) -> impl Iterator<Item = &'a PendingChange> {
    changes.iter().filter(move |c| match link {
        Some(link) => c.connector == link.connector && c.external_id == link.external_id,
        None => c.external_id == local_id,
    })
}

/// The user deleted the item here and the Connector has not answered, and the send was not given up.
fn deleting(changes: &[PendingChange], link: Option<&Link>, local_id: &str) -> bool {
    of_item(changes, link, local_id).any(|c| c.change == Change::Delete && !c.stopped())
}

/// Marks what the stored changes say of the item: that one waits to be sent, that its delete waits, and for an item with
/// no link that its create waits.
fn mark(link: &mut Option<Link>, unsent: &mut Option<String>, local_id: &str, changes: &[PendingChange]) {
    match link {
        Some(link) => {
            let pending = of_item(changes, Some(link), local_id).next().is_some();
            let deleting = deleting(changes, Some(link), local_id);
            (link.pending, link.deleting) = (pending, deleting);
        }
        None => {
            *unsent = of_item(changes, None, local_id)
                .find(|c| c.change == Change::Create)
                .map(|c| c.connector.clone());
        }
    }
}

fn task_link(task: &Task) -> pa_domain::connector::Link {
    pa_domain::connector::Link { kind: LinkKind::Task, id: task.id.to_string(), title: task.title.clone() }
}

fn task_line(task: &Task) -> String {
    line(&task.title, task.due, task.done)
}

/// A line of the listing: where it comes from, its rule, and whether it waits to be sent.
fn origin_suffix(
    link: Option<&Link>,
    repeats: Option<&str>,
    unsent_to: Option<&str>,
    name_of: &dyn Fn(&str) -> String,
) -> String {
    let mut suffix = String::new();
    if let Some(rule) = repeats {
        suffix.push_str(&format!(", repeats {rule}"));
    }
    if let Some(link) = link {
        suffix.push_str(&format!(", from {}", name_of(&link.connector)));
    }
    if let Some(connector) = unsent_to {
        suffix.push_str(&format!(", not yet sent to {}", name_of(connector)));
    }
    suffix
}

fn line(title: &str, due: Option<NaiveDate>, done: bool) -> String {
    let mut line = title.to_string();
    if let Some(due) = due {
        line.push_str(&format!(", due {due}"));
    }
    if done {
        line.push_str(", done");
    }
    line
}

impl TaskService {
    pub fn tools() -> Vec<ModelTool> {
        let task = || text_property("The current title of the task");
        let project = || text_property("The current title of the project");
        let due = || text_property("The day it is due as YYYY-MM-DD");
        let new_title = || text_property("The new title");
        let new_description = || text_property("The new description");
        let subtask = || {
            text_property("The current title of a subtask of that task; leave out to change the task itself")
        };
        vec![
            tool(
                LIST_TASKS_TOOL,
                "List the user's projects in order of priority with their tasks in rank order, and the tasks without a project, each with its due day and whether it is done and, indented under it, its subtasks. Archived projects are left out unless archived is true; then only they are listed.",
                json!({ "archived": { "type": "boolean", "description": "true lists the archived projects and their tasks instead" } }),
                &[],
            ),
            tool(
                CREATE_PROJECT_TOOL,
                "Create a project, only when the user asks for one.",
                json!({ "title": text_property("The project's title") }),
                &["title"],
            ),
            tool(
                CREATE_TASK_TOOL,
                "Add a task to the user's list, only when the user asks for one. It goes last in the rank.",
                json!({
                    "title": text_property("The task's title"),
                    "project": text_property("The title of an existing project to put it in; leave out for no project"),
                    "due": due(),
                    "subtask_of": text_property("The title of an existing task to add this to as a subtask, instead of a project; leave out for a task"),
                }),
                &["title"],
            ),
            tool(
                EDIT_TASK_TOOL,
                "Change a task's, or one of its subtasks', title, description or due day, only when the user asks. Leave out what stays the same; an empty due removes the due day.",
                json!({ "task": task(), "subtask": subtask(), "title": new_title(), "description": new_description(), "due": due() }),
                &["task"],
            ),
            tool(
                MARK_TASK_DONE_TOOL,
                "Mark a task, or one of its subtasks, done, or not done to reopen it, only when the user says so. It keeps its rank. Marking a task done marks its open subtasks done.",
                json!({ "task": task(), "subtask": subtask(), "done": { "type": "boolean", "description": "false reopens it" } }),
                &["task", "done"],
            ),
            tool(
                DELETE_TASK_TOOL,
                "Delete a task and its subtasks, only when the user asks for it to be deleted. It cannot be undone. A subtask is deleted by the user in Tasks.",
                json!({ "task": task() }),
                &["task"],
            ),
            tool(
                EDIT_PROJECT_TOOL,
                "Change a project's title or description, only when the user asks. Leave out what stays the same.",
                json!({ "project": project(), "title": new_title(), "description": new_description() }),
                &["project"],
            ),
            tool(
                ARCHIVE_PROJECT_TOOL,
                "Archive a project, or bring an archived one back, only when the user asks. Archiving keeps the project and its tasks, hidden and unchangeable until it is brought back.",
                json!({ "project": project(), "archived": { "type": "boolean", "description": "false brings it back" } }),
                &["project", "archived"],
            ),
            tool(
                DELETE_PROJECT_TOOL,
                "Delete a project, only when the user asks for it to be deleted. Its tasks stay, without a project. It cannot be undone.",
                json!({ "project": project() }),
                &["project"],
            ),
        ]
    }

    pub fn offers(tool: &str) -> bool {
        [
            LIST_TASKS_TOOL,
            CREATE_PROJECT_TOOL,
            CREATE_TASK_TOOL,
            EDIT_TASK_TOOL,
            MARK_TASK_DONE_TOOL,
            DELETE_TASK_TOOL,
            EDIT_PROJECT_TOOL,
            DELETE_PROJECT_TOOL,
            ARCHIVE_PROJECT_TOOL,
        ]
        .contains(&tool)
    }

    /// True for every task tool but the listing.
    pub fn writes(tool: &str) -> bool {
        Self::offers(tool) && tool != LIST_TASKS_TOOL
    }

    /// True for the writes auto mode makes without an Approval (ADR 0086).
    pub fn creates(tool: &str) -> bool {
        [CREATE_PROJECT_TOOL, CREATE_TASK_TOOL].contains(&tool)
    }

    /// The Approval a task write asks for in a turn that holds Connector content (ADR 0065): the write may come from
    /// that content rather than the user. `group` is the first request the turn holds already, which this one waits
    /// with (ADR 0070). Err tells the model that the arguments are not a JSON object.
    pub fn approval(
        &self,
        turn: &TurnInProgress<'_>,
        call: &ToolCall,
        group: Option<ApprovalId>,
    ) -> Result<Box<PendingApproval>, Box<ToolExchange>> {
        let Some(arguments) = canonical_json(&call.arguments) else {
            return Err(Box::new(ToolExchange::told(call.clone(), NOT_ON_OFFER)));
        };
        let call = ToolCall { arguments, ..call.clone() };
        let id = ApprovalId::mint();
        Ok(Box::new(PendingApproval {
            id,
            group: group.unwrap_or(id),
            session_id: turn.session_id.clone(),
            connector: TASKS_APPROVAL.into(),
            tool: call.name.clone(),
            kind: ToolKind::OutwardAct,
            offered: vec![ApprovalChoice::Once, ApprovalChoice::Deny],
            arguments_hash: hash(&call.arguments),
            diff: Some(described(&call)),
            answers: turn.answers.to_vec(),
            reply_id: turn.reply_id,
            exchanges: turn.exchanges.to_vec(),
            requested_at: self.ports.clock.now(),
            status: ApprovalStatus::Pending,
            choice: None,
            reason: None,
            result: None,
            resumed: false,
            progress: None,
            call,
        }))
    }

    /// What the model is told about a task write the user answered: the reason of a refusal, or the result of the
    /// write. A write made before a restart is not made again.
    pub async fn resolve(&self, pending: &PendingApproval) -> Result<ToolExchange, StoreError> {
        let call = pending.call.clone();
        if pending.status == ApprovalStatus::Denied {
            let reason = pending.reason.as_ref().map(|r| format!(" Their reason: {r}")).unwrap_or_default();
            return Ok(ToolExchange::told(
                call,
                format!("The user declined this change, so nothing was changed.{reason}"),
            ));
        }
        if let Some(result) = &pending.result {
            // shortcut: a write resumed from its stored result has no links; store them with the result if they are missed.
            return Ok(ToolExchange {
                call,
                result: result.clone(),
                connector_content: true,
                links: Vec::new(),
            });
        }
        if hash(&call.arguments) != pending.arguments_hash {
            return Ok(ToolExchange::told(
                call,
                "The request changed after the user approved it, so nothing was changed.",
            ));
        }
        let answered = self.answer(call).await?;
        self.ports.approvals.record_result(pending.id, &answered.result)?;
        Ok(answered)
    }

    /// Answers the model's call. A listing or a result that holds something linked is Connector content (ADR 0048).
    pub async fn answer(&self, call: ToolCall) -> Result<ToolExchange, StoreError> {
        if call.name == LIST_TASKS_TOOL {
            let archived = serde_json::from_str::<Value>(&call.arguments)
                .is_ok_and(|arguments| arguments.get("archived").and_then(Value::as_bool) == Some(true));
            let (listed, from, links) = self.listed(archived)?;
            return Ok(match from {
                Some(connector) => ToolExchange {
                    result: wrap_connector_content(&connector, LIST_TASKS_TOOL, &listed),
                    call,
                    connector_content: true,
                    links,
                },
                None => ToolExchange { links, ..ToolExchange::told(call, listed) },
            });
        }
        let arguments = serde_json::from_str::<Value>(&call.arguments).unwrap_or_default();
        let mut from = None;
        let mut touched = None;
        let result = match self.write(&call.name, &arguments, &mut from, &mut touched).await {
            Ok(result) => result,
            Err(TaskError::Archived) => {
                "Not changed: the project is archived. Bring it back first, when the user asks.".into()
            }
            Err(TaskError::Linked(..) | TaskError::Repeats(_) | TaskError::LocalSubtasks(_)) => {
                let verb = if call.name == CREATE_TASK_TOOL { "created" } else { "changed" };
                format!(
                    "Not {verb}: that is from another service and read-only here. Tell the user to change it there."
                )
            }
            Err(TaskError::Store(failed)) => return Err(failed),
        };
        let links = touched.iter().map(task_link).collect();
        Ok(match from {
            Some(connector) => ToolExchange {
                result: wrap_connector_content(&connector, &call.name, &result),
                call,
                connector_content: true,
                links,
            },
            None => ToolExchange { links, ..ToolExchange::told(call, result) },
        })
    }

    /// `from` is set to the Connector whose text is in the answer, `touched` to the Task the call created or changed,
    /// or the Task of the Subtask it created or changed.
    async fn write(
        &self,
        tool: &str,
        arguments: &Value,
        from: &mut Option<String>,
        touched: &mut Option<Task>,
    ) -> Result<String, TaskError> {
        let text =
            |key: &str| arguments.get(key).and_then(Value::as_str).map(|value| value.trim().to_string());
        let argument = |key: &str| text(key).unwrap_or_default();
        Ok(match tool {
            CREATE_PROJECT_TOOL => self.create_project_named(&argument("title")).await?,
            CREATE_TASK_TOOL => match due_argument(arguments) {
                Ok(_) if !argument("subtask_of").is_empty() && !argument("project").is_empty() => {
                    "Not created: give subtask_of or project, not both.".into()
                }
                Ok(due) if !argument("subtask_of").is_empty() => {
                    self.create_subtask_named(
                        &argument("subtask_of"),
                        &argument("title"),
                        due.flatten(),
                        touched,
                    )
                    .await?
                }
                Ok(due) => {
                    self.create_task_named(
                        &argument("title"),
                        &argument("project"),
                        due.flatten(),
                        from,
                        touched,
                    )
                    .await?
                }
                Err(malformed) => format!("Not created: {malformed}"),
            },
            EDIT_TASK_TOOL => {
                let due = due_argument(arguments);
                self.edit_task_named(
                    &argument("task"),
                    &argument("subtask"),
                    text("title"),
                    text("description"),
                    due,
                    touched,
                )
                .await?
            }
            MARK_TASK_DONE_TOOL => match arguments.get("done").and_then(Value::as_bool) {
                Some(done) => {
                    self.mark_task_named(&argument("task"), &argument("subtask"), done, touched).await?
                }
                None => "Not changed: say done true or false.".into(),
            },
            DELETE_TASK_TOOL if !argument("subtask").is_empty() => {
                "Not changed: the user deletes a subtask in Tasks.".into()
            }
            DELETE_TASK_TOOL => self.delete_task_named(&argument("task")).await?,
            EDIT_PROJECT_TOOL => {
                self.edit_project_named(&argument("project"), text("title"), text("description")).await?
            }
            DELETE_PROJECT_TOOL => self.delete_project_named(&argument("project")).await?,
            ARCHIVE_PROJECT_TOOL => match arguments.get("archived").and_then(Value::as_bool) {
                Some(archived) => self.archive_project_named(&argument("project"), archived).await?,
                None => "Not changed: say archived true or false.".into(),
            },
            _ => "Not changed: there is no such task tool.".into(),
        })
    }

    async fn create_project_named(&self, title: &str) -> Result<String, StoreError> {
        let taken =
            self.ports.tasks.projects()?.iter().any(|p| p.title.to_lowercase() == title.to_lowercase());
        if taken {
            return Ok(format!("Not created: a project called {title} exists already."));
        }
        Ok(match self.create_project(title, "").await? {
            Some(project) => format!("Created the project {}.", project.title),
            None => "Not created: a project needs a title.".into(),
        })
    }

    async fn create_task_named(
        &self,
        title: &str,
        project: &str,
        due: Option<NaiveDate>,
        from: &mut Option<String>,
        touched: &mut Option<Task>,
    ) -> Result<String, TaskError> {
        let projects = self.ports.tasks.projects()?;
        let found = if project.is_empty() {
            None
        } else {
            let wanted = project.to_lowercase();
            // An open Project before an archived one of the same title.
            let named = projects.iter().filter(|p| p.title.to_lowercase() == wanted);
            match named.min_by_key(|p| p.archived) {
                Some(found) => Some(found),
                None => {
                    // A linked Project's title is written by someone else (ADR 0048).
                    *from = projects.iter().find_map(|p| p.link.as_ref()).map(|l| l.connector.clone());
                    let titles: Vec<&str> = projects.iter().map(|p| p.title.as_str()).collect();
                    let known = if titles.is_empty() {
                        "There are no projects yet.".to_string()
                    } else {
                        format!("The projects are: {}.", titles.join(", "))
                    };
                    return Ok(format!("Not created: no project is called {project}. {known}"));
                }
            }
        };
        let creation = self.create_task_by(found.map(|p| p.id), title, "", due, Author::Model).await?;
        if let TaskCreation::Created(task) = &creation {
            *touched = Some(task.clone());
        }
        Ok(match creation {
            TaskCreation::Created(task) => match found {
                Some(project) => match &project.link {
                    Some(link) => format!(
                        "Added the task {} to {}. It is not yet sent to {}.",
                        task_line(&task),
                        project.title,
                        self.name_of(&link.connector)
                    ),
                    None => format!("Added the task {} to {}.", task_line(&task), project.title),
                },
                None => format!("Added the task {} without a project.", task_line(&task)),
            },
            TaskCreation::Blank => "Not created: a task needs a title.".into(),
            TaskCreation::UnknownProject => format!("Not created: the project {project} is gone."),
        })
    }

    async fn create_subtask_named(
        &self,
        parent: &str,
        title: &str,
        due: Option<NaiveDate>,
        touched: &mut Option<Task>,
    ) -> Result<String, TaskError> {
        let task = match self.task_named(parent)? {
            Ok(task) => task,
            Err(why) => {
                return Ok(why
                    .replacen("Not changed", "Not created", 1)
                    .replace("change it in", "add it in"));
            }
        };
        if let Some(why) = self.unsent_refusal(&task.id.to_string())? {
            return Ok(why.replacen("Not changed", "Not created", 1));
        }
        Ok(match self.create_subtask_by(task.id, title, "", due, Author::Model).await? {
            SubtaskCreation::Created(subtask) => {
                let told = format!(
                    "Added the subtask {} to {}.",
                    line(&subtask.title, subtask.due, subtask.done),
                    task.title
                );
                *touched = Some(task);
                told
            }
            SubtaskCreation::Blank => "Not created: a subtask needs a title.".into(),
            SubtaskCreation::UnknownTask => format!("Not created: the task {parent} is gone."),
        })
    }

    /// The Subtask of `task` whose title is `wanted` in any case. Err tells the model why there is not exactly one.
    fn subtask_named(&self, task: &Task, wanted: &str) -> Result<Result<Subtask, String>, StoreError> {
        let subtasks = self.subtasks_marked()?.into_iter().filter(|s| s.task == task.id).collect();
        Ok(one_named(subtasks, |s| &s.title, |s| s.link.as_ref(), wanted, "subtask", |c| self.name_of(c)))
    }

    /// The Task of that title; one of an archived Project only when no other Task has it, so the model can be told the
    /// Project is archived.
    fn task_named(&self, title: &str) -> Result<Result<Task, String>, StoreError> {
        let (open, archived) = self.split_tasks()?;
        let wanted = title.to_lowercase();
        let pool = if open.iter().any(|t| t.title.to_lowercase() == wanted) { open } else { archived };
        Ok(one_named(pool, |t| &t.title, |t| t.link.as_ref(), title, "task", |c| self.name_of(c)))
    }

    fn project_named(&self, title: &str) -> Result<Result<Project, String>, StoreError> {
        Ok(one_named(
            self.ports.tasks.projects()?,
            |p| &p.title,
            |p| p.link.as_ref(),
            title,
            "project",
            |c| self.name_of(c),
        ))
    }

    async fn edit_task_named(
        &self,
        named: &str,
        subtask: &str,
        title: Option<String>,
        description: Option<String>,
        due: Result<Option<Option<NaiveDate>>, String>,
        touched: &mut Option<Task>,
    ) -> Result<String, TaskError> {
        let task = match self.task_named(named)? {
            Ok(task) => task,
            Err(why) => return Ok(why),
        };
        if let Some(why) = self.unsent_refusal(&task.id.to_string())? {
            return Ok(why);
        }
        if !subtask.is_empty() {
            return self.edit_subtask_named(task, subtask, title, description, due, touched).await;
        }
        let due = match due {
            Ok(due) => due.unwrap_or(task.due),
            Err(malformed) => return Ok(format!("Not changed: {malformed}")),
        };
        let title = title.filter(|t| !t.is_empty()).unwrap_or_else(|| task.title.clone());
        let description = description.unwrap_or_else(|| task.description.clone());
        Ok(match self.edit_task(task.id, &title, &description, due).await? {
            TaskEdit::Edited(edited) => {
                let told = format!("Changed the task to {}.", task_line(&edited));
                *touched = Some(edited);
                told
            }
            TaskEdit::Unknown => format!("Not changed: the task {named} is gone."),
            TaskEdit::Blank => "Not changed: a task needs a title.".into(),
        })
    }

    async fn edit_subtask_named(
        &self,
        task: Task,
        named: &str,
        title: Option<String>,
        description: Option<String>,
        due: Result<Option<Option<NaiveDate>>, String>,
        touched: &mut Option<Task>,
    ) -> Result<String, TaskError> {
        let subtask = match self.subtask_named(&task, named)? {
            Ok(subtask) => subtask,
            Err(why) => return Ok(why),
        };
        if let Some(why) = self.unsent_refusal(&subtask.id.to_string())? {
            return Ok(why);
        }
        let due = match due {
            Ok(due) => due.unwrap_or(subtask.due),
            Err(malformed) => return Ok(format!("Not changed: {malformed}")),
        };
        let title = title.filter(|t| !t.is_empty()).unwrap_or_else(|| subtask.title.clone());
        let description = description.unwrap_or_else(|| subtask.description.clone());
        Ok(match self.edit_subtask(subtask.id, &title, &description, due).await? {
            TaskEdit::Edited(edited) => {
                *touched = Some(task);
                format!("Changed the subtask to {}.", line(&edited.title, edited.due, edited.done))
            }
            TaskEdit::Unknown => format!("Not changed: the subtask {named} is gone."),
            TaskEdit::Blank => "Not changed: a subtask needs a title.".into(),
        })
    }

    async fn mark_task_named(
        &self,
        named: &str,
        subtask: &str,
        done: bool,
        touched: &mut Option<Task>,
    ) -> Result<String, TaskError> {
        let task = match self.task_named(named)? {
            Ok(task) => task,
            Err(why) => return Ok(why),
        };
        if let Some(why) = self.unsent_refusal(&task.id.to_string())? {
            return Ok(why);
        }
        if !subtask.is_empty() {
            let found = match self.subtask_named(&task, subtask)? {
                Ok(found) => found,
                Err(why) => return Ok(why),
            };
            if let Some(why) = self.unsent_refusal(&found.id.to_string())? {
                return Ok(why);
            }
            let marked = self.subtask_done_by(found.id, done, Author::Model).await?;
            if marked.is_some() {
                *touched = Some(task);
            }
            return Ok(match marked {
                Some(found) if done => format!("Marked the subtask {} done.", found.title),
                Some(found) => format!("Reopened the subtask {}.", found.title),
                None => format!("Not changed: the subtask {subtask} is gone."),
            });
        }
        let open = if done {
            self.ports.tasks.all_subtasks()?.iter().filter(|s| s.task == task.id && !s.done).count()
        } else {
            0
        };
        let marked = self.task_done_by(task.id, done, Author::Model).await?;
        touched.clone_from(&marked);
        Ok(match marked {
            Some(task) if done && open > 0 => format!(
                "Marked the task {} done, and its {open} open {} with it.",
                task.title,
                if open == 1 { "subtask" } else { "subtasks" }
            ),
            Some(task) if done => format!("Marked the task {} done.", task.title),
            Some(task) => format!("Reopened the task {}.", task.title),
            None => format!("Not changed: the task {named} is gone."),
        })
    }

    async fn delete_task_named(&self, named: &str) -> Result<String, TaskError> {
        let task = match self.task_named(named)? {
            Ok(task) => task,
            Err(why) => return Ok(why),
        };
        if let Some(why) = self.unsent_refusal(&task.id.to_string())? {
            return Ok(why);
        }
        let went = self.ports.tasks.all_subtasks()?.iter().filter(|s| s.task == task.id).count();
        Ok(match self.delete_task_by(task.id, Author::Model).await? {
            Some(task) if went > 0 => format!(
                "Deleted the task {} and its {went} {}.",
                task.title,
                if went == 1 { "subtask" } else { "subtasks" }
            ),
            Some(task) => format!("Deleted the task {}.", task.title),
            None => format!("Not changed: the task {named} is gone."),
        })
    }

    async fn edit_project_named(
        &self,
        named: &str,
        title: Option<String>,
        description: Option<String>,
    ) -> Result<String, TaskError> {
        let project = match self.project_named(named)? {
            Ok(project) => project,
            Err(why) => return Ok(why),
        };
        let title = title.filter(|t| !t.is_empty()).unwrap_or_else(|| project.title.clone());
        let taken = self
            .ports
            .tasks
            .projects()?
            .iter()
            .any(|p| p.id != project.id && p.title.to_lowercase() == title.to_lowercase());
        if taken {
            return Ok(format!("Not changed: a project called {title} exists already."));
        }
        let description = description.unwrap_or_else(|| project.description.clone());
        Ok(match self.edit_project(project.id, &title, &description).await? {
            TaskEdit::Edited(edited) => format!("Changed the project to {}.", edited.title),
            TaskEdit::Unknown => format!("Not changed: the project {named} is gone."),
            TaskEdit::Blank => "Not changed: a project needs a title.".into(),
        })
    }

    async fn delete_project_named(&self, named: &str) -> Result<String, TaskError> {
        let project = match self.project_named(named)? {
            Ok(project) => project,
            Err(why) => return Ok(why),
        };
        Ok(match self.delete_project(project.id).await? {
            Some(project) => {
                format!("Deleted the project {}; its tasks stay, without a project.", project.title)
            }
            None => format!("Not changed: the project {named} is gone."),
        })
    }

    async fn archive_project_named(&self, named: &str, archived: bool) -> Result<String, TaskError> {
        let project = match self.project_named(named)? {
            Ok(project) => project,
            Err(why) => return Ok(why),
        };
        Ok(match self.archive_project(project.id, archived).await? {
            Some(project) if archived => {
                format!("Archived the project {}; it and its tasks are kept, hidden.", project.title)
            }
            Some(project) => format!("Brought back the project {}.", project.title),
            None => format!("Not changed: the project {named} is gone."),
        })
    }

    /// The Tasks of the Projects that are not archived, and those of the ones that are, each in the global rank. A Task
    /// the user deleted that the Connector has not answered yet is in neither (decision D6).
    fn split_tasks(&self) -> Result<(Vec<Task>, Vec<Task>), StoreError> {
        let projects = self.ports.tasks.projects()?;
        let changes = self.ports.sync.pending_changes()?;
        let tasks = self
            .ports
            .tasks
            .all_tasks()?
            .into_iter()
            .filter(|t| !deleting(&changes, t.link.as_ref(), &t.id.to_string()))
            .map(|mut t| {
                mark(&mut t.link, &mut t.unsent, &t.id.to_string(), &changes);
                t
            });
        Ok(tasks
            .partition(|t| !t.project.is_some_and(|id| projects.iter().any(|p| p.id == id && p.archived))))
    }

    fn ensure_task_unlinked(&self, id: TaskId) -> Result<(), TaskError> {
        match self.ports.tasks.all_tasks()?.iter().find(|t| t.id == id) {
            Some(Task { link: Some(link), .. }) => {
                Err(TaskError::Linked(Linked::Task, link.connector.clone()))
            }
            _ => Ok(()),
        }
    }

    fn mark_task(&self, task: &mut Task) -> Result<(), StoreError> {
        let changes = self.ports.sync.pending_changes()?;
        mark(&mut task.link, &mut task.unsent, &task.id.to_string(), &changes);
        Ok(())
    }

    fn mark_subtask(&self, subtask: &mut Subtask) -> Result<(), StoreError> {
        let changes = self.ports.sync.pending_changes()?;
        mark(&mut subtask.link, &mut subtask.unsent, &subtask.id.to_string(), &changes);
        let all = self.ports.tasks.all_subtasks()?;
        subtask.below = self.below(&all)?.remove(&subtask.id).unwrap_or_default();
        Ok(())
    }

    /// For each linked Subtask, the Subtasks below it at the Connector (see `Subtask::below`).
    fn below(&self, subtasks: &[Subtask]) -> Result<HashMap<SubtaskId, Vec<SubtaskId>>, StoreError> {
        let connectors: HashSet<&str> =
            subtasks.iter().filter_map(|s| s.link.as_ref().map(|l| l.connector.as_str())).collect();
        let mut below = HashMap::new();
        for connector in connectors {
            let items = self.ports.sync.linked(connector)?;
            for (subtask, link) in subtasks
                .iter()
                .filter_map(|s| s.link.as_ref().filter(|l| l.connector == connector).map(|l| (s, l)))
            {
                let ids = below_of(&items, &link.external_id)
                    .into_iter()
                    .filter_map(|item| subtasks.iter().find(|s| s.id.to_string() == item.local_id))
                    .map(|s| s.id)
                    .collect();
                below.insert(subtask.id, ids);
            }
        }
        Ok(below)
    }

    fn tasks_marked(&self, mut tasks: Vec<Task>) -> Result<Vec<Task>, StoreError> {
        let changes = self.ports.sync.pending_changes()?;
        tasks.iter_mut().for_each(|t| mark(&mut t.link, &mut t.unsent, &t.id.to_string(), &changes));
        Ok(tasks)
    }

    /// The Subtasks that are not hidden, marked: those of a Task that is being deleted are hidden with it.
    fn subtasks_marked(&self) -> Result<Vec<Subtask>, StoreError> {
        let changes = self.ports.sync.pending_changes()?;
        let tasks = self.ports.tasks.all_tasks()?;
        let hidden: HashSet<TaskId> = tasks
            .iter()
            .filter(|t| deleting(&changes, t.link.as_ref(), &t.id.to_string()))
            .map(|t| t.id)
            .collect();
        let all = self.ports.tasks.all_subtasks()?;
        let mut below = self.below(&all)?;
        // The Subtasks below one that is being deleted go with it at the Connector: they are hidden with it.
        let going: HashSet<SubtaskId> = all
            .iter()
            .filter(|s| deleting(&changes, s.link.as_ref(), &s.id.to_string()))
            .flat_map(|s| below.get(&s.id).cloned().unwrap_or_default())
            .collect();
        Ok(all
            .into_iter()
            .filter(|s| {
                !hidden.contains(&s.task)
                    && !going.contains(&s.id)
                    && !deleting(&changes, s.link.as_ref(), &s.id.to_string())
            })
            .map(|mut s| {
                mark(&mut s.link, &mut s.unsent, &s.id.to_string(), &changes);
                s.below = below.remove(&s.id).unwrap_or_default();
                s
            })
            .collect())
    }

    /// The Create change waiting for the Task or Subtask with this local id.
    fn create_waiting(&self, local_id: &str) -> Result<Option<PendingChange>, StoreError> {
        Ok(self
            .ports
            .sync
            .pending_changes()?
            .into_iter()
            .find(|c| c.change == Change::Create && c.external_id == local_id))
    }

    /// What the model is told when the Task or Subtask is waiting to be added at the Connector: it is the user's, and
    /// the model's change would go out with the create.
    fn unsent_refusal(&self, local_id: &str) -> Result<Option<String>, StoreError> {
        Ok(self.create_waiting(local_id)?.map(|waiting| {
            format!(
                "Not changed: that is waiting to be added to {} and read-only here. Tell the user to change it in Tasks.",
                self.name_of(&waiting.connector)
            )
        }))
    }

    fn is_deleting(&self, link: Option<&Link>, local_id: &str) -> Result<bool, StoreError> {
        Ok(deleting(&self.ports.sync.pending_changes()?, link, local_id))
    }

    /// Stores the create of the Task or Subtask with this local id.
    fn record_create(&self, connector: &str, local_id: String, author: Author) -> Result<(), StoreError> {
        self.ports.sync.add_change(&PendingChange {
            connector: connector.to_string(),
            external_id: local_id,
            change: Change::Create,
            key: PendingChange::new_key(),
            author,
            made_at: self.ports.clock.now(),
            attempts: 0,
            tried: None,
            tried_edit: Replaced::default(),
        })
    }

    /// Stores the delete of the item and drops the Done and Edit changes of it: a delete replaces them. The delete keeps
    /// the completion it replaced in `tried`: the done mark here is then the user's, not what both sides agreed on, so
    /// the Sync does not compare it with the Connector's, and it is stored again when the delete is not carried out.
    /// The changes of the Subtasks that go with the item stay and are not sent while the delete waits (see
    /// `SyncService::send`), so they are still there when the delete is not carried out. `id` is the id at the
    /// Connector, or the local id of an item whose create may have been sent. The delete also keeps what the sends of the
    /// edit it replaced carried (`tried_edit`), so that edit coming back is not read as a change at the Connector.
    fn record_delete(&self, connector: &str, id: &str, author: Author) -> Result<(), StoreError> {
        let mut completion = None;
        let mut tried_edit = Replaced::default();
        for stored in self.ports.sync.pending_changes()? {
            let item = stored.external_id == id && matches!(stored.change, Change::Done(_) | Change::Edit);
            if stored.connector == connector && item {
                if let Change::Done(done) = stored.change {
                    completion = Some((stored.key.clone(), done));
                } else {
                    tried_edit = stored.tried_edit.clone();
                }
                self.ports.sync.remove_change(&stored.key)?;
            }
        }
        self.ports.sync.add_change(&PendingChange {
            connector: connector.to_string(),
            external_id: id.to_string(),
            change: Change::Delete,
            key: PendingChange::new_key(),
            author,
            made_at: self.ports.clock.now(),
            attempts: 0,
            tried: completion,
            tried_edit,
        })
    }

    /// Removes the Create changes of these Subtasks (by local id): nothing is added at the Connector under a Task that is
    /// going.
    fn drop_creates(&self, local_ids: &[String]) -> Result<(), StoreError> {
        for stored in self.ports.sync.pending_changes()? {
            if stored.change == Change::Create && local_ids.contains(&stored.external_id) {
                self.ports.sync.remove_change(&stored.key)?;
            }
        }
        Ok(())
    }

    /// Whether the user is connected to the Connector. A change made while not connected is not stored (ADR 0049: a later
    /// connect is a new Approval and sends none of the earlier changes): the item changes here, and the first read after
    /// the connect puts the Connector's state back. An Extension the build does not register is never connected: no
    /// Sync of it exists to send a change.
    fn connected(&self, link: &Link) -> Result<bool, StoreError> {
        let registered = self.ports.task_extensions.iter().any(|e| e.description.id == link.connector);
        Ok(registered && self.ports.sync.extension_settings(&link.connector)?.connected_at.is_some())
    }

    /// Stores the change to send for a linked item (ADR 0049). One change waits for an item: the same change again
    /// keeps the stored one with its key, and the opposite one replaces it, so the Connector ends in the last state the
    /// user chose. Nothing is stored when the item is already in that state with nothing waiting.
    fn record_change(
        &self,
        link: &Link,
        was_done: bool,
        done: bool,
        author: Author,
    ) -> Result<(), StoreError> {
        if !self.connected(link)? {
            return Ok(());
        }
        let waiting = self.ports.sync.pending_changes()?;
        let here = |c: &&PendingChange| {
            c.connector == link.connector
                && c.external_id == link.external_id
                && matches!(c.change, Change::Done(_))
        };
        let tried = match waiting.iter().find(here) {
            Some(stored) if stored.change == Change::Done(done) => return Ok(()),
            Some(stored) => {
                self.ports.sync.remove_change(&stored.key)?;
                if stored.attempts > 0 {
                    stored.done_value().map(|sent| (stored.key.clone(), sent))
                } else {
                    stored.tried.clone()
                }
            }
            None if was_done == done => return Ok(()),
            None => None,
        };
        // The Connector carries a key out once: a send of this value that may have reached it is not made again under
        // a new key (a repeating task would skip another occurrence).
        let key = tried
            .as_ref()
            .filter(|(_, sent)| *sent == done)
            .map_or_else(PendingChange::new_key, |(key, _)| key.clone());
        self.ports.sync.add_change(&PendingChange {
            connector: link.connector.clone(),
            external_id: link.external_id.clone(),
            change: Change::Done(done),
            key,
            author,
            made_at: self.ports.clock.now(),
            attempts: 0,
            tried,
            tried_edit: Replaced::default(),
        })
    }

    /// Stores the edit of a linked item to send (ADR 0049): the title, description and due day it now holds against the
    /// values both sides last agreed on. One edit waits for an item. A new edit replaces it under a new key: the
    /// Connector carries a key out once, so a second edit sent under the key of an earlier send that may have reached
    /// it would be dropped. An item back at the agreed values has nothing to send, except after a send that may have
    /// reached the Connector (see below). Whoever calls it has cleared the item's `replaced`, as the user has changed it
    /// again.
    fn record_edit(
        &self,
        link: &Link,
        before: &Fields,
        now: &Fields,
        author: Author,
    ) -> Result<(), StoreError> {
        let item = self
            .ports
            .sync
            .linked(&link.connector)?
            .into_iter()
            .find(|item| item.external_id == link.external_id);
        if !self.connected(link)? {
            // Not connected: no change is stored, and the agreed values become these, so the next read takes the
            // Connector's.
            return match item {
                Some(_) => {
                    self.ports.sync.save_agreed(&link.connector, &link.external_id, now, &Replaced::default())
                }
                None => Ok(()),
            };
        }
        let agreed = item.and_then(|item| item.agreed).unwrap_or_else(|| before.clone());
        let mut tried_edit = Replaced::default();
        for stored in self.ports.sync.pending_changes()?.iter().filter(|c| {
            c.connector == link.connector && c.external_id == link.external_id && c.change == Change::Edit
        }) {
            self.ports.sync.remove_change(&stored.key)?;
            tried_edit = stored.tried_edit.clone();
        }
        // Back at the agreed values nothing is sent, unless a send of the replaced edit may have reached the Connector: its
        // row stays for `tried_edit`, and the send is made if that write shows up (see `SyncService::apply`).
        if *now == agreed && tried_edit.is_empty() {
            return Ok(());
        }
        self.ports.sync.add_change(&PendingChange {
            connector: link.connector.clone(),
            external_id: link.external_id.clone(),
            change: Change::Edit,
            key: PendingChange::new_key(),
            author,
            made_at: self.ports.clock.now(),
            attempts: 0,
            tried: None,
            tried_edit,
        })
    }

    /// Clears the `replaced` mark of the linked item and leaves its agreed values as they are.
    fn dismiss(&self, link: &Link, local: Fields) -> Result<(), StoreError> {
        let agreed = self
            .ports
            .sync
            .linked(&link.connector)?
            .into_iter()
            .find(|item| item.external_id == link.external_id)
            .and_then(|item| item.agreed)
            .unwrap_or(local);
        self.ports.sync.set_notice(&link.connector, &link.external_id, None)?;
        self.ports.sync.save_agreed(&link.connector, &link.external_id, &agreed, &Replaced::default())
    }

    /// Marks a Task done or not done, as `author`. Only the user changes a Linked Task: the change is stored with the
    /// Task's change. A change by the model to a linked item is refused, as before (ADR 0049: the later ticket asks).
    async fn task_done_by(&self, id: TaskId, done: bool, author: Author) -> Result<Option<Task>, TaskError> {
        self.guarded(|| {
            let found = self.ports.tasks.all_tasks()?.into_iter().find(|t| t.id == id);
            if let Some(t) = &found
                && self.is_deleting(t.link.as_ref(), &t.id.to_string())?
            {
                return Ok(None);
            }
            if let Some(link) = found.as_ref().and_then(|t| t.link.as_ref())
                && author != Author::User
            {
                return Err(TaskError::Linked(Linked::Task, link.connector.clone()));
            }
            self.ensure_task_open(id)?;
            let linked = found.as_ref().is_some_and(|t| t.link.is_some());
            let open: Vec<Subtask> = if done && linked {
                // Each linked Subtask the cascade completes is a change of its own, stored before its Task's.
                self.subtasks_marked()?.into_iter().filter(|s| s.task == id && !s.done).collect()
            } else {
                Vec::new()
            };
            let Some(mut task) = self.ports.tasks.set_task_done(id, done)? else { return Ok(None) };
            // A Task that repeats comes back open at the Connector, so its Subtasks are not closed there for good
            // (ADR 0050): they stay open here and only the Task's change is stored.
            let repeats = found.as_ref().is_some_and(|t| t.repeats.is_some());
            for subtask in open {
                if repeats {
                    self.ports.tasks.set_subtask_done(subtask.id, false)?;
                } else if let Some(link) = &subtask.link {
                    self.record_change(link, false, true, author)?;
                }
            }
            if let (Some(link), Some(before)) = (&task.link, &found) {
                self.record_change(link, before.done, done, author)?;
            }
            self.mark_task(&mut task)?;
            Ok(Some(task))
        })
    }

    async fn subtask_done_by(
        &self,
        id: SubtaskId,
        done: bool,
        author: Author,
    ) -> Result<Option<Subtask>, TaskError> {
        self.guarded(|| {
            let found = self.ports.tasks.all_subtasks()?.into_iter().find(|s| s.id == id);
            if let Some(s) = &found
                && self.is_deleting(s.link.as_ref(), &s.id.to_string())?
            {
                return Ok(None);
            }
            if let Some(link) = found.as_ref().and_then(|s| s.link.as_ref())
                && author != Author::User
            {
                return Err(TaskError::Linked(Linked::Subtask, link.connector.clone()));
            }
            self.ensure_subtask_open(id)?;
            let Some(mut subtask) = self.ports.tasks.set_subtask_done(id, done)? else { return Ok(None) };
            if let (Some(link), Some(before)) = (&subtask.link, &found) {
                self.record_change(link, before.done, done, author)?;
            }
            self.mark_subtask(&mut subtask)?;
            Ok(Some(subtask))
        })
    }

    /// A new Task, as `author`. The user's Task in a linked Project of a connected Connector is stored with a create to
    /// send (ADR 0049); a Task the model makes stays here (a later change asks the user first).
    async fn create_task_by(
        &self,
        project: Option<ProjectId>,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
        author: Author,
    ) -> Result<TaskCreation, TaskError> {
        let title = title.trim();
        if title.is_empty() {
            return Ok(TaskCreation::Blank);
        }
        let mut task = Task {
            id: TaskId::mint(),
            project,
            title: title.into(),
            description: description.trim().into(),
            done: false,
            due,
            link: None,
            repeats: None,
            unsent: None,
        };
        self.guarded(|| {
            self.ensure_open(project)?;
            if !self.ports.tasks.add_task(&task)? {
                return Ok(TaskCreation::UnknownProject);
            }
            let link = self
                .ports
                .tasks
                .projects()?
                .into_iter()
                .find(|p| Some(p.id) == project)
                .and_then(|p| p.link)
                .filter(|_| author == Author::User);
            if let Some(link) = link
                && self.connected(&link)?
            {
                self.record_create(&link.connector, task.id.to_string(), author)?;
                task.unsent = Some(link.connector);
            }
            Ok(TaskCreation::Created(task.clone()))
        })
    }

    /// A new Subtask, as `author`. The user's Subtask of a Linked Task, or of a Task whose create waits, is stored with
    /// a create to send, after its Task's.
    async fn create_subtask_by(
        &self,
        task: TaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
        author: Author,
    ) -> Result<SubtaskCreation, TaskError> {
        let title = title.trim();
        if title.is_empty() {
            return Ok(SubtaskCreation::Blank);
        }
        let mut subtask = Subtask {
            id: SubtaskId::mint(),
            task,
            title: title.into(),
            description: description.trim().into(),
            done: false,
            due,
            link: None,
            repeats: None,
            unsent: None,
            below: Vec::new(),
        };
        self.guarded(|| {
            self.ensure_task_open(task)?;
            let parent = self.ports.tasks.all_tasks()?.into_iter().find(|t| t.id == task);
            let changes = self.ports.sync.pending_changes()?;
            if parent.as_ref().is_some_and(|t| deleting(&changes, t.link.as_ref(), &t.id.to_string())) {
                return Ok(SubtaskCreation::UnknownTask);
            }
            // Only the user adds a Subtask to a Linked Task: one the model made would block the user's delete.
            if author != Author::User
                && let Some(link) = parent.as_ref().and_then(|t| t.link.as_ref())
            {
                return Err(TaskError::Linked(Linked::Task, link.connector.clone()));
            }
            if !self.ports.tasks.add_subtask(&subtask)? {
                return Ok(SubtaskCreation::UnknownTask);
            }
            let connector = match &parent {
                Some(Task { link: Some(link), .. }) => self.connected(link)?.then(|| link.connector.clone()),
                Some(parent) => changes
                    .iter()
                    .find(|c| c.change == Change::Create && c.external_id == parent.id.to_string())
                    .map(|c| c.connector.clone()),
                None => None,
            };
            if let (Some(connector), Author::User) = (connector, author) {
                self.record_create(&connector, subtask.id.to_string(), author)?;
                subtask.unsent = Some(connector);
            }
            Ok(SubtaskCreation::Created(Box::new(subtask.clone())))
        })
    }

    /// Deletes the Task and its Subtasks. A Linked Task of a connected Connector is kept, marked as being deleted and
    /// hidden, with a delete to send (decision D6): the Sync deletes it here when the Connector answered. One whose
    /// create waits is deleted here and its create dropped, unless a send of the create may have reached the Connector:
    /// then it is hidden and deleted at the Connector once linked. Only the user's delete is sent.
    async fn delete_task_by(&self, id: TaskId, author: Author) -> Result<Option<Task>, TaskError> {
        self.guarded(|| {
            self.ensure_task_open(id)?;
            let Some(task) = self.ports.tasks.all_tasks()?.into_iter().find(|t| t.id == id) else {
                return Ok(None);
            };
            let changes = self.ports.sync.pending_changes()?;
            let local_id = id.to_string();
            if deleting(&changes, task.link.as_ref(), &local_id) {
                return Ok(None);
            }
            let subtasks: Vec<Subtask> =
                self.ports.tasks.all_subtasks()?.into_iter().filter(|s| s.task == id).collect();
            let local_ids: Vec<String> = subtasks.iter().map(|s| s.id.to_string()).collect();
            let sent_create = changes
                .iter()
                .find(|c| c.change == Change::Create && c.external_id == local_id && c.attempts > 0)
                .cloned();
            match (&task.link, sent_create) {
                (Some(link), _) if self.connected(link)? => {
                    if author != Author::User {
                        return Err(TaskError::Linked(Linked::Task, link.connector.clone()));
                    }
                    // The Connector deletes a task with its sub-tasks. A Subtask that exists only here has nothing there to
                    // mirror, so the user decides about it first.
                    let only_here = |s: &Subtask| {
                        s.link.is_none()
                            && !changes
                                .iter()
                                .any(|c| c.change == Change::Create && c.external_id == s.id.to_string())
                    };
                    if subtasks.iter().any(only_here) {
                        return Err(TaskError::LocalSubtasks(link.connector.clone()));
                    }
                    self.drop_creates(&local_ids)?;
                    self.record_delete(&link.connector, &link.external_id, author)?;
                    let mut task = task;
                    self.mark_task(&mut task)?;
                    Ok(Some(task))
                }
                (None, Some(create)) => {
                    // A send of the create may have reached the Connector: the task is deleted there once it is linked.
                    if author != Author::User {
                        return Err(TaskError::Linked(Linked::Task, create.connector.clone()));
                    }
                    let connector = create.connector.clone();
                    self.drop_creates(&local_ids)?;
                    self.record_delete(&connector, &local_id, author)?;
                    let mut task = task;
                    self.mark_task(&mut task)?;
                    Ok(Some(task))
                }
                _ => {
                    self.drop_creates(&[vec![local_id.clone()], local_ids].concat())?;
                    Ok(self.ports.tasks.delete_task(id)?)
                }
            }
        })
    }

    /// Deletes the Subtask: as `delete_task_by` does for a Task.
    async fn delete_subtask_by(&self, id: SubtaskId, author: Author) -> Result<Option<Subtask>, TaskError> {
        self.guarded(|| {
            self.ensure_subtask_open(id)?;
            let Some(subtask) = self.ports.tasks.all_subtasks()?.into_iter().find(|s| s.id == id) else {
                return Ok(None);
            };
            let changes = self.ports.sync.pending_changes()?;
            let local_id = id.to_string();
            if deleting(&changes, subtask.link.as_ref(), &local_id) {
                return Ok(None);
            }
            let sent_create = changes
                .iter()
                .find(|c| c.change == Change::Create && c.external_id == local_id && c.attempts > 0)
                .cloned();
            match (&subtask.link, sent_create) {
                (Some(link), _) if self.connected(link)? => {
                    if author != Author::User {
                        return Err(TaskError::Linked(Linked::Subtask, link.connector.clone()));
                    }
                    // The Connector deletes the sub-tasks below it, which are Subtasks here: they go with it.
                    self.record_delete(&link.connector, &link.external_id, author)?;
                    let mut subtask = subtask;
                    self.mark_subtask(&mut subtask)?;
                    Ok(Some(subtask))
                }
                (None, Some(create)) => {
                    if author != Author::User {
                        return Err(TaskError::Linked(Linked::Subtask, create.connector.clone()));
                    }
                    let connector = create.connector.clone();
                    self.record_delete(&connector, &local_id, author)?;
                    let mut subtask = subtask;
                    self.mark_subtask(&mut subtask)?;
                    Ok(Some(subtask))
                }
                _ => {
                    self.drop_creates(&[local_id])?;
                    Ok(self.ports.tasks.delete_subtask(id)?)
                }
            }
        })
    }

    fn ensure_project_unlinked(&self, id: ProjectId) -> Result<(), TaskError> {
        match self.ports.tasks.projects()?.iter().find(|p| p.id == id) {
            Some(Project { link: Some(link), .. }) => {
                Err(TaskError::Linked(Linked::Project, link.connector.clone()))
            }
            _ => Ok(()),
        }
    }

    /// Runs the archived check and the write that follows as one transaction. The Sync archives Projects from the
    /// background through writes that are transactions too, and a transaction holds the store for its thread, so
    /// an archive lands before the check or after the write, never between them.
    /// A refusal ends the transaction as it stands, before any write; a store failure rolls it back, so a Task change
    /// and the change to send are stored together or not at all.
    fn guarded<T>(&self, work: impl FnOnce() -> Result<T, TaskError>) -> Result<T, TaskError> {
        let mut refused = None;
        let value = in_transaction(self.ports.transactions.as_ref(), || match work() {
            Ok(value) => Ok(Some(value)),
            Err(TaskError::Store(failed)) => Err(failed),
            Err(other) => {
                refused = Some(other);
                Ok(None)
            }
        })?;
        value.ok_or_else(|| refused.expect("a refusal gave no value"))
    }

    fn ensure_open(&self, project: Option<ProjectId>) -> Result<(), TaskError> {
        let Some(id) = project else { return Ok(()) };
        if self.ports.tasks.projects()?.iter().any(|p| p.id == id && p.archived) {
            return Err(TaskError::Archived);
        }
        Ok(())
    }

    /// An unknown Task passes: the store answers for it.
    fn ensure_task_open(&self, id: TaskId) -> Result<(), TaskError> {
        let project = self.ports.tasks.all_tasks()?.iter().find(|t| t.id == id).and_then(|t| t.project);
        self.ensure_open(project)
    }

    fn ensure_subtask_open(&self, id: SubtaskId) -> Result<(), TaskError> {
        match self.ports.tasks.all_subtasks()?.iter().find(|s| s.id == id) {
            Some(subtask) => self.ensure_task_open(subtask.task),
            None => Ok(()),
        }
    }

    /// The listing for the model, the name of the Connector when it holds anything linked (such a listing is
    /// Connector content, ADR 0048), and a link to each Task it shows, in the order of the listing.
    fn listed(
        &self,
        archived: bool,
    ) -> Result<(String, Option<String>, Vec<pa_domain::connector::Link>), StoreError> {
        let all_projects = self.ports.tasks.projects()?;
        let projects: Vec<&Project> = all_projects.iter().filter(|p| p.archived == archived).collect();
        let (open, hidden) = self.split_tasks()?;
        let tasks = if archived { hidden } else { open };
        // Done Linked Tasks are never removed, so a real account holds thousands: the listing leaves them out.
        let mut left_out = 0;
        let mut left_out_from: Option<String> = None;
        let mut note_left_out = |link: &Option<Link>| {
            left_out += 1;
            left_out_from
                .get_or_insert_with(|| link.as_ref().map(|l| l.connector.clone()).unwrap_or_default());
        };
        let tasks: Vec<Task> = tasks
            .into_iter()
            .filter(|t| {
                let skip = t.done && t.link.is_some();
                if skip {
                    note_left_out(&t.link);
                }
                !skip
            })
            .collect();
        let shown: std::collections::HashSet<TaskId> = tasks.iter().map(|t| t.id).collect();
        let subtasks: Vec<Subtask> = self
            .subtasks_marked()?
            .into_iter()
            .filter(|s| shown.contains(&s.task))
            .filter(|s| {
                let skip = s.done && s.link.is_some();
                if skip {
                    note_left_out(&s.link);
                }
                !skip
            })
            .collect();
        if archived && projects.is_empty() {
            return Ok(("No archived projects.".into(), None, Vec::new()));
        }
        if projects.is_empty() && tasks.is_empty() {
            return Ok(("No projects and no tasks yet.".into(), None, Vec::new()));
        }
        let from = projects
            .iter()
            .find_map(|p| p.link.as_ref())
            .or_else(|| tasks.iter().find_map(|t| t.link.as_ref()))
            .or_else(|| subtasks.iter().find_map(|s| s.link.as_ref()))
            .map(|link| link.connector.clone());
        // A Task a Mail Inbox Run made carries the mail's link as its description: the listing holds mail content as
        // well (ADR 0048), and so its Tasks ask for an Approval (ADR 0065).
        let from = match from {
            None => {
                let made = self.ports.mail_inbox_runs.acts()?;
                tasks
                    .iter()
                    .any(|t| made.iter().any(|a| a.task_id == t.id))
                    .then(|| super::mail::CONNECTOR.to_string())
            }
            from => from,
        };
        let name_of = |connector: &str| self.name_of(connector);
        let mut links = Vec::new();
        let mut task_lines = |listed: &mut String, task: &Task, indent: &str| {
            links.push(task_link(task));
            let unsent = all_projects
                .iter()
                .find(|p| Some(p.id) == task.project)
                .and_then(|p| p.link.as_ref())
                .filter(|_| task.link.is_none())
                .map(|link| link.connector.as_str());
            listed.push_str(&format!(
                "\n{indent}- {}{}",
                task_line(task),
                origin_suffix(task.link.as_ref(), task.repeats.as_deref(), unsent, &name_of)
            ));
            for subtask in subtasks.iter().filter(|s| s.task == task.id) {
                listed.push_str(&format!(
                    "\n{indent}  - subtask {}{}",
                    line(&subtask.title, subtask.due, subtask.done),
                    origin_suffix(subtask.link.as_ref(), subtask.repeats.as_deref(), None, &name_of)
                ));
            }
        };
        let mut listed = String::from(if archived {
            "Archived projects, most important first:"
        } else {
            "Projects, most important first:"
        });
        if projects.is_empty() {
            listed.push_str(" none");
        }
        for project in &projects {
            listed.push_str(&format!("\n- {}", project.title));
            if let Some(link) = &project.link {
                listed.push_str(&format!(" (from {})", name_of(&link.connector)));
            }
            for task in tasks.iter().filter(|t| t.project == Some(project.id)) {
                task_lines(&mut listed, task, "  ");
            }
        }
        if archived {
            listed.push_str(&left_out_line(left_out, left_out_from.map(|c| name_of(&c))));
            // The Tasks tab does not open a Task of an archived Project, so these get no links.
            return Ok((listed, from, Vec::new()));
        }
        listed.push_str("\nWithout a project:");
        let loose: Vec<&Task> = tasks.iter().filter(|t| t.project.is_none()).collect();
        if loose.is_empty() {
            listed.push_str(" none");
        }
        for task in loose {
            task_lines(&mut listed, task, "");
        }
        listed.push_str(&left_out_line(left_out, left_out_from.map(|c| name_of(&c))));
        Ok((listed, from, links))
    }
}

#[async_trait]
impl Tasks for TaskService {
    async fn projects(&self) -> Result<Vec<Project>, StoreError> {
        self.ports.tasks.projects()
    }

    async fn create_project(&self, title: &str, description: &str) -> Result<Option<Project>, StoreError> {
        let title = title.trim();
        if title.is_empty() {
            return Ok(None);
        }
        let project = Project {
            id: ProjectId::mint(),
            title: title.into(),
            description: description.trim().into(),
            archived: false,
            link: None,
        };
        self.ports.tasks.add_project(&project)?;
        Ok(Some(project))
    }

    async fn move_project(&self, id: ProjectId, position: usize) -> Result<Option<Vec<Project>>, StoreError> {
        if !self.ports.tasks.move_project(id, position)? {
            return Ok(None);
        }
        self.ports.tasks.projects().map(Some)
    }

    async fn edit_project(
        &self,
        id: ProjectId,
        title: &str,
        description: &str,
    ) -> Result<TaskEdit<Project>, TaskError> {
        let title = title.trim();
        self.guarded(|| {
            self.ensure_project_unlinked(id)?;
            self.ensure_open(Some(id))?;
            if title.is_empty() {
                return Ok(TaskEdit::Blank);
            }
            Ok(self
                .ports
                .tasks
                .edit_project(id, title, description.trim())?
                .map_or(TaskEdit::Unknown, TaskEdit::Edited))
        })
    }

    async fn archive_project(&self, id: ProjectId, archived: bool) -> Result<Option<Project>, TaskError> {
        self.guarded(|| {
            self.ensure_project_unlinked(id)?;
            Ok(self.ports.tasks.set_project_archived(id, archived)?)
        })
    }

    async fn delete_project(&self, id: ProjectId) -> Result<Option<Project>, TaskError> {
        self.guarded(|| {
            self.ensure_project_unlinked(id)?;
            Ok(self.ports.tasks.delete_project(id)?)
        })
    }

    async fn all_tasks(&self) -> Result<Vec<Task>, StoreError> {
        Ok(self.split_tasks()?.0)
    }

    async fn archived_tasks(&self) -> Result<Vec<Task>, StoreError> {
        Ok(self.split_tasks()?.1)
    }

    async fn create_task(
        &self,
        project: Option<ProjectId>,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<TaskCreation, TaskError> {
        self.create_task_by(project, title, description, due, Author::User).await
    }

    async fn move_task(&self, id: TaskId, position: usize) -> Result<Option<Vec<Task>>, TaskError> {
        self.guarded(|| {
            self.ensure_task_open(id)?;
            // `position` counts the Tasks shown, the moving one left out; the store counts every Task, archived ones too,
            // which stay where they are.
            let every: Vec<TaskId> =
                self.ports.tasks.all_tasks()?.iter().map(|t| t.id).filter(|each| *each != id).collect();
            let shown_now: Vec<TaskId> = self.split_tasks()?.0.iter().map(|t| t.id).collect();
            let current = shown_now.iter().position(|each| *each == id);
            let shown: Vec<TaskId> = shown_now.into_iter().filter(|each| *each != id).collect();
            let index = |task: Option<&TaskId>| task.and_then(|t| every.iter().position(|each| each == t));
            // Moved down: just after the shown Task before `position`, so no hidden Task is passed. Moved up or kept: just
            // before the shown Task at `position`.
            let at = match position.checked_sub(1).filter(|_| current.is_some_and(|now| position > now)) {
                Some(before) => index(shown.get(before).or(shown.last())).map(|i| i + 1),
                None => index(shown.get(position)),
            }
            .unwrap_or(every.len());
            if !self.ports.tasks.move_task(id, at)? {
                return Ok(None);
            }
            Ok(Some(self.split_tasks()?.0))
        })
    }

    async fn assign_task(&self, id: TaskId, project: Option<ProjectId>) -> Result<TaskAssignment, TaskError> {
        self.guarded(|| {
            self.ensure_task_unlinked(id)?;
            self.ensure_task_open(id)?;
            self.ensure_open(project)?;
            Ok(self.ports.tasks.assign_task(id, project)?)
        })
    }
    async fn edit_task_with_base(
        &self,
        id: TaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
        base: Option<&Fields>,
    ) -> Result<TaskEdit<Task>, TaskError> {
        let title = title.trim();
        if title.is_empty() {
            return Ok(TaskEdit::Blank);
        }
        self.guarded(|| {
            self.ensure_task_open(id)?;
            let before = self.ports.tasks.all_tasks()?.into_iter().find(|t| t.id == id);
            if let Some(t) = &before
                && self.is_deleting(t.link.as_ref(), &t.id.to_string())?
            {
                return Ok(TaskEdit::Unknown);
            }
            let (title, description, due) = match &before {
                Some(t) => {
                    let stored =
                        Fields { title: t.title.clone(), description: t.description.clone(), due: t.due };
                    let kept = against_base(
                        base,
                        Fields { title: title.into(), description: description.into(), due },
                        stored,
                    );
                    (kept.title, kept.description, kept.due)
                }
                None => (title.into(), description.into(), due),
            };
            if let Some(link) =
                before.as_ref().filter(|t| t.repeats.is_some() && t.due != due).and_then(|t| t.link.as_ref())
            {
                return Err(TaskError::Repeats(link.connector.clone()));
            }
            let Some(mut task) = self.ports.tasks.edit_task(id, &title, description.trim(), due)? else {
                return Ok(TaskEdit::Unknown);
            };
            if let (Some(link), Some(before)) = (&task.link, &before) {
                let fields = |t: &Task| Fields {
                    title: t.title.clone(),
                    description: t.description.clone(),
                    due: t.due,
                };
                self.record_edit(link, &fields(before), &fields(&task), Author::User)?;
            }
            self.mark_task(&mut task)?;
            Ok(TaskEdit::Edited(task))
        })
    }

    async fn set_task_done(&self, id: TaskId, done: bool) -> Result<Option<Task>, TaskError> {
        self.task_done_by(id, done, Author::User).await
    }

    async fn delete_task(&self, id: TaskId) -> Result<Option<Task>, TaskError> {
        self.delete_task_by(id, Author::User).await
    }

    async fn all_subtasks(&self) -> Result<Vec<Subtask>, StoreError> {
        self.subtasks_marked()
    }

    async fn create_subtask(
        &self,
        task: TaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<SubtaskCreation, TaskError> {
        self.create_subtask_by(task, title, description, due, Author::User).await
    }

    async fn move_subtask(&self, id: SubtaskId, position: usize) -> Result<Option<Vec<Subtask>>, TaskError> {
        self.guarded(|| {
            self.ensure_subtask_open(id)?;
            let Some(moved) = self.ports.tasks.move_subtask(id, position)? else { return Ok(None) };
            // As `all_subtasks`: marked as not sent, in the order the store answered.
            let mut marked = self.subtasks_marked()?;
            marked.retain(|s| moved.iter().any(|m| m.id == s.id));
            marked.sort_by_key(|s| moved.iter().position(|m| m.id == s.id));
            Ok(Some(marked))
        })
    }

    async fn edit_subtask_with_base(
        &self,
        id: SubtaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
        base: Option<&Fields>,
    ) -> Result<TaskEdit<Subtask>, TaskError> {
        let title = title.trim();
        if title.is_empty() {
            return Ok(TaskEdit::Blank);
        }
        self.guarded(|| {
            self.ensure_subtask_open(id)?;
            let before = self.ports.tasks.all_subtasks()?.into_iter().find(|s| s.id == id);
            if let Some(s) = &before
                && self.is_deleting(s.link.as_ref(), &s.id.to_string())?
            {
                return Ok(TaskEdit::Unknown);
            }
            let (title, description, due) = match &before {
                Some(s) => {
                    let stored =
                        Fields { title: s.title.clone(), description: s.description.clone(), due: s.due };
                    let kept = against_base(
                        base,
                        Fields { title: title.into(), description: description.into(), due },
                        stored,
                    );
                    (kept.title, kept.description, kept.due)
                }
                None => (title.into(), description.into(), due),
            };
            if let Some(link) =
                before.as_ref().filter(|s| s.repeats.is_some() && s.due != due).and_then(|s| s.link.as_ref())
            {
                return Err(TaskError::Repeats(link.connector.clone()));
            }
            let Some(mut subtask) = self.ports.tasks.edit_subtask(id, &title, description.trim(), due)?
            else {
                return Ok(TaskEdit::Unknown);
            };
            if let (Some(link), Some(before)) = (&subtask.link, &before) {
                let fields = |s: &Subtask| Fields {
                    title: s.title.clone(),
                    description: s.description.clone(),
                    due: s.due,
                };
                self.record_edit(link, &fields(before), &fields(&subtask), Author::User)?;
            }
            self.mark_subtask(&mut subtask)?;
            Ok(TaskEdit::Edited(subtask))
        })
    }

    async fn set_subtask_done(&self, id: SubtaskId, done: bool) -> Result<Option<Subtask>, TaskError> {
        self.subtask_done_by(id, done, Author::User).await
    }

    async fn delete_subtask(&self, id: SubtaskId) -> Result<Option<Subtask>, TaskError> {
        self.delete_subtask_by(id, Author::User).await
    }

    async fn dismiss_replaced_task(&self, id: TaskId) -> Result<Option<Task>, StoreError> {
        let found = self.ports.tasks.all_tasks()?.into_iter().find(|t| t.id == id);
        let Some(task) = found else { return Ok(None) };
        let Some(link) = &task.link else { return Ok(None) };
        let local =
            Fields { title: task.title.clone(), description: task.description.clone(), due: task.due };
        self.dismiss(link, local)?;
        Ok(self
            .tasks_marked(self.ports.tasks.all_tasks()?.into_iter().filter(|t| t.id == id).collect())?
            .pop())
    }

    async fn dismiss_replaced_subtask(&self, id: SubtaskId) -> Result<Option<Subtask>, StoreError> {
        let found = self.ports.tasks.all_subtasks()?.into_iter().find(|s| s.id == id);
        let Some(subtask) = found else { return Ok(None) };
        let Some(link) = &subtask.link else { return Ok(None) };
        let local = Fields {
            title: subtask.title.clone(),
            description: subtask.description.clone(),
            due: subtask.due,
        };
        self.dismiss(link, local)?;
        let mut subtasks = self.all_subtasks().await?;
        subtasks.retain(|s| s.id == id);
        Ok(subtasks.pop())
    }
}
