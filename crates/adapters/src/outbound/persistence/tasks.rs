use pa_application::port::outbound::{StoreError, TaskStore};
use pa_domain::model::{ProjectId, TaskId};
use pa_domain::tasks::{Project, Task, moved};
use rusqlite::{Connection, OptionalExtension, Row, params};
use uuid::Uuid;

use super::SqliteStore;
use super::codec::{Id, project_id, task_id};

fn to_project(row: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project { id: project_id(row.get(0)?), title: row.get(1)?, description: row.get(2)? })
}

fn to_task(row: &Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task {
        id: task_id(row.get(0)?),
        project: project_id(row.get(1)?),
        title: row.get(2)?,
        description: row.get(3)?,
    })
}

fn project_known(c: &Connection, id: ProjectId) -> rusqlite::Result<bool> {
    c.query_row("SELECT 1 FROM projects WHERE id = ?1", [Id(id.0)], |_| Ok(()))
        .optional()
        .map(|row| row.is_some())
}

fn select_tasks(c: &Connection, project: ProjectId) -> rusqlite::Result<Vec<Task>> {
    c.prepare("SELECT id, project_id, title, description FROM tasks WHERE project_id = ?1 ORDER BY position")?
        .query_map([Id(project.0)], to_task)?
        .collect()
}

/// Writes positions 0, 1, 2 and so on in the order of `ids`.
fn number(c: &Connection, update: &str, ids: &[Uuid]) -> rusqlite::Result<()> {
    let mut statement = c.prepare(update)?;
    for (position, id) in ids.iter().enumerate() {
        statement.execute(params![position as i64, Id(*id)])?;
    }
    Ok(())
}

impl TaskStore for SqliteStore {
    fn projects(&self) -> Result<Vec<Project>, StoreError> {
        self.with(|c| {
            c.prepare("SELECT id, title, description FROM projects ORDER BY position")?
                .query_map([], to_project)?
                .collect()
        })
    }

    fn add_project(&self, project: &Project) -> Result<(), StoreError> {
        self.atomic(|c| {
            c.execute(
                "INSERT INTO projects (id, title, description, position)
                 SELECT ?1, ?2, ?3, coalesce(max(position) + 1, 0) FROM projects",
                params![Id(project.id.0), project.title, project.description],
            )
        })
        .map(drop)
    }

    fn move_project(&self, id: ProjectId, position: usize) -> Result<bool, StoreError> {
        self.atomic(|c| {
            let ids: Vec<Uuid> = c
                .prepare("SELECT id FROM projects ORDER BY position")?
                .query_map([], |row| row.get::<_, Id>(0).map(|id| id.0))?
                .collect::<rusqlite::Result<_>>()?;
            let Some(order) = moved(&ids, id.0, position) else { return Ok(false) };
            number(c, "UPDATE projects SET position = ?1 WHERE id = ?2", &order)?;
            Ok(true)
        })
    }

    fn tasks(&self, project: ProjectId) -> Result<Option<Vec<Task>>, StoreError> {
        self.atomic(
            |c| if project_known(c, project)? { select_tasks(c, project).map(Some) } else { Ok(None) },
        )
    }

    fn add_task(&self, task: &Task) -> Result<bool, StoreError> {
        self.atomic(|c| {
            if !project_known(c, task.project)? {
                return Ok(false);
            }
            c.execute(
                "INSERT INTO tasks (id, project_id, title, description, position)
                 SELECT ?1, ?2, ?3, ?4, coalesce(max(position) + 1, 0) FROM tasks WHERE project_id = ?2",
                params![Id(task.id.0), Id(task.project.0), task.title, task.description],
            )?;
            Ok(true)
        })
    }

    fn move_task(&self, id: TaskId, position: usize) -> Result<Option<ProjectId>, StoreError> {
        self.atomic(|c| {
            let Some(project) = c
                .query_row("SELECT project_id FROM tasks WHERE id = ?1", [Id(id.0)], |row| {
                    row.get(0).map(project_id)
                })
                .optional()?
            else {
                return Ok(None);
            };
            let ids: Vec<Uuid> = select_tasks(c, project)?.iter().map(|t| t.id.0).collect();
            if let Some(order) = moved(&ids, id.0, position) {
                number(c, "UPDATE tasks SET position = ?1 WHERE id = ?2", &order)?;
            }
            Ok(Some(project))
        })
    }
}
