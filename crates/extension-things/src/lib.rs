//! The Extension for Things 3 (ADR 0084): a full read of all to-dos and projects through JXA/osascript, four writes
//! (complete, change, create, delete), and no change feed. The read always returns everything. Things has no write key,
//! so each write reads the task first and skips a write already carried out. No credential is needed: Things is a local
//! app. Only macOS has osascript; other platforms answer a clear error on the first call.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::Local;
use pa_application::feature::Media;
use pa_application::port::outbound::{ExtensionDescription, ExtensionError, TaskExtension};
use pa_domain::tasks::{Completion, NewTask, RemoteProject, RemoteTask, TaskChange, TaskChanges};
use things::types::{Project, Status, ToDo};
use things::{Error as ThingsError, List, NewToDo, Runner, Things, ToDoChange, TodosFilter};

/// The icon of the Feature on the Features page: a checkbox glyph.
pub const ICON: Media = Media {
    name: "icon.svg",
    content_type: "image/svg+xml",
    bytes: include_bytes!("../feature/icon.svg"),
    caption: "",
};

/// The id the Extension stores links and settings under, and the name the user reads.
pub fn description() -> ExtensionDescription {
    ExtensionDescription { id: "things".into(), name: "Things 3".into() }
}

/// Synthetic project that holds to-dos from the Things Inbox and from areas (to-dos with no project).
/// Things areas are not surfaced as projects; their to-dos join the Inbox project.
pub const INBOX_PROJECT_ID: &str = "things-inbox";
const INBOX_PROJECT_NAME: &str = "Inbox";

/// A marker stored under TOKEN_KEY when the extension is wired up. Things needs no credential; this
/// value makes the Features page show the Connect button without asking the user to enter a token.
pub const CONNECTED_MARKER: &str = "things3";

/// The point returned by every read. Things has no change history, so every read returns everything and
/// this value is stored but ignored on the next call.
const SYNC_POINT: &str = "all";

pub struct ThingsExtension<R: Runner + Send + Sync + 'static> {
    things: Arc<Things<R>>,
}

impl<R: Runner + Send + Sync + 'static> ThingsExtension<R> {
    pub fn new(runner: R) -> Self {
        Self { things: Arc::new(Things::new(runner)) }
    }
}

/// A live extension that calls Things 3 on this machine through osascript (macOS only).
pub type LiveThingsExtension = ThingsExtension<things::Osascript>;

impl LiveThingsExtension {
    pub fn live() -> Self {
        Self::new(things::Osascript)
    }
}

fn map_error(e: ThingsError) -> ExtensionError {
    match e {
        ThingsError::OsascriptMissing => ExtensionError("Things 3 requires macOS".into()),
        ThingsError::ThingsNotRunning => ExtensionError("Things 3 is not running".into()),
        ThingsError::PermissionDenied => ExtensionError("automation permission denied".into()),
        ThingsError::NotFound(_) => ExtensionError("not found".into()),
        ThingsError::Parse(msg) => ExtensionError(format!("unreadable answer: {msg}")),
        ThingsError::Script(msg) | ThingsError::Io(msg) => ExtensionError(format!("script error: {msg}")),
    }
}

fn map_project(p: &Project) -> RemoteProject {
    RemoteProject {
        id: p.id.clone(),
        name: p.title.clone(),
        archived: matches!(p.status, Status::Completed | Status::Canceled),
    }
}

fn map_todo(t: &ToDo) -> RemoteTask {
    let project_id = t.project.as_ref().map(|p| p.id.clone()).unwrap_or_else(|| INBOX_PROJECT_ID.into());
    RemoteTask {
        id: t.id.clone(),
        project_id,
        parent: None,
        title: t.title.clone(),
        description: t.notes.clone(),
        done: matches!(t.status, Status::Completed | Status::Canceled),
        due: t.due_date,
        repeats: None,
    }
}

fn is_not_found(e: &ThingsError) -> bool {
    matches!(e, ThingsError::NotFound(_))
}

fn holds(todo: &ToDo, change: &TaskChange) -> bool {
    change.title.as_ref().is_none_or(|t| todo.title == t.now)
        && change.description.as_ref().is_none_or(|d| todo.notes == d.now)
        && change.due.as_ref().is_none_or(|d| todo.due_date == d.now)
}

