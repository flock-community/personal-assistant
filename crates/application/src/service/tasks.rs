use async_trait::async_trait;
use pa_domain::model::{ProjectId, TaskId};
use pa_domain::tasks::{Project, Task};

use super::Ports;
use crate::port::inbound::{TaskCreation, Tasks};
use crate::port::outbound::StoreError;

/// The user's Projects and their Tasks, each in the order of priority the user gives it.
pub struct TaskService {
    ports: Ports,
}

impl TaskService {
    pub fn new(ports: Ports) -> Self {
        Self { ports }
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

    async fn tasks(&self, project: ProjectId) -> Result<Option<Vec<Task>>, StoreError> {
        self.ports.tasks.tasks(project)
    }

    async fn create_task(
        &self,
        project: ProjectId,
        title: &str,
        description: &str,
    ) -> Result<TaskCreation, StoreError> {
        let title = title.trim();
        if title.is_empty() {
            return Ok(TaskCreation::Blank);
        }
        let task =
            Task { id: TaskId::mint(), project, title: title.into(), description: description.trim().into() };
        Ok(if self.ports.tasks.add_task(&task)? {
            TaskCreation::Created(task)
        } else {
            TaskCreation::UnknownProject
        })
    }

    async fn move_task(&self, id: TaskId, position: usize) -> Result<Option<Vec<Task>>, StoreError> {
        match self.ports.tasks.move_task(id, position)? {
            Some(project) => self.ports.tasks.tasks(project),
            None => Ok(None),
        }
    }
}
