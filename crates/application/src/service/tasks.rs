use async_trait::async_trait;
use chrono::NaiveDate;
use pa_domain::connector::{ModelTool, ToolCall, ToolExchange};
use pa_domain::model::{ProjectId, TaskId};
use pa_domain::tasks::{Project, Task};

use super::Ports;
use crate::port::inbound::{TaskAssignment, TaskCreation, TaskEdit, Tasks};
use crate::port::outbound::StoreError;
use serde_json::Value;

/// The user's Projects in their order of priority, and every Task in one global rank across Projects.
pub struct TaskService {
    ports: Ports,
}

impl TaskService {
    pub fn new(ports: Ports) -> Self {
        Self { ports }
    }
}

/// The tools the model calls to see and add to the user's Projects and Tasks. Not Connectors: nothing leaves the
/// machine, so they ask for no Approval.
pub const CREATE_PROJECT_TOOL: &str = "create_project";
pub const CREATE_TASK_TOOL: &str = "create_task";
pub const LIST_TASKS_TOOL: &str = "list_tasks";

impl TaskService {
    pub fn tools() -> Vec<ModelTool> {
        vec![
            ModelTool {
                name: LIST_TASKS_TOOL.into(),
                description: "List the user's projects in order of priority with their tasks in rank order, and the tasks without a project.".into(),
                parameters_schema: r#"{"type":"object","properties":{}}"#.into(),
            },
            ModelTool {
                name: CREATE_PROJECT_TOOL.into(),
                description: "Create a project, only when the user asks for one.".into(),
                parameters_schema: r#"{"type":"object","properties":{"title":{"type":"string","description":"The project's title"}},"required":["title"]}"#.into(),
            },
            ModelTool {
                name: CREATE_TASK_TOOL.into(),
                description: "Add a task to the user's list, only when the user asks for one. It goes last in the rank.".into(),
                parameters_schema: r#"{"type":"object","properties":{"title":{"type":"string","description":"The task's title"},"project":{"type":"string","description":"The title of an existing project to put it in; leave out for no project"}},"required":["title"]}"#.into(),
            },
        ]
    }

    pub fn offers(tool: &str) -> bool {
        [LIST_TASKS_TOOL, CREATE_PROJECT_TOOL, CREATE_TASK_TOOL].contains(&tool)
    }

    /// Answers the model's call. While the model reads Connector content, a write may come from that content rather
    /// than the user, so nothing is written; reading the list is fine.
    pub async fn answer(&self, call: ToolCall, tainted: bool) -> Result<ToolExchange, StoreError> {
        if call.name == LIST_TASKS_TOOL {
            let listed = self.listed()?;
            return Ok(ToolExchange::told(call, listed));
        }
        if tainted {
            return Ok(ToolExchange::told(
                call,
                "Not created: this turn holds outside content. The user can add it in Tasks.",
            ));
        }
        let arguments = serde_json::from_str::<Value>(&call.arguments).unwrap_or_default();
        let argument =
            |key: &str| arguments.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_string();
        let title = argument("title");
        let result = if call.name == CREATE_PROJECT_TOOL {
            let taken =
                self.ports.tasks.projects()?.iter().any(|p| p.title.to_lowercase() == title.to_lowercase());
            if taken {
                return Ok(ToolExchange::told(
                    call,
                    format!("Not created: a project called {title} exists already."),
                ));
            }
            match self.create_project(&title, "").await? {
                Some(project) => format!("Created the project {}.", project.title),
                None => "Not created: a project needs a title.".into(),
            }
        } else {
            self.create_task_named(&title, &argument("project")).await?
        };
        Ok(ToolExchange::told(call, result))
    }

    async fn create_task_named(&self, title: &str, project: &str) -> Result<String, StoreError> {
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
        Ok(match self.create_task(found.map(|p| p.id), title, "", None).await? {
            TaskCreation::Created(task) => match found {
                Some(project) => format!("Added the task {} to {}.", task.title, project.title),
                None => format!("Added the task {} without a project.", task.title),
            },
            TaskCreation::Blank => "Not created: a task needs a title.".into(),
            TaskCreation::UnknownProject => format!("Not created: the project {project} is gone."),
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
                listed.push_str(&format!("\n  - {}", task.title));
            }
        }
        listed.push_str("\nWithout a project:");
        let loose: Vec<&Task> = tasks.iter().filter(|t| t.project.is_none()).collect();
        if loose.is_empty() {
            listed.push_str(" none");
        }
        for task in loose {
            listed.push_str(&format!("\n- {}", task.title));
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
