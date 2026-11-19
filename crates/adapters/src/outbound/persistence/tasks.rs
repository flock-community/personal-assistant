use chrono::NaiveDate;
use pa_application::port::inbound::TaskAssignment;
use pa_application::port::outbound::{StoreError, TaskStore};
use pa_domain::model::{ProjectId, SubtaskId, TaskId};
use pa_domain::tasks::{Link, Notice, Project, Replaced, Subtask, Task, moved};
use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, Row, params};
use uuid::Uuid;

use super::SqliteStore;
use super::codec::{Id, project_id, subtask_id, task_id};

fn to_project(row: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: project_id(row.get(0)?),
        title: row.get(1)?,
        description: row.get(2)?,
        archived: row.get(3)?,
        link: link(row, 4, None, None)?,
    })
}

/// The Link in two columns, `column` and the one after it; `replaced` is the column of the replaced values and `notice`
/// the column of the notice, if any.
fn link(
    row: &Row<'_>,
    column: usize,
    replaced: Option<usize>,
    notice: Option<usize>,
) -> rusqlite::Result<Option<Link>> {
    let connector: Option<String> = row.get(column)?;
    let external_id: Option<String> = row.get(column + 1)?;
    let replaced = match replaced {
        Some(column) => Box::new(replaced_from_json(row.get(column)?)),
        None => Box::default(),
    };
    let notice = match notice {
        Some(column) => row.get::<_, Option<String>>(column)?.and_then(|text| match text.as_str() {
            "delete-failed" => Some(Notice::DeleteFailed),
            "changed-at-connector" => Some(Notice::ChangedAtConnector),
            _ => None,
        }),
        None => None,
    };
    Ok(connector.zip(external_id).map(|(connector, external_id)| Link {
        connector,
        external_id,
        pending: false,
        replaced,
        deleting: false,
        notice,
    }))
}

/// The user's replaced values as stored: a JSON object with the fields that were replaced. A due day cleared by the
/// user is `null`. Text that does not read leaves nothing to show.
pub(super) fn replaced_from_json(text: Option<String>) -> Replaced {
    let Some(serde_json::Value::Object(fields)) = text.and_then(|text| serde_json::from_str(&text).ok())
    else {
        return Replaced::default();
    };
    let text = |key: &str| fields.get(key).and_then(|v| v.as_str()).map(str::to_string);
    Replaced {
        title: text("title"),
        description: text("description"),
        due: fields.get("due").and_then(|v| match v {
            serde_json::Value::Null => Some(None),
            serde_json::Value::String(day) => day.parse().ok().map(Some),
            _ => None,
        }),
    }
}

pub(super) fn replaced_to_json(replaced: &Replaced) -> Option<String> {
    if replaced.is_empty() {
        return None;
    }
    let mut fields = serde_json::Map::new();
    if let Some(title) = &replaced.title {
        fields.insert("title".into(), title.clone().into());
    }
    if let Some(description) = &replaced.description {
        fields.insert("description".into(), description.clone().into());
    }
    if let Some(due) = &replaced.due {
        fields.insert("due".into(), due.map(|day| day.to_string()).into());
    }
    Some(serde_json::Value::Object(fields).to_string())
}

fn due_day(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<NaiveDate>> {
    row.get::<_, Option<String>>(column)?
        .map(|day| day.parse::<NaiveDate>())
        .transpose()
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(column, Type::Text, Box::new(e)))
}

fn to_task(row: &Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task {
        id: task_id(row.get(0)?),
        project: row.get::<_, Option<Id>>(1)?.map(project_id),
        title: row.get(2)?,
        description: row.get(3)?,
        done: row.get(4)?,
        due: due_day(row, 5)?,
        link: link(row, 6, Some(9), Some(10))?,
        repeats: row.get(8)?,
        unsent: false,
    })
}

