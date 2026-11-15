use async_trait::async_trait;
use chrono::NaiveDate;
use pa_domain::connector::{ModelTool, ToolCall, ToolExchange};
use pa_domain::model::{ProjectId, TaskId};
use pa_domain::tasks::{Project, Task};

use super::Ports;
use crate::port::inbound::{TaskAssignment, TaskCreation, TaskEdit, Tasks};
use crate::port::outbound::StoreError;
use serde_json::{Value, json};

/// The user's Projects in their order of priority, and every Task in one global rank across Projects.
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

/// The Task or Project whose title is `wanted` in any case. Err tells the model why there is not exactly one.
fn one_named<T>(items: Vec<T>, title: impl Fn(&T) -> &str, wanted: &str, noun: &str) -> Result<T, String> {
    let lower = wanted.to_lowercase();
    let mut found: Vec<T> = items.into_iter().filter(|item| title(item).to_lowercase() == lower).collect();
    match found.len() {
        0 => Err(format!("Not changed: no {noun} is called {wanted}. List the tasks to see the titles.")),
        1 => Ok(found.remove(0)),
        n => Err(format!(
            "Not changed: {n} {noun}s are called {wanted}. The user can change the right one in Tasks."
        )),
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
    let mut line = task.title.clone();
    if let Some(due) = task.due {
        line.push_str(&format!(", due {due}"));
    }
    if task.done {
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
        vec![
            tool(
                LIST_TASKS_TOOL,
                "List the user's projects in order of priority with their tasks in rank order, and the tasks without a project, each with its due day and whether it is done.",
                json!({}),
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
                }),
                &["title"],
            ),
            tool(
                EDIT_TASK_TOOL,
                "Change a task's title, description or due day, only when the user asks. Leave out what stays the same; an empty due removes the due day.",
                json!({ "task": task(), "title": new_title(), "description": new_description(), "due": due() }),
                &["task"],
            ),
            tool(
                MARK_TASK_DONE_TOOL,
                "Mark a task done, or not done to reopen it, only when the user says so. It keeps its rank.",
                json!({ "task": task(), "done": { "type": "boolean", "description": "false reopens the task" } }),
                &["task", "done"],
            ),
            tool(
                DELETE_TASK_TOOL,
                "Delete a task, only when the user asks for it to be deleted. It cannot be undone.",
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
        ]
        .contains(&tool)
    }

    /// Answers the model's call. While the model reads Connector content, a write may come from that content rather
    /// than the user, so nothing is written; reading the list is fine.
    pub async fn answer(&self, call: ToolCall, tainted: bool) -> Result<ToolExchange, StoreError> {
        if call.name == LIST_TASKS_TOOL {
            let listed = self.listed()?;
            return Ok(ToolExchange::told(call, listed));
        }
        let creates = call.name == CREATE_PROJECT_TOOL || call.name == CREATE_TASK_TOOL;
        if tainted {
            let refused = if creates {
                "Not created: this turn holds outside content. The user can add it in Tasks."
            } else {
                "Not changed: this turn holds outside content. The user can change it in Tasks."
            };
            return Ok(ToolExchange::told(call, refused));
        }
        let arguments = serde_json::from_str::<Value>(&call.arguments).unwrap_or_default();
        let text =
            |key: &str| arguments.get(key).and_then(Value::as_str).map(|value| value.trim().to_string());
        let argument = |key: &str| text(key).unwrap_or_default();
        let result = match call.name.as_str() {
            CREATE_PROJECT_TOOL => self.create_project_named(&argument("title")).await?,
            CREATE_TASK_TOOL => match due_argument(&arguments) {
                Ok(due) => {
                    self.create_task_named(&argument("title"), &argument("project"), due.flatten()).await?
                }
                Err(malformed) => format!("Not created: {malformed}"),
            },
            EDIT_TASK_TOOL => {
                let due = due_argument(&arguments);
                self.edit_task_named(&argument("task"), text("title"), text("description"), due).await?
            }
            MARK_TASK_DONE_TOOL => match arguments.get("done").and_then(Value::as_bool) {
                Some(done) => self.mark_task_named(&argument("task"), done).await?,
                None => "Not changed: say done true or false.".into(),
            },
            DELETE_TASK_TOOL => self.delete_task_named(&argument("task")).await?,
            EDIT_PROJECT_TOOL => {
                self.edit_project_named(&argument("project"), text("title"), text("description")).await?
            }
            DELETE_PROJECT_TOOL => self.delete_project_named(&argument("project")).await?,
            _ => "Not changed: there is no such task tool.".into(),
        };
        Ok(ToolExchange::told(call, result))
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
    ) -> Result<String, StoreError> {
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
                Some(project) => format!("Added the task {} to {}.", task_line(&task), project.title),
                None => format!("Added the task {} without a project.", task_line(&task)),
            },
            TaskCreation::Blank => "Not created: a task needs a title.".into(),
            TaskCreation::UnknownProject => format!("Not created: the project {project} is gone."),
        })
    }

    fn task_named(&self, title: &str) -> Result<Result<Task, String>, StoreError> {
        Ok(one_named(self.ports.tasks.all_tasks()?, |t| &t.title, title, "task"))
    }

    fn project_named(&self, title: &str) -> Result<Result<Project, String>, StoreError> {
        Ok(one_named(self.ports.tasks.projects()?, |p| &p.title, title, "project"))
    }

    async fn edit_task_named(
        &self,
        named: &str,
        title: Option<String>,
        description: Option<String>,
        due: Result<Option<Option<NaiveDate>>, String>,
    ) -> Result<String, StoreError> {
        let task = match self.task_named(named)? {
            Ok(task) => task,
            Err(why) => return Ok(why),
        };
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

    async fn mark_task_named(&self, named: &str, done: bool) -> Result<String, StoreError> {
        let task = match self.task_named(named)? {
            Ok(task) => task,
            Err(why) => return Ok(why),
        };
        Ok(match self.set_task_done(task.id, done).await? {
            Some(task) if done => format!("Marked the task {} done.", task.title),
            Some(task) => format!("Reopened the task {}.", task.title),
            None => format!("Not changed: the task {named} is gone."),
        })
    }

    async fn delete_task_named(&self, named: &str) -> Result<String, StoreError> {
        let task = match self.task_named(named)? {
            Ok(task) => task,
            Err(why) => return Ok(why),
        };
        Ok(match self.delete_task(task.id).await? {
            Some(task) => format!("Deleted the task {}.", task.title),
            None => format!("Not changed: the task {named} is gone."),
        })
    }

    async fn edit_project_named(
        &self,
        named: &str,
        title: Option<String>,
        description: Option<String>,
    ) -> Result<String, StoreError> {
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

    async fn delete_project_named(&self, named: &str) -> Result<String, StoreError> {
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

    fn listed(&self) -> Result<String, StoreError> {
        let projects = self.ports.tasks.projects()?;
        let tasks = self.ports.tasks.all_tasks()?;
        if projects.is_empty() && tasks.is_empty() {
            return Ok("No projects and no tasks yet.".into());
        }
        let mut listed = String::from("Projects, most important first:");
        if projects.is_empty() {
            listed.push_str(" none");
        }
        for project in &projects {
            listed.push_str(&format!("\n- {}", project.title));
            for task in tasks.iter().filter(|t| t.project == Some(project.id)) {
                listed.push_str(&format!("\n  - {}", task_line(task)));
            }
        }
        listed.push_str("\nWithout a project:");
        let loose: Vec<&Task> = tasks.iter().filter(|t| t.project.is_none()).collect();
        if loose.is_empty() {
            listed.push_str(" none");
        }
        for task in loose {
            listed.push_str(&format!("\n- {}", task_line(task)));
        }
        Ok(listed)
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
        let project =
            Project { id: ProjectId::mint(), title: title.into(), description: description.trim().into() };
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
    ) -> Result<TaskEdit<Project>, StoreError> {
        let title = title.trim();
        if title.is_empty() {
            return Ok(TaskEdit::Blank);
        }
        Ok(self
            .ports
            .tasks
            .edit_project(id, title, description.trim())?
            .map_or(TaskEdit::Unknown, TaskEdit::Edited))
    }

    async fn delete_project(&self, id: ProjectId) -> Result<Option<Project>, StoreError> {
        self.ports.tasks.delete_project(id)
    }

    async fn all_tasks(&self) -> Result<Vec<Task>, StoreError> {
        self.ports.tasks.all_tasks()
    }

    async fn create_task(
        &self,
        project: Option<ProjectId>,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<TaskCreation, StoreError> {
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
        };
        Ok(if self.ports.tasks.add_task(&task)? {
            TaskCreation::Created(task)
        } else {
            TaskCreation::UnknownProject
        })
    }

    async fn move_task(&self, id: TaskId, position: usize) -> Result<Option<Vec<Task>>, StoreError> {
        if !self.ports.tasks.move_task(id, position)? {
            return Ok(None);
        }
        self.ports.tasks.all_tasks().map(Some)
    }

    async fn assign_task(
        &self,
        id: TaskId,
        project: Option<ProjectId>,
    ) -> Result<TaskAssignment, StoreError> {
        self.ports.tasks.assign_task(id, project)
    }
    async fn edit_task(
        &self,
        id: TaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<TaskEdit<Task>, StoreError> {
        let title = title.trim();
        if title.is_empty() {
            return Ok(TaskEdit::Blank);
        }
        Ok(self
            .ports
            .tasks
            .edit_task(id, title, description.trim(), due)?
            .map_or(TaskEdit::Unknown, TaskEdit::Edited))
    }

    async fn set_task_done(&self, id: TaskId, done: bool) -> Result<Option<Task>, StoreError> {
        self.ports.tasks.set_task_done(id, done)
    }

    async fn delete_task(&self, id: TaskId) -> Result<Option<Task>, StoreError> {
        self.ports.tasks.delete_task(id)
    }
}
