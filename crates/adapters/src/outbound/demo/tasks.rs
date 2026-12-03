use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use pa_application::port::outbound::{ExtensionError, TaskExtension};
use pa_domain::tasks::{Completion, NewTask, RemoteProject, RemoteTask, Removal, TaskChange, TaskChanges};
use serde::Deserialize;

/// `tasks.json`: the projects and tasks of the demo task manager.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TasksFixture {
    projects: Vec<ProjectEntry>,
    tasks: Vec<TaskEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectEntry {
    id: String,
    name: String,
}

/// One task. `due_in_days` is 0 for today. A task with `repeats` (the rule as text, such as "every week") moves its
/// due day `repeat_days` on when it is completed, and stays open.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskEntry {
    id: String,
    project: String,
    #[serde(default)]
    parent: Option<String>,
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    due_in_days: Option<i64>,
    #[serde(default)]
    repeats: Option<String>,
    #[serde(default)]
    repeat_days: Option<i64>,
}

#[derive(Clone, Debug)]
struct Item {
    task: RemoteTask,
    repeat_days: Option<i64>,
    /// The version at which it last changed.
    changed: u64,
    deleted: bool,
}

#[derive(Debug)]
struct State {
    version: u64,
    projects: Vec<RemoteProject>,
    /// In the order they were added.
    items: Vec<Item>,
    /// The id of the task each create key made, so a retried create makes nothing new.
    created: HashMap<String, String>,
    next_id: u64,
}

/// A task manager over the projects and tasks of `tasks.json`, kept in memory (ADR 0073). The composition root puts it
/// in the place of a shipped task Extension: the user connects it on the Features page and keeps its projects, and
/// tasks created, changed, completed or deleted here reach it through the Sync as they would reach the real one. Its
/// changes hold until the backend stops.
pub struct DemoTasks {
    /// Part of every Sync point, so a point from an earlier start of the backend reads everything again.
    run: String,
    today: NaiveDate,
    state: Mutex<State>,
}

impl DemoTasks {
    pub(super) fn new(fixture: TasksFixture, zone: Tz, now: DateTime<Utc>) -> Result<Self, String> {
        let today = now.with_timezone(&zone).date_naive();
        let projects: Vec<RemoteProject> = fixture
            .projects
            .into_iter()
            .map(|p| RemoteProject { id: p.id, name: p.name, archived: false })
            .collect();
        let mut items: Vec<Item> = Vec::new();
        for entry in fixture.tasks {
            if !projects.iter().any(|p| p.id == entry.project) {
                return Err(format!(
                    "tasks.json: the project {} of {} is not in projects",
                    entry.project, entry.id
                ));
            }
            if let Some(parent) = &entry.parent
                && !items.iter().any(|item| &item.task.id == parent)
            {
                return Err(format!(
                    "tasks.json: the parent {parent} of {} is not a task before it",
                    entry.id
                ));
            }
            if entry.repeats.is_some() != entry.repeat_days.is_some() {
                return Err(format!(
                    "tasks.json: {} needs both repeats and repeat_days, or neither",
                    entry.id
                ));
            }
            items.push(Item {
                task: RemoteTask {
                    id: entry.id,
                    project_id: entry.project,
                    parent: entry.parent,
                    title: entry.title,
                    description: entry.description,
                    done: false,
                    due: entry.due_in_days.map(|days| today + Duration::days(days)),
                    repeats: entry.repeats,
                },
                repeat_days: entry.repeat_days,
                changed: 0,
                deleted: false,
            });
        }
        Ok(Self {
            run: now.timestamp_millis().to_string(),
            today,
            state: Mutex::new(State { version: 0, projects, items, created: HashMap::new(), next_id: 1 }),
        })
    }

    fn point(&self, version: u64) -> String {
        format!("demo-{}-{version}", self.run)
    }

    /// The version a point from this start names; None for any other point.
    fn version_of(&self, point: &str) -> Option<u64> {
        point.strip_prefix("demo-")?.strip_prefix(&self.run)?.strip_prefix('-')?.parse().ok()
    }
}