fn to_subtask(row: &Row<'_>) -> rusqlite::Result<Subtask> {
    Ok(Subtask {
        id: subtask_id(row.get(0)?),
        task: task_id(row.get(1)?),
        title: row.get(2)?,
        description: row.get(3)?,
        done: row.get(4)?,
        due: due_day(row, 5)?,
        link: link(row, 6, Some(9), Some(10))?,
        repeats: row.get(8)?,
        unsent: false,
        below: Vec::new(),
    })
}

const SELECT_SUBTASK: &str = "SELECT id, task_id, title, description, done, due, connector, external_id, repeats, replaced, notice FROM subtasks";

pub(super) fn select_subtask(c: &Connection, id: SubtaskId) -> rusqlite::Result<Option<Subtask>> {
    c.query_row(&format!("{SELECT_SUBTASK} WHERE id = ?1"), [Id(id.0)], to_subtask).optional()
}

fn select_subtasks_of(c: &Connection, task: TaskId) -> rusqlite::Result<Vec<Subtask>> {
    c.prepare(&format!("{SELECT_SUBTASK} WHERE task_id = ?1 ORDER BY position"))?
        .query_map([Id(task.0)], to_subtask)?
        .collect()
}

fn project_known(c: &Connection, id: ProjectId) -> rusqlite::Result<bool> {
    c.query_row("SELECT 1 FROM projects WHERE id = ?1", [Id(id.0)], |_| Ok(()))
        .optional()
        .map(|row| row.is_some())
}

const SELECT_TASK: &str = "SELECT id, project_id, title, description, done, due, connector, external_id, repeats, replaced, notice FROM tasks";

const SELECT_PROJECT: &str = "SELECT id, title, description, archived, connector, external_id FROM projects";

fn select_tasks(c: &Connection) -> rusqlite::Result<Vec<Task>> {
    c.prepare(&format!("{SELECT_TASK} ORDER BY position"))?.query_map([], to_task)?.collect()
}

fn select_task(c: &Connection, id: TaskId) -> rusqlite::Result<Option<Task>> {
    c.query_row(&format!("{SELECT_TASK} WHERE id = ?1"), [Id(id.0)], to_task).optional()
}

fn select_project(c: &Connection, id: ProjectId) -> rusqlite::Result<Option<Project>> {
    c.query_row(&format!("{SELECT_PROJECT} WHERE id = ?1"), [Id(id.0)], to_project).optional()
}

fn known(c: &Connection, project: Option<ProjectId>) -> rusqlite::Result<bool> {
    project.map_or(Ok(true), |id| project_known(c, id))
}

/// Removes the row and moves the rows after it up one, so the positions stay 0, 1, 2 and so on.
pub(super) fn remove(c: &Connection, table: &str, id: Uuid) -> rusqlite::Result<()> {
    let position: i64 =
        c.query_row(&format!("SELECT position FROM {table} WHERE id = ?1"), [Id(id)], |r| r.get(0))?;
    c.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [Id(id)])?;
    c.execute(&format!("UPDATE {table} SET position = position - 1 WHERE position > ?1"), [position])?;
    Ok(())
}

