//! The Extension for Things 3 (ADR 0090): a full read of all open to-dos and projects through JXA/osascript in one
//! call, four writes (complete, change, create, delete), and no change feed. The read always returns everything. Things
//! has no write key, so each write reads the task first and skips a write already carried out. No credential is needed:
//! Things is a local app. Only macOS has osascript; other platforms answer a clear error on the first call.

use std::sync::Arc;

use async_trait::async_trait;
use pa_application::feature::Media;
use pa_application::port::outbound::{ExtensionDescription, ExtensionError, ExtensionStorage, TaskExtension};
use pa_domain::tasks::{Completion, NewTask, RemoteProject, RemoteTask, TaskChange, TaskChanges};
use things::types::{Project, Status, ToDo};
use things::{Error as ThingsError, NewToDo, Runner, Snapshot, Things, ToDoChange};

/// The icon of the Feature on the Features page: a checkbox glyph.
pub const ICON: Media = Media {
    name: "icon.svg",
    content_type: "image/svg+xml",
    bytes: include_bytes!("../feature/icon.svg"),
    caption: "",
};

/// The id the Extension stores links and settings under, and the name the user reads.
pub fn description() -> ExtensionDescription {
    ExtensionDescription { id: "things".into(), name: "Things 3".into(), no_credential: true, shared: false }
}

/// Synthetic project that holds to-dos with no Things project: Inbox, stray scheduled lists
/// (Today/Upcoming/Anytime/Someday), and areas. Things areas are not surfaced as projects.
pub const INBOX_PROJECT_ID: &str = "things-inbox";
const INBOX_PROJECT_NAME: &str = "Inbox";

const IDMAP_KEY: &str = "idmap";
const IDMAP_MAX: usize = 200;

/// The point returned by every read. Things has no change feed, so every read returns everything and
/// this value is stored but ignored on the next call.
const SYNC_POINT: &str = "all";

pub struct ThingsExtension<R: Runner + Send + Sync + 'static> {
    things: Arc<Things<R>>,
    storage: ExtensionStorage,
}

impl<R: Runner + Send + Sync + 'static> ThingsExtension<R> {
    pub fn new(runner: R, storage: ExtensionStorage) -> Self {
        Self { things: Arc::new(Things::new(runner)), storage }
    }
}

/// A live extension that calls Things 3 on this machine through osascript (macOS only).
pub type LiveThingsExtension = ThingsExtension<things::Osascript>;

impl LiveThingsExtension {
    pub fn live(storage: ExtensionStorage) -> Self {
        Self::new(things::Osascript, storage)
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

/// Reads the key→Things-id map from storage. Missing or malformed → empty.
fn load_idmap(storage: &ExtensionStorage) -> Vec<(String, String)> {
    storage
        .get(IDMAP_KEY)
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str::<Vec<[String; 2]>>(&s).ok())
        .map(|v| v.into_iter().map(|[k, id]| (k, id)).collect())
        .unwrap_or_default()
}

/// Writes the key→Things-id map to storage, pruning to the last `IDMAP_MAX` entries.
fn save_idmap(storage: &ExtensionStorage, mut map: Vec<(String, String)>) {
    if map.len() > IDMAP_MAX {
        map.drain(..map.len() - IDMAP_MAX);
    }
    let arr: Vec<[String; 2]> = map.into_iter().map(|(k, id)| [k, id]).collect();
    if let Ok(json) = serde_json::to_string(&arr) {
        let _ = storage.set(IDMAP_KEY, &json);
    }
}

#[async_trait]
impl<R: Runner + Send + Sync + 'static> TaskExtension for ThingsExtension<R> {
    /// Returns everything every time: Things has no change feed, so `since` is ignored and
    /// `everything` is always true. The returned point is the constant `"all"`.
    ///
    /// Projects: all Things projects (open → not archived, completed/canceled → archived). The
    /// synthetic Inbox project (id `"things-inbox"`) always appears first and holds to-dos with no
    /// Things project (Inbox, Today/Upcoming/Anytime/Someday stray lists, areas). Removed projects
    /// are not reported; with `everything = true` the core removes any project absent from the list.
    ///
    /// To-dos: all open to-dos from each project and project-less ones from stray lists and areas.
    /// Trash and Logbook are excluded. Completion and deletion are found by the core's per-task lookup.
    async fn changes(&self, _since: Option<&str>) -> Result<TaskChanges, ExtensionError> {
        let things = Arc::clone(&self.things);
        let snapshot: Snapshot = tokio::task::spawn_blocking(move || things.open_snapshot())
            .await
            .map_err(|_| ExtensionError("task panicked".into()))?
            .map_err(map_error)?;

        let inbox_project =
            RemoteProject { id: INBOX_PROJECT_ID.into(), name: INBOX_PROJECT_NAME.into(), archived: false };

        let projects: Vec<RemoteProject> =
            std::iter::once(inbox_project).chain(snapshot.projects.iter().map(map_project)).collect();

        let tasks: Vec<RemoteTask> = snapshot.todos.iter().map(map_todo).collect();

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
                Ok(todo) if todo.trashed => Ok(None),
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
                Ok(t) if t.trashed => return Ok(None),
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
                Ok(updated) if updated.trashed => Ok(None),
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
                Ok(t) if t.trashed => return Ok(None),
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
                Ok(updated) if updated.trashed => Ok(None),
                Ok(updated) => Ok(Some(map_todo(&updated))),
                Err(e) if is_not_found(&e) => Ok(None),
                Err(e) => Err(map_error(e)),
            }
        })
        .await
        .map_err(|_| ExtensionError("task panicked".into()))?
    }

    /// Creates a new to-do in Things. Uses a key→Things-id map in `ExtensionStorage` for idempotency:
    /// if the key was used before and the to-do still exists, it is returned without creating another.
    /// After creating, the key→id pair is stored and the map is pruned to the last 200 entries.
    ///
    /// For `task.project_id == INBOX_PROJECT_ID`, the to-do is placed in the Things Inbox (no
    /// project, no area). For any other project id, the to-do is placed in that project. If the
    /// project is not found, returns None as the port requires.
    async fn create(&self, task: &NewTask, key: &str) -> Result<Option<RemoteTask>, ExtensionError> {
        let things = Arc::clone(&self.things);
        let task = task.clone();
        let key = key.to_owned();
        let storage = self.storage.clone();

        tokio::task::spawn_blocking(move || -> Result<Option<RemoteTask>, ExtensionError> {
            let mut idmap = load_idmap(&storage);

            if let Some((_, existing_id)) = idmap.iter().find(|(k, _)| k == &key) {
                let existing_id = existing_id.clone();
                match things.todo(&existing_id) {
                    Ok(t) if !t.trashed => return Ok(Some(map_todo(&t))),
                    Ok(_) | Err(ThingsError::NotFound(_)) => {}
                    Err(e) => return Err(map_error(e)),
                }
                idmap.retain(|(k, _)| k != &key);
                save_idmap(&storage, idmap.clone());
            }

            let project_id_opt =
                if task.project_id == INBOX_PROJECT_ID { None } else { Some(task.project_id.clone()) };

            let new_todo = NewToDo {
                title: task.title.clone(),
                notes: if task.description.is_empty() { None } else { Some(task.description.clone()) },
                deadline: task.due,
                project_id: project_id_opt,
                ..NewToDo::default()
            };

            match things.add_todo(new_todo) {
                Ok(created) => {
                    idmap.push((key, created.id.clone()));
                    save_idmap(&storage, idmap);
                    Ok(Some(map_todo(&created)))
                }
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