impl State {
    fn bump(&mut self) -> u64 {
        self.version += 1;
        self.version
    }

    fn live(&mut self, id: &str) -> Option<&mut Item> {
        self.items.iter_mut().find(|item| item.task.id == id && !item.deleted)
    }
}

#[async_trait]
impl TaskExtension for DemoTasks {
    async fn changes(&self, since: Option<&str>) -> Result<TaskChanges, ExtensionError> {
        let state = self.state.lock().expect("not poisoned");
        let next = self.point(state.version);
        Ok(match since.and_then(|point| self.version_of(point)) {
            None => TaskChanges {
                everything: true,
                projects: state.projects.clone(),
                tasks: state
                    .items
                    .iter()
                    .filter(|item| !item.deleted && !item.task.done)
                    .map(|item| item.task.clone())
                    .collect(),
                next,
                ..Default::default()
            },
            Some(version) => {
                let mut changes = TaskChanges { next, ..Default::default() };
                for item in state.items.iter().filter(|item| item.changed > version) {
                    if item.deleted {
                        changes.removed.push((item.task.id.clone(), Removal::Deleted));
                    } else {
                        changes.tasks.push(item.task.clone());
                    }
                }
                changes
            }
        })
    }

    async fn task(&self, id: &str) -> Result<Option<RemoteTask>, ExtensionError> {
        let mut state = self.state.lock().expect("not poisoned");
        Ok(state.live(id).map(|item| item.task.clone()))
    }

    async fn complete(&self, id: &str, done: bool, _key: &str) -> Result<Option<Completion>, ExtensionError> {
        let today = self.today;
        let mut state = self.state.lock().expect("not poisoned");
        let version = state.bump();
        let Some(item) = state.live(id) else { return Ok(None) };
        match (done, item.repeat_days) {
            (true, Some(days)) => {
                let from = item.task.due.unwrap_or(today);
                item.task.due = Some(from + Duration::days(days));
            }
            _ => item.task.done = done,
        }
        item.changed = version;
        Ok(Some(Completion { task: item.task.clone(), next: None }))
    }

    async fn change(
        &self,
        id: &str,
        change: &TaskChange,
        _key: &str,
    ) -> Result<Option<RemoteTask>, ExtensionError> {
        let mut state = self.state.lock().expect("not poisoned");
        let version = state.bump();
        let Some(item) = state.live(id) else { return Ok(None) };
        if let Some(title) = &change.title {
            item.task.title = title.now.trim().to_string();
        }
        if let Some(description) = &change.description {
            item.task.description = description.now.clone();
        }
        // As the contract says: a due day for a task that repeats is left out (ADR 0050).
        if let Some(due) = &change.due
            && item.task.repeats.is_none()
        {
            item.task.due = due.now;
        }
        item.changed = version;
        Ok(Some(item.task.clone()))
    }

    async fn create(&self, task: &NewTask, key: &str) -> Result<Option<RemoteTask>, ExtensionError> {
        let mut state = self.state.lock().expect("not poisoned");
        if let Some(id) = state.created.get(key).cloned() {
            return Ok(state.live(&id).map(|item| item.task.clone()));
        }
        if !state.projects.iter().any(|p| p.id == task.project_id) {
            return Ok(None);
        }
        if let Some(parent) = &task.parent
            && state.live(parent).is_none()
        {
            return Ok(None);
        }
        let id = format!("demo-task-{}", state.next_id);
        state.next_id += 1;
        let version = state.bump();
        let created = RemoteTask {
            id: id.clone(),
            project_id: task.project_id.clone(),
            parent: task.parent.clone(),
            title: task.title.trim().to_string(),
            description: task.description.clone(),
            done: false,
            due: task.due,
            repeats: None,
        };
        state.items.push(Item { task: created.clone(), repeat_days: None, changed: version, deleted: false });
        state.created.insert(key.into(), id);
        Ok(Some(created))
    }

