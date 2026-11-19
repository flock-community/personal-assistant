use async_trait::async_trait;
use chrono::NaiveDate;
use pa_domain::connector::{ModelTool, ToolCall, ToolExchange, wrap_connector_content};
use pa_domain::model::{ProjectId, SubtaskId, TaskId};
use pa_domain::tasks::{Author, Link, PendingChange, Project, Subtask, Task};

use std::collections::HashSet;

use super::Ports;
use crate::port::inbound::{
    Linked, SubtaskCreation, TaskAssignment, TaskCreation, TaskEdit, TaskError, Tasks,
};
use crate::port::outbound::{StoreError, in_transaction};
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
}

/// The tools the model calls to see and change the user's Projects and Tasks. Not Connectors: nothing leaves the
/// machine, so they ask for no Approval. A Task or Project is named by its title, in any case.
pub const CREATE_PROJECT_TOOL: &str = "create_project";
pub const CREATE_TASK_TOOL: &str = "create_task";
pub const LIST_TASKS_TOOL: &str = "list_tasks";
pub const EDIT_TASK_TOOL: &str = "edit_task";
pub const MARK_TASK_DONE_TOOL: &str = "mark_task_done";
pub const DELETE_TASK_TOOL: &str = "delete_task";
pub const EDIT_PROJECT_TOOL: &str = "edit_project";
pub const DELETE_PROJECT_TOOL: &str = "delete_project";
pub const ARCHIVE_PROJECT_TOOL: &str = "archive_project";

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

/// What the Connector content the turn holds allows (ADR 0020 amendment, ADR 0048).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskTaint {
    None,
    /// Only listings of Linked Tasks: the task tools work, except the two that delete.
    LinkedListing,
    /// Mail, a search result or other Connector content: no task tool writes.
    Outside,
}

fn capitalized(word: &str) -> String {
    let mut word = word.to_string();
    word[..1].make_ascii_uppercase();
    word
}

