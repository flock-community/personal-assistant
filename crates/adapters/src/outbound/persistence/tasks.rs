use chrono::NaiveDate;
use pa_application::port::inbound::TaskAssignment;
use pa_application::port::outbound::{StoreError, TaskStore};
use pa_domain::model::{ProjectId, TaskId};
use pa_domain::tasks::{Project, Task, moved};
use rusqlite::types::Type;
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
        project: row.get::<_, Option<Id>>(1)?.map(project_id),
        title: row.get(2)?,
        description: row.get(3)?,
        done: row.get(4)?,
        due: row
            .get::<_, Option<String>>(5)?
            .map(|day| day.parse::<NaiveDate>())
            .transpose()
            .map_err(|e| rusqlite::Error::FromSqlConversionFailure(5, Type::Text, Box::new(e)))?,
    })
}

fn project_known(c: &Connection, id: ProjectId) -> rusqlite::Result<bool> {
    c.query_row("SELECT 1 FROM projects WHERE id = ?1", [Id(id.0)], |_| Ok(()))
        .optional()
        .map(|row| row.is_some())
}

const SELECT_TASK: &str = "SELECT id, project_id, title, description, done, due FROM tasks";

fn select_tasks(c: &Connection) -> rusqlite::Result<Vec<Task>> {
    c.prepare(&format!("{SELECT_TASK} ORDER BY position"))?.query_map([], to_task)?.collect()
}

fn select_task(c: &Connection, id: TaskId) -> rusqlite::Result<Option<Task>> {
    c.query_row(&format!("{SELECT_TASK} WHERE id = ?1"), [Id(id.0)], to_task).optional()
}

fn select_project(c: &Connection, id: ProjectId) -> rusqlite::Result<Option<Project>> {
    c.query_row("SELECT id, title, description FROM projects WHERE id = ?1", [Id(id.0)], to_project)
        .optional()
}

fn known(c: &Connection, project: Option<ProjectId>) -> rusqlite::Result<bool> {
    project.map_or(Ok(true), |id| project_known(c, id))
}

/// Removes the row and moves the rows after it up one, so the positions stay 0, 1, 2 and so on.
fn remove(c: &Connection, table: &str, id: Uuid) -> rusqlite::Result<()> {
    let position: i64 =
        c.query_row(&format!("SELECT position FROM {table} WHERE id = ?1"), [Id(id)], |r| r.get(0))?;
    c.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [Id(id)])?;
    c.execute(&format!("UPDATE {table} SET position = position - 1 WHERE position > ?1"), [position])?;
    Ok(())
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

    fn edit_project(
        &self,
        id: ProjectId,
        title: &str,
        description: &str,
    ) -> Result<Option<Project>, StoreError> {
        self.atomic(|c| {
            c.execute(
                "UPDATE projects SET title = ?1, description = ?2 WHERE id = ?3",
                params![title, description, Id(id.0)],
            )?;
            select_project(c, id)
        })
    }

    fn delete_project(&self, id: ProjectId) -> Result<Option<Project>, StoreError> {
        self.atomic(|c| {
            let Some(project) = select_project(c, id)? else { return Ok(None) };
            c.execute("UPDATE tasks SET project_id = NULL WHERE project_id = ?1", [Id(id.0)])?;
            remove(c, "projects", id.0)?;
            Ok(Some(project))
        })
    }

    fn all_tasks(&self) -> Result<Vec<Task>, StoreError> {
        self.with(|c| select_tasks(c))
    }

    fn add_task(&self, task: &Task) -> Result<bool, StoreError> {
        self.atomic(|c| {
            if !known(c, task.project)? {
                return Ok(false);
            }
            c.execute(
                "INSERT INTO tasks (id, project_id, title, description, done, due, position)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, coalesce(max(position) + 1, 0) FROM tasks",
                params![
                    Id(task.id.0),
                    task.project.map(|p| Id(p.0)),
                    task.title,
                    task.description,
                    task.done,
                    task.due.map(|day| day.to_string())
                ],
            )?;
            Ok(true)
        })
    }

    fn move_task(&self, id: TaskId, position: usize) -> Result<bool, StoreError> {
        self.atomic(|c| {
            let ids: Vec<Uuid> = select_tasks(c)?.iter().map(|t| t.id.0).collect();
            let Some(order) = moved(&ids, id.0, position) else { return Ok(false) };
            number(c, "UPDATE tasks SET position = ?1 WHERE id = ?2", &order)?;
            Ok(true)
        })
    }

    fn assign_task(&self, id: TaskId, project: Option<ProjectId>) -> Result<TaskAssignment, StoreError> {
        self.atomic(|c| {
            if !known(c, project)? {
                return Ok(TaskAssignment::UnknownProject);
            }
            c.execute(
                "UPDATE tasks SET project_id = ?1 WHERE id = ?2",
                params![project.map(|p| Id(p.0)), Id(id.0)],
            )?;
            Ok(select_task(c, id)?.map_or(TaskAssignment::UnknownTask, TaskAssignment::Assigned))
        })
    }

    fn edit_task(
        &self,
        id: TaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<Option<Task>, StoreError> {
        self.atomic(|c| {
            c.execute(
                "UPDATE tasks SET title = ?1, description = ?2, due = ?3 WHERE id = ?4",
                params![title, description, due.map(|day| day.to_string()), Id(id.0)],
            )?;
            select_task(c, id)
        })
    }

    fn set_task_done(&self, id: TaskId, done: bool) -> Result<Option<Task>, StoreError> {
        self.atomic(|c| {
            c.execute("UPDATE tasks SET done = ?1 WHERE id = ?2", params![done, Id(id.0)])?;
            select_task(c, id)
        })
    }

    fn delete_task(&self, id: TaskId) -> Result<Option<Task>, StoreError> {
        self.atomic(|c| {
            let Some(task) = select_task(c, id)? else { return Ok(None) };
            remove(c, "tasks", id.0)?;
            Ok(Some(task))
        })
    }
}