/// Removes the Subtask and moves the ones after it in its Task up one.
pub(super) fn remove_subtask(c: &Connection, subtask: &Subtask) -> rusqlite::Result<()> {
    let position: i64 =
        c.query_row("SELECT position FROM subtasks WHERE id = ?1", [Id(subtask.id.0)], |r| r.get(0))?;
    c.execute("DELETE FROM subtasks WHERE id = ?1", [Id(subtask.id.0)])?;
    c.execute(
        "UPDATE subtasks SET position = position - 1 WHERE task_id = ?1 AND position > ?2",
        params![Id(subtask.task.0), position],
    )?;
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
            c.prepare(&format!("{SELECT_PROJECT} ORDER BY position"))?.query_map([], to_project)?.collect()
        })
    }

    fn add_project(&self, project: &Project) -> Result<(), StoreError> {
        self.atomic(|c| {
            c.execute(
                "INSERT INTO projects (id, title, description, archived, position)
                 SELECT ?1, ?2, ?3, ?4, coalesce(max(position) + 1, 0) FROM projects",
                params![Id(project.id.0), project.title, project.description, project.archived],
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

    fn set_project_archived(&self, id: ProjectId, archived: bool) -> Result<Option<Project>, StoreError> {
        self.atomic(|c| {
            c.execute("UPDATE projects SET archived = ?1 WHERE id = ?2", params![archived, Id(id.0)])?;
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
                "UPDATE tasks SET title = ?1, description = ?2, due = ?3, replaced = NULL, notice = NULL WHERE id = ?4",
                params![title, description, due.map(|day| day.to_string()), Id(id.0)],
            )?;
            select_task(c, id)
        })
    }

    fn set_task_done(&self, id: TaskId, done: bool) -> Result<Option<Task>, StoreError> {
        self.atomic(|c| {
            c.execute("UPDATE tasks SET done = ?1 WHERE id = ?2", params![done, Id(id.0)])?;
            if done {
                c.execute("UPDATE subtasks SET done = 1 WHERE task_id = ?1", [Id(id.0)])?;
            }
            select_task(c, id)
        })
    }

    fn delete_task(&self, id: TaskId) -> Result<Option<Task>, StoreError> {
        self.atomic(|c| {
            let Some(task) = select_task(c, id)? else { return Ok(None) };
            c.execute("DELETE FROM subtasks WHERE task_id = ?1", [Id(id.0)])?;
            remove(c, "tasks", id.0)?;
            Ok(Some(task))
        })
    }

    fn all_subtasks(&self) -> Result<Vec<Subtask>, StoreError> {
        self.with(|c| {
            c.prepare(&format!("{SELECT_SUBTASK} ORDER BY task_id, position"))?
                .query_map([], to_subtask)?
                .collect()
        })
    }

    fn add_subtask(&self, subtask: &Subtask) -> Result<bool, StoreError> {
        self.atomic(|c| {
            if select_task(c, subtask.task)?.is_none() {
                return Ok(false);
            }
            c.execute(
                "INSERT INTO subtasks (id, task_id, title, description, done, due, position)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, coalesce(max(position) + 1, 0) FROM subtasks WHERE task_id = ?2",
                params![
                    Id(subtask.id.0),
                    Id(subtask.task.0),
                    subtask.title,
                    subtask.description,
                    subtask.done,
                    subtask.due.map(|day| day.to_string())
                ],
            )?;
            Ok(true)
        })
    }

    fn move_subtask(&self, id: SubtaskId, position: usize) -> Result<Option<Vec<Subtask>>, StoreError> {
        self.atomic(|c| {
            let Some(subtask) = select_subtask(c, id)? else { return Ok(None) };
            let ids: Vec<Uuid> = select_subtasks_of(c, subtask.task)?.iter().map(|s| s.id.0).collect();
            let Some(order) = moved(&ids, id.0, position) else { return Ok(None) };
            number(c, "UPDATE subtasks SET position = ?1 WHERE id = ?2", &order)?;
            select_subtasks_of(c, subtask.task).map(Some)
        })
    }

    fn edit_subtask(
        &self,
        id: SubtaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<Option<Subtask>, StoreError> {
        self.atomic(|c| {
            c.execute(
                "UPDATE subtasks SET title = ?1, description = ?2, due = ?3, replaced = NULL, notice = NULL WHERE id = ?4",
                params![title, description, due.map(|day| day.to_string()), Id(id.0)],
            )?;
            select_subtask(c, id)
        })
    }

    fn set_subtask_done(&self, id: SubtaskId, done: bool) -> Result<Option<Subtask>, StoreError> {
        self.atomic(|c| {
            c.execute("UPDATE subtasks SET done = ?1 WHERE id = ?2", params![done, Id(id.0)])?;
            select_subtask(c, id)
        })
    }

    fn delete_subtask(&self, id: SubtaskId) -> Result<Option<Subtask>, StoreError> {
        self.atomic(|c| {
            let Some(subtask) = select_subtask(c, id)? else { return Ok(None) };
            remove_subtask(c, &subtask)?;
            Ok(Some(subtask))
        })
    }
}