/// The Task, Project or Subtask whose title is `wanted` in any case, among those that are not linked first. Err tells the
/// model why there is not exactly one, or that the one there is comes from a Connector and cannot be changed here.
fn one_named<T>(
    items: Vec<T>,
    title: impl Fn(&T) -> &str,
    link: impl Fn(&T) -> Option<&Link>,
    wanted: &str,
    noun: &str,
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
                    name = capitalized(&link.connector)
                )),
                None => Ok(item),
            }
        }
        n if all_linked => {
            let name = link(&found[0]).map(|l| capitalized(&l.connector)).unwrap_or_default();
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

fn task_line(task: &Task) -> String {
    line(&task.title, task.due, task.done)
}

/// A line of the listing: where it comes from, its rule, and whether it waits to be sent.
fn origin_suffix(link: Option<&Link>, repeats: Option<&str>, unsent_to: Option<&str>) -> String {
    let mut suffix = String::new();
    if let Some(rule) = repeats {
        suffix.push_str(&format!(", repeats {rule}"));
    }
    if let Some(link) = link {
        suffix.push_str(&format!(", from {}", link.connector));
    }
    if let Some(connector) = unsent_to {
        suffix.push_str(&format!(", not yet sent to {connector}"));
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

    /// Answers the model's call. While the model reads Connector content other than a listing of Linked Tasks, a write
    /// may come from that content rather than the user, so nothing is written; reading the list is fine. A listing that
    /// holds something linked is Connector content itself (ADR 0048).
    pub async fn answer(&self, call: ToolCall, taint: TaskTaint) -> Result<ToolExchange, StoreError> {
        if call.name == LIST_TASKS_TOOL {
            let archived = serde_json::from_str::<Value>(&call.arguments)
                .is_ok_and(|arguments| arguments.get("archived").and_then(Value::as_bool) == Some(true));
            let (listed, from) = self.listed(archived)?;
            return Ok(match from {
                Some(connector) => ToolExchange {
                    result: wrap_connector_content(&connector, LIST_TASKS_TOOL, &listed),
                    call,
                    connector_content: true,
                },
                None => ToolExchange::told(call, listed),
            });
        }
        let creates = call.name == CREATE_PROJECT_TOOL || call.name == CREATE_TASK_TOOL;
        if taint == TaskTaint::Outside {
            let refused = if creates {
                "Not created: this turn holds outside content. The user can add it in Tasks."
            } else {
                "Not changed: this turn holds outside content. The user can change it in Tasks."
            };
            return Ok(ToolExchange::told(call, refused));
        }
        if taint == TaskTaint::LinkedListing
            && (call.name == DELETE_TASK_TOOL || call.name == DELETE_PROJECT_TOOL)
        {
            return Ok(ToolExchange::told(
                call,
                "Not deleted: this turn holds tasks from Todoist. The user can delete it in Tasks.",
            ));
        }
        let arguments = serde_json::from_str::<Value>(&call.arguments).unwrap_or_default();
        let result = match self.write(&call.name, &arguments).await {
            Ok(result) => result,
            Err(TaskError::Archived) => {
                "Not changed: the project is archived. Bring it back first, when the user asks.".into()
            }
            Err(TaskError::Linked(_)) => {
                let verb = if call.name == CREATE_TASK_TOOL { "created" } else { "changed" };
                format!(
                    "Not {verb}: that is from another service and read-only here. Tell the user to change it there."
                )
            }
            Err(TaskError::Store(failed)) => return Err(failed),
        };
        Ok(ToolExchange::told(call, result))
    }

    async fn write(&self, tool: &str, arguments: &Value) -> Result<String, TaskError> {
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
                    self.create_subtask_named(&argument("subtask_of"), &argument("title"), due.flatten())
                        .await?
                }
                Ok(due) => {
                    self.create_task_named(&argument("title"), &argument("project"), due.flatten()).await?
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
                )
                .await?
            }
            MARK_TASK_DONE_TOOL => match arguments.get("done").and_then(Value::as_bool) {
                Some(done) => self.mark_task_named(&argument("task"), &argument("subtask"), done).await?,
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
    ) -> Result<String, TaskError> {
        let projects = self.ports.tasks.projects()?;
        let found = if project.is_empty() {
            None
        } else {
            let wanted = project.to_lowercase();
            match projects.iter().find(|p| p.title.to_lowercase() == wanted) {
                Some(found) => Some(found),
                None => {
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
        Ok(match self.create_task(found.map(|p| p.id), title, "", due).await? {
            TaskCreation::Created(task) => match found {
                Some(project) => match &project.link {
                    Some(link) => format!(
                        "Added the task {} to {}. It is not yet sent to {}.",
                        task_line(&task),
                        project.title,
                        link.connector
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
    ) -> Result<String, TaskError> {
        let task = match self.task_named(parent)? {
            Ok(task) => task,
            Err(why) => {
                return Ok(why
                    .replacen("Not changed", "Not created", 1)
                    .replace("change it in", "add it in"));
            }
        };
        Ok(match self.create_subtask(task.id, title, "", due).await? {
            SubtaskCreation::Created(subtask) => format!(
                "Added the subtask {} to {}.",
                line(&subtask.title, subtask.due, subtask.done),
                task.title
            ),
            SubtaskCreation::Blank => "Not created: a subtask needs a title.".into(),
            SubtaskCreation::UnknownTask => format!("Not created: the task {parent} is gone."),
        })
    }

    /// The Subtask of `task` whose title is `wanted` in any case. Err tells the model why there is not exactly one.
    fn subtask_named(&self, task: &Task, wanted: &str) -> Result<Result<Subtask, String>, StoreError> {
        let subtasks = self.ports.tasks.all_subtasks()?.into_iter().filter(|s| s.task == task.id).collect();
        Ok(one_named(subtasks, |s| &s.title, |s| s.link.as_ref(), wanted, "subtask"))
    }

    /// The Task of that title; one of an archived Project only when no other Task has it, so the model can be told the
    /// Project is archived.
    fn task_named(&self, title: &str) -> Result<Result<Task, String>, StoreError> {
        let (open, archived) = self.split_tasks()?;
        let wanted = title.to_lowercase();
        let pool = if open.iter().any(|t| t.title.to_lowercase() == wanted) { open } else { archived };
        Ok(one_named(pool, |t| &t.title, |t| t.link.as_ref(), title, "task"))
    }

    fn project_named(&self, title: &str) -> Result<Result<Project, String>, StoreError> {
        Ok(one_named(self.ports.tasks.projects()?, |p| &p.title, |p| p.link.as_ref(), title, "project"))
    }

    async fn edit_task_named(
        &self,
        named: &str,
        subtask: &str,
        title: Option<String>,
        description: Option<String>,
        due: Result<Option<Option<NaiveDate>>, String>,
    ) -> Result<String, TaskError> {
        let task = match self.task_named(named)? {
            Ok(task) => task,
            Err(why) => return Ok(why),
        };
        if !subtask.is_empty() {
            return self.edit_subtask_named(&task, subtask, title, description, due).await;
        }
        let due = match due {
            Ok(due) => due.unwrap_or(task.due),
            Err(malformed) => return Ok(format!("Not changed: {malformed}")),
        };
        let title = title.filter(|t| !t.is_empty()).unwrap_or_else(|| task.title.clone());
        let description = description.unwrap_or_else(|| task.description.clone());
        Ok(match self.edit_task(task.id, &title, &description, due).await? {
            TaskEdit::Edited(edited) => format!("Changed the task to {}.", task_line(&edited)),
            TaskEdit::Unknown => format!("Not changed: the task {named} is gone."),
            TaskEdit::Blank => "Not changed: a task needs a title.".into(),
        })
    }

    async fn edit_subtask_named(
        &self,
        task: &Task,
        named: &str,
        title: Option<String>,
        description: Option<String>,
        due: Result<Option<Option<NaiveDate>>, String>,
    ) -> Result<String, TaskError> {
        let subtask = match self.subtask_named(task, named)? {
            Ok(subtask) => subtask,
            Err(why) => return Ok(why),
        };
        let due = match due {
            Ok(due) => due.unwrap_or(subtask.due),
            Err(malformed) => return Ok(format!("Not changed: {malformed}")),
        };
        let title = title.filter(|t| !t.is_empty()).unwrap_or_else(|| subtask.title.clone());
        let description = description.unwrap_or_else(|| subtask.description.clone());
        Ok(match self.edit_subtask(subtask.id, &title, &description, due).await? {
            TaskEdit::Edited(edited) => {
                format!("Changed the subtask to {}.", line(&edited.title, edited.due, edited.done))
            }
            TaskEdit::Unknown => format!("Not changed: the subtask {named} is gone."),
            TaskEdit::Blank => "Not changed: a subtask needs a title.".into(),
        })
    }

    async fn mark_task_named(&self, named: &str, subtask: &str, done: bool) -> Result<String, TaskError> {
        let task = match self.task_named(named)? {
            Ok(task) => task,
            Err(why) => return Ok(why),
        };
        if !subtask.is_empty() {
            let found = match self.subtask_named(&task, subtask)? {
                Ok(found) => found,
                Err(why) => return Ok(why),
            };
            return Ok(match self.subtask_done_by(found.id, done, Author::Model).await? {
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
        Ok(match self.task_done_by(task.id, done, Author::Model).await? {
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
        let went = self.ports.tasks.all_subtasks()?.iter().filter(|s| s.task == task.id).count();
        Ok(match self.delete_task(task.id).await? {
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

    /// The Tasks of the Projects that are not archived, and those of the ones that are, each in the global rank.
    fn split_tasks(&self) -> Result<(Vec<Task>, Vec<Task>), StoreError> {
        let projects = self.ports.tasks.projects()?;
        Ok(self
            .ports
            .tasks
            .all_tasks()?
            .into_iter()
            .partition(|t| !t.project.is_some_and(|id| projects.iter().any(|p| p.id == id && p.archived))))
    }

    fn ensure_task_unlinked(&self, id: TaskId) -> Result<(), TaskError> {
        match self.ports.tasks.all_tasks()?.iter().find(|t| t.id == id) {
            Some(task) if task.link.is_some() => Err(TaskError::Linked(Linked::Task)),
            _ => Ok(()),
        }
    }

    fn ensure_subtask_unlinked(&self, id: SubtaskId) -> Result<(), TaskError> {
        match self.ports.tasks.all_subtasks()?.iter().find(|s| s.id == id) {
            Some(subtask) if subtask.link.is_some() => Err(TaskError::Linked(Linked::Subtask)),
            _ => Ok(()),
        }
    }

    /// The (connector, id) of every linked item with a change waiting to be sent.
    fn waiting(&self) -> Result<HashSet<(String, String)>, StoreError> {
        Ok(self.ports.sync.pending_changes()?.into_iter().map(|c| (c.connector, c.external_id)).collect())
    }

    fn marked(&self, link: &mut Option<Link>, waiting: &HashSet<(String, String)>) {
        if let Some(link) = link {
            link.pending = waiting.contains(&(link.connector.clone(), link.external_id.clone()));
        }
    }

    fn tasks_marked(&self, mut tasks: Vec<Task>) -> Result<Vec<Task>, StoreError> {
        let waiting = self.waiting()?;
        tasks.iter_mut().for_each(|t| self.marked(&mut t.link, &waiting));
        Ok(tasks)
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
        let waiting = self.ports.sync.pending_changes()?;
        let here = |c: &&PendingChange| c.connector == link.connector && c.external_id == link.external_id;
        let tried = match waiting.iter().find(here) {
            Some(stored) if stored.done == done => return Ok(()),
            Some(stored) => {
                self.ports.sync.remove_change(&stored.key)?;
                if stored.attempts > 0 {
                    Some((stored.key.clone(), stored.done))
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
            done,
            key,
            author,
            made_at: self.ports.clock.now(),
            attempts: 0,
            tried,
        })
    }

    /// Marks a Task done or not done, as `author`. Only the user changes a Linked Task: the change is stored with the
    /// Task's change. A change by the model to a linked item is refused, as before (ADR 0049: the later ticket asks).
    async fn task_done_by(&self, id: TaskId, done: bool, author: Author) -> Result<Option<Task>, TaskError> {
        self.guarded(|| {
            let found = self.ports.tasks.all_tasks()?.into_iter().find(|t| t.id == id);
            if found.as_ref().is_some_and(|t| t.link.is_some()) && author != Author::User {
                return Err(TaskError::Linked(Linked::Task));
            }
            self.ensure_task_open(id)?;
            let linked = found.as_ref().is_some_and(|t| t.link.is_some());
            let open: Vec<Subtask> = if done && linked {
                // Each linked Subtask the cascade completes is a change of its own, stored before its Task's.
                self.ports.tasks.all_subtasks()?.into_iter().filter(|s| s.task == id && !s.done).collect()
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
            self.marked(&mut task.link, &self.waiting()?);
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
            if found.as_ref().is_some_and(|s| s.link.is_some()) && author != Author::User {
                return Err(TaskError::Linked(Linked::Subtask));
            }
            self.ensure_subtask_open(id)?;
            let Some(mut subtask) = self.ports.tasks.set_subtask_done(id, done)? else { return Ok(None) };
            if let (Some(link), Some(before)) = (&subtask.link, &found) {
                self.record_change(link, before.done, done, author)?;
            }
            self.marked(&mut subtask.link, &self.waiting()?);
            Ok(Some(subtask))
        })
    }

    fn ensure_project_unlinked(&self, id: ProjectId) -> Result<(), TaskError> {
        match self.ports.tasks.projects()?.iter().find(|p| p.id == id) {
            Some(project) if project.link.is_some() => Err(TaskError::Linked(Linked::Project)),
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

    /// The listing for the model, and the name of the Connector when it holds anything linked: such a listing is
    /// Connector content (ADR 0048).
    fn listed(&self, archived: bool) -> Result<(String, Option<String>), StoreError> {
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
            .ports
            .tasks
            .all_subtasks()?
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
            return Ok(("No archived projects.".into(), None));
        }
        if projects.is_empty() && tasks.is_empty() {
            return Ok(("No projects and no tasks yet.".into(), None));
        }
        let from = projects
            .iter()
            .find_map(|p| p.link.as_ref())
            .or_else(|| tasks.iter().find_map(|t| t.link.as_ref()))
            .or_else(|| subtasks.iter().find_map(|s| s.link.as_ref()))
            .map(|link| link.connector.clone());
        let task_lines = |listed: &mut String, task: &Task, indent: &str| {
            let unsent = all_projects
                .iter()
                .find(|p| Some(p.id) == task.project)
                .and_then(|p| p.link.as_ref())
                .filter(|_| task.link.is_none())
                .map(|link| link.connector.as_str());
            listed.push_str(&format!(
                "\n{indent}- {}{}",
                task_line(task),
                origin_suffix(task.link.as_ref(), task.repeats.as_deref(), unsent)
            ));
            for subtask in subtasks.iter().filter(|s| s.task == task.id) {
                listed.push_str(&format!(
                    "\n{indent}  - subtask {}{}",
                    line(&subtask.title, subtask.due, subtask.done),
                    origin_suffix(subtask.link.as_ref(), subtask.repeats.as_deref(), None)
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
                listed.push_str(&format!(" (from {})", link.connector));
            }
            for task in tasks.iter().filter(|t| t.project == Some(project.id)) {
                task_lines(&mut listed, task, "  ");
            }
        }
        if archived {
            listed.push_str(&left_out_line(left_out, left_out_from));
            return Ok((listed, from));
        }
        listed.push_str("\nWithout a project:");
        let loose: Vec<&Task> = tasks.iter().filter(|t| t.project.is_none()).collect();
        if loose.is_empty() {
            listed.push_str(" none");
        }
        for task in loose {
            task_lines(&mut listed, task, "");
        }
        listed.push_str(&left_out_line(left_out, left_out_from));
        Ok((listed, from))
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
        self.tasks_marked(self.split_tasks()?.0)
    }

    async fn archived_tasks(&self) -> Result<Vec<Task>, StoreError> {
        self.tasks_marked(self.split_tasks()?.1)
    }

    async fn create_task(
        &self,
        project: Option<ProjectId>,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<TaskCreation, TaskError> {
        let title = title.trim();
        if title.is_empty() {
            return Ok(TaskCreation::Blank);
        }
        let task = Task {
            id: TaskId::mint(),
            project,
            title: title.into(),
            description: description.trim().into(),
            done: false,
            due,
            link: None,
            repeats: None,
        };
        self.guarded(|| {
            self.ensure_open(project)?;
            Ok(if self.ports.tasks.add_task(&task)? {
                TaskCreation::Created(task)
            } else {
                TaskCreation::UnknownProject
            })
        })
    }

    async fn move_task(&self, id: TaskId, position: usize) -> Result<Option<Vec<Task>>, TaskError> {
        self.guarded(|| {
            self.ensure_task_open(id)?;
            // `position` counts the Tasks shown; the store counts every Task, archived ones too, which stay where they are.
            let every: Vec<TaskId> =
                self.ports.tasks.all_tasks()?.iter().map(|t| t.id).filter(|each| *each != id).collect();
            let shown: Vec<TaskId> =
                self.split_tasks()?.0.iter().map(|t| t.id).filter(|each| *each != id).collect();
            let at = shown
                .get(position)
                .and_then(|next| every.iter().position(|each| each == next))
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
    async fn edit_task(
        &self,
        id: TaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<TaskEdit<Task>, TaskError> {
        let title = title.trim();
        if title.is_empty() {
            return Ok(TaskEdit::Blank);
        }
        self.guarded(|| {
            self.ensure_task_unlinked(id)?;
            self.ensure_task_open(id)?;
            Ok(self
                .ports
                .tasks
                .edit_task(id, title, description.trim(), due)?
                .map_or(TaskEdit::Unknown, TaskEdit::Edited))
        })
    }

    async fn set_task_done(&self, id: TaskId, done: bool) -> Result<Option<Task>, TaskError> {
        self.task_done_by(id, done, Author::User).await
    }

    async fn delete_task(&self, id: TaskId) -> Result<Option<Task>, TaskError> {
        self.guarded(|| {
            self.ensure_task_unlinked(id)?;
            self.ensure_task_open(id)?;
            Ok(self.ports.tasks.delete_task(id)?)
        })
    }

    async fn all_subtasks(&self) -> Result<Vec<Subtask>, StoreError> {
        let waiting = self.waiting()?;
        let mut subtasks = self.ports.tasks.all_subtasks()?;
        subtasks.iter_mut().for_each(|s| self.marked(&mut s.link, &waiting));
        Ok(subtasks)
    }

    async fn create_subtask(
        &self,
        task: TaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<SubtaskCreation, TaskError> {
        let title = title.trim();
        if title.is_empty() {
            return Ok(SubtaskCreation::Blank);
        }
        let subtask = Subtask {
            id: SubtaskId::mint(),
            task,
            title: title.into(),
            description: description.trim().into(),
            done: false,
            due,
            link: None,
            repeats: None,
        };
        self.guarded(|| {
            self.ensure_task_unlinked(task)?;
            self.ensure_task_open(task)?;
            Ok(if self.ports.tasks.add_subtask(&subtask)? {
                SubtaskCreation::Created(subtask)
            } else {
                SubtaskCreation::UnknownTask
            })
        })
    }

    async fn move_subtask(&self, id: SubtaskId, position: usize) -> Result<Option<Vec<Subtask>>, TaskError> {
        self.guarded(|| {
            self.ensure_subtask_open(id)?;
            Ok(self.ports.tasks.move_subtask(id, position)?)
        })
    }

    async fn edit_subtask(
        &self,
        id: SubtaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<TaskEdit<Subtask>, TaskError> {
        let title = title.trim();
        if title.is_empty() {
            return Ok(TaskEdit::Blank);
        }
        self.guarded(|| {
            self.ensure_subtask_unlinked(id)?;
            self.ensure_subtask_open(id)?;
            Ok(self
                .ports
                .tasks
                .edit_subtask(id, title, description.trim(), due)?
                .map_or(TaskEdit::Unknown, TaskEdit::Edited))
        })
    }

    async fn set_subtask_done(&self, id: SubtaskId, done: bool) -> Result<Option<Subtask>, TaskError> {
        self.subtask_done_by(id, done, Author::User).await
    }

    async fn delete_subtask(&self, id: SubtaskId) -> Result<Option<Subtask>, TaskError> {
        self.guarded(|| {
            self.ensure_subtask_unlinked(id)?;
            self.ensure_subtask_open(id)?;
            Ok(self.ports.tasks.delete_subtask(id)?)
        })
    }
}