    async fn delete(&self, id: &str, _key: &str) -> Result<(), ExtensionError> {
        let mut state = self.state.lock().expect("not poisoned");
        let version = state.bump();
        // The task and every task below it, as the contract's delete takes the sub-tasks with it (ADR 0049).
        let mut gone = vec![id.to_string()];
        while let Some(next) = state
            .items
            .iter()
            .find(|item| {
                !item.deleted
                    && !gone.contains(&item.task.id)
                    && item.task.parent.as_ref().is_some_and(|parent| gone.contains(parent))
            })
            .map(|item| item.task.id.clone())
        {
            gone.push(next);
        }
        for item in state.items.iter_mut().filter(|item| !item.deleted && gone.contains(&item.task.id)) {
            item.deleted = true;
            item.changed = version;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use pa_domain::tasks::Was;

    fn tasks() -> DemoTasks {
        let fixture: TasksFixture = serde_json::from_value(serde_json::json!({
            "projects": [{ "id": "home", "name": "Home" }],
            "tasks": [
                { "id": "t1", "project": "home", "title": "Book the boiler check", "due_in_days": 1 },
                { "id": "t2", "project": "home", "parent": "t1", "title": "Find the contract" },
                { "id": "t3", "project": "home", "title": "Water the plants", "due_in_days": 0, "repeats": "every week", "repeat_days": 7 }
            ]
        }))
        .unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 3, 12, 0, 0).unwrap();
        DemoTasks::new(fixture, chrono_tz::Europe::Amsterdam, now).unwrap()
    }

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
    }

    #[tokio::test]
    async fn the_first_read_is_everything_and_later_reads_are_the_changes() {
        let tasks = tasks();
        let first = tasks.changes(None).await.unwrap();
        assert!(first.everything);
        assert_eq!(first.projects.len(), 1);
        assert_eq!(first.tasks.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t1", "t2", "t3"]);
        assert_eq!(first.tasks[0].due, Some(day(4)));
        let none = tasks.changes(Some(&first.next)).await.unwrap();
        assert!(!none.everything && none.tasks.is_empty());
        tasks.complete("t1", true, "k1").await.unwrap();
        let after = tasks.changes(Some(&first.next)).await.unwrap();
        assert_eq!(after.tasks.len(), 1);
        assert!(after.tasks[0].done);
        assert!(tasks.changes(Some("demo-0-0")).await.unwrap().everything, "a point of an earlier start");
    }

    #[tokio::test]
    async fn a_task_created_here_is_made_once_per_key() {
        let tasks = tasks();
        let new = NewTask {
            project_id: "home".into(),
            parent: None,
            title: " Call the plumber ".into(),
            description: String::new(),
            due: Some(day(5)),
        };
        let made = tasks.create(&new, "key").await.unwrap().unwrap();
        assert_eq!(made.title, "Call the plumber");
        let again = tasks.create(&new, "key").await.unwrap().unwrap();
        assert_eq!(made.id, again.id);
        let other = NewTask { project_id: "gone".into(), ..new };
        assert_eq!(tasks.create(&other, "other").await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_repeating_task_moves_on_and_stays_open_when_completed() {
        let tasks = tasks();
        let done = tasks.complete("t3", true, "k").await.unwrap().unwrap();
        assert!(!done.task.done);
        assert_eq!(done.task.due, Some(day(10)));
        let change =
            TaskChange { due: Some(Was { was: Some(day(10)), now: Some(day(12)) }), ..Default::default() };
        assert_eq!(tasks.change("t3", &change, "k2").await.unwrap().unwrap().due, Some(day(10)));
    }

    #[tokio::test]
    async fn a_delete_takes_the_sub_tasks_with_it() {
        let tasks = tasks();
        let start = tasks.changes(None).await.unwrap();
        tasks.delete("t1", "k").await.unwrap();
        assert_eq!(tasks.task("t2").await.unwrap(), None);
        let removed = tasks.changes(Some(&start.next)).await.unwrap().removed;
        assert_eq!(removed, [("t1".to_string(), Removal::Deleted), ("t2".to_string(), Removal::Deleted)]);
    }
}