#[async_trait]
impl<R: Runner + Send + Sync + 'static> TaskExtension for ThingsExtension<R> {
    /// Returns everything every time: Things has no change feed, so `since` is ignored and
    /// `everything` is always true. The returned point is the constant `"all"`.
    ///
    /// Projects: all Things projects (open → not archived, completed/canceled → archived). The
    /// synthetic Inbox project (id `"things-inbox"`) always appears first and holds to-dos from the
    /// Things Inbox and from areas (to-dos with no project). Removed projects are not reported; with
    /// `everything = true` the core removes any project absent from the returned list.
    ///
    /// To-dos: all open to-dos from each project and from the Inbox, plus recently completed and
    /// canceled to-dos from the Logbook. Checklist items are ignored.
    async fn changes(&self, _since: Option<&str>) -> Result<TaskChanges, ExtensionError> {
        let things = Arc::clone(&self.things);
        let (all_projects, inbox_todos, logbook_todos, project_todos) =
            tokio::task::spawn_blocking(move || -> Result<_, ThingsError> {
                let all_projects = things.projects()?;
                let inbox_todos = things.list(List::Inbox)?;
                let logbook_todos = things.list(List::Logbook)?;
                let mut project_todos: Vec<Vec<ToDo>> = Vec::new();
                for p in &all_projects {
                    project_todos.push(things.todos(TodosFilter::ProjectId(p.id.clone()))?);
                }
                Ok((all_projects, inbox_todos, logbook_todos, project_todos))
            })
            .await
            .map_err(|_| ExtensionError("task panicked".into()))?
            .map_err(map_error)?;

        let inbox_project =
            RemoteProject { id: INBOX_PROJECT_ID.into(), name: INBOX_PROJECT_NAME.into(), archived: false };

        let projects: Vec<RemoteProject> =
            std::iter::once(inbox_project).chain(all_projects.iter().map(map_project)).collect();

        let mut tasks: Vec<RemoteTask> =
            inbox_todos.iter().chain(logbook_todos.iter()).map(map_todo).collect();
        for todos in &project_todos {
            tasks.extend(todos.iter().map(map_todo));
        }

        // Deduplicate tasks that appear in both a project list and the logbook by id.
        let mut seen = std::collections::HashSet::new();
        tasks.retain(|t| seen.insert(t.id.clone()));

        // With everything=true the core removes any linked project absent from this list.
        // We therefore do not populate removed_projects or removed.
        Ok(TaskChanges {
            everything: true,
            projects,
            removed_projects: Vec::new(),
            tasks,
            removed: Vec::new(),
            next: SYNC_POINT.into(),
        })
    }

    /// Looks up one to-do by id. Returns None when Things says it is not found (deleted or in Trash).
    async fn task(&self, id: &str) -> Result<Option<RemoteTask>, ExtensionError> {
        let things = Arc::clone(&self.things);
        let id = id.to_owned();
        tokio::task::spawn_blocking(move || -> Result<Option<RemoteTask>, ExtensionError> {
            match things.todo(&id) {
                Ok(todo) => Ok(Some(map_todo(&todo))),
                Err(e) if is_not_found(&e) => Ok(None),
                Err(e) => Err(map_error(e)),
            }
        })
        .await
        .map_err(|_| ExtensionError("task panicked".into()))?
    }

    /// Completes or reopens a to-do. Things has no idempotency key; the task is read first and the
    /// write is skipped when the to-do is already in the requested state. The `key` argument is
    /// ignored. `next` is always None: Things creates the next occurrence only for recurring to-dos
    /// managed internally, and JXA exposes no recurrence rule.
    async fn complete(&self, id: &str, done: bool, _key: &str) -> Result<Option<Completion>, ExtensionError> {
        let things = Arc::clone(&self.things);
        let id = id.to_owned();
        tokio::task::spawn_blocking(move || -> Result<Option<Completion>, ExtensionError> {
            let todo = match things.todo(&id) {
                Ok(t) => t,
                Err(e) if is_not_found(&e) => return Ok(None),
                Err(e) => return Err(map_error(e)),
            };
            let already_done = matches!(todo.status, Status::Completed | Status::Canceled);
            if already_done != done {
                if done {
                    things.complete(&id).map_err(map_error)?;
                } else {
                    things.reopen(&id).map_err(map_error)?;
                }
            }
            match things.todo(&id) {
                Ok(updated) => Ok(Some(Completion { task: map_todo(&updated), next: None })),
                Err(e) if is_not_found(&e) => Ok(None),
                Err(e) => Err(map_error(e)),
            }
        })
        .await
        .map_err(|_| ExtensionError("task panicked".into()))?
    }

    /// Changes the title, notes and/or deadline of a to-do. Things has no write key; the task is
    /// read first and each field is written only when the current value differs from the new value
    /// (`change.field.now`). A due day that the port passes for a repeating task is accepted; Things
    /// does not expose a recurrence rule so the field cannot be identified here.
    async fn change(
        &self,
        id: &str,
        change: &TaskChange,
        _key: &str,
    ) -> Result<Option<RemoteTask>, ExtensionError> {
        let things = Arc::clone(&self.things);
        let id = id.to_owned();
        let change = change.clone();
        tokio::task::spawn_blocking(move || -> Result<Option<RemoteTask>, ExtensionError> {
            let todo = match things.todo(&id) {
                Ok(t) => t,
                Err(e) if is_not_found(&e) => return Ok(None),
                Err(e) => return Err(map_error(e)),
            };

            if holds(&todo, &change) {
                return Ok(Some(map_todo(&todo)));
            }

            let todo_change = ToDoChange {
                title: change.title.as_ref().filter(|t| todo.title != t.now).map(|t| t.now.clone()),
                notes: change.description.as_ref().filter(|d| todo.notes != d.now).map(|d| d.now.clone()),
                deadline: change.due.as_ref().filter(|d| todo.due_date != d.now).map(|d| d.now),
                ..ToDoChange::default()
            };

            if todo_change.title.is_none() && todo_change.notes.is_none() && todo_change.deadline.is_none() {
                return Ok(Some(map_todo(&todo)));
            }

            things.update_todo(&id, todo_change).map_err(map_error)?;

            match things.todo(&id) {
                Ok(updated) => Ok(Some(map_todo(&updated))),
                Err(e) if is_not_found(&e) => Ok(None),
                Err(e) => Err(map_error(e)),
            }
        })
        .await
        .map_err(|_| ExtensionError("task panicked".into()))?
    }

    /// Creates a new to-do in Things. Things has no idempotency key, so a retry may create a
    /// duplicate. To reduce this risk, the method checks whether a to-do with the same title already
    /// exists in the target project and was created on today's date (date-level precision only;
    /// minute-level detection is not possible through JXA). If one is found, it is returned as the
    /// previously created to-do. This check only prevents same-day duplicates; a retry on a later
    /// date will create a second to-do.
    ///
    /// For `task.project_id == INBOX_PROJECT_ID`, the to-do is placed in the Things Inbox (no
    /// project, no area). For any other project id, the to-do is placed in that project.
    async fn create(&self, task: &NewTask, _key: &str) -> Result<Option<RemoteTask>, ExtensionError> {
        let things = Arc::clone(&self.things);
        let task = task.clone();
        tokio::task::spawn_blocking(move || -> Result<Option<RemoteTask>, ExtensionError> {
            let today = Local::now().date_naive();
            let project_id_opt =
                if task.project_id == INBOX_PROJECT_ID { None } else { Some(task.project_id.clone()) };

            // Duplicate check: look for a same-title to-do in the same project created today.
            let candidates: Vec<things::ToDo> = if let Some(ref pid) = project_id_opt {
                things.todos(TodosFilter::ProjectId(pid.clone())).map_err(map_error)?
            } else {
                things.list(List::Inbox).map_err(map_error)?
            };
            if let Some(existing) = candidates.iter().find(|t| {
                t.title == task.title && t.creation_date == today && matches!(t.status, Status::Open)
            }) {
                return Ok(Some(map_todo(existing)));
            }

            let new_todo = NewToDo {
                title: task.title.clone(),
                notes: if task.description.is_empty() { None } else { Some(task.description.clone()) },
                deadline: task.due,
                project_id: project_id_opt,
                ..NewToDo::default()
            };

            match things.add_todo(new_todo) {
                Ok(created) => Ok(Some(map_todo(&created))),
                Err(e) if is_not_found(&e) => Ok(None),
                Err(e) => Err(map_error(e)),
            }
        })
        .await
        .map_err(|_| ExtensionError("task panicked".into()))?
    }

    /// Moves the to-do to Things Trash. Things Trash is permanent deletion from the app's
    /// perspective. If the to-do is already gone (not found), the delete is considered successful.
    async fn delete(&self, id: &str, _key: &str) -> Result<(), ExtensionError> {
        let things = Arc::clone(&self.things);
        let id = id.to_owned();
        tokio::task::spawn_blocking(move || -> Result<(), ExtensionError> {
            match things.delete(&id) {
                Ok(()) => Ok(()),
                Err(e) if is_not_found(&e) => Ok(()),
                Err(e) => Err(map_error(e)),
            }
        })
        .await
        .map_err(|_| ExtensionError("task panicked".into()))?
    }
}
