use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use pa_domain::model::{ProjectId, TaskId};
use pa_domain::tasks::{Kept, RemoteTask, Removal, TaskChanges};

use super::{Ports, kind};
use crate::port::outbound::{
    Clock, ExtensionError, StoreError, SyncStore, TaskExtension, Transactions, in_transaction,
};

/// The most Tasks one Sync deletes (ADR 0047). The rest wait for the next Sync.
pub const MAX_DELETES_PER_SYNC: usize = 50;

/// How many parents the walk up from a sub-task takes before it gives up and keeps the task as a Task.
const MAX_PARENT_WALK: usize = 10;

/// What the last Sync did, for the settings page. Kept in memory, not stored.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncStatus {
    pub synced_at: Option<DateTime<Utc>>,
    /// Fixed text, such as "Todoist did not answer." Never text from the Connector.
    pub problem: Option<String>,
    /// Deletes that the Connector named and this Sync left for the next one.
    pub deletes_waiting: usize,
}

/// The Sync (ADR 0047): a background pass, outside any Session and outside a Round, that reads the changes at a
/// Connector through its Extension and applies them to the local Projects and Tasks. This phase reads only.
pub struct SyncService {
    extension: Option<Arc<dyn TaskExtension>>,
    store: Arc<dyn SyncStore>,
    transactions: Arc<dyn Transactions>,
    clock: Arc<dyn Clock>,
    running: tokio::sync::Mutex<()>,
    last_run: std::sync::Mutex<Option<DateTime<Utc>>>,
    status: std::sync::Mutex<SyncStatus>,
}

/// Why a Sync changed nothing: the fixed text for the settings page, and the cause for the log.
struct Failure {
    problem: String,
    cause: String,
}

impl Failure {
    fn read(connector: &str, cause: &ExtensionError) -> Self {
        let mut name = connector.to_string();
        name[..1].make_ascii_uppercase();
        Self { problem: format!("{name} did not answer."), cause: kind(cause) }
    }

    fn store(cause: &StoreError) -> Self {
        Self { problem: "The changes could not be stored.".into(), cause: kind(cause) }
    }
}

impl SyncService {
    pub fn new(ports: &Ports) -> Self {
        Self {
            extension: ports.task_extension.clone(),
            store: ports.sync.clone(),
            transactions: ports.transactions.clone(),
            clock: ports.clock.clone(),
            running: tokio::sync::Mutex::new(()),
            last_run: std::sync::Mutex::new(None),
            status: std::sync::Mutex::new(SyncStatus::default()),
        }
    }

    /// Waits for the Sync under way and keeps the next from starting while the guard lives (ADR 0041).
    pub async fn hold(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.running.lock().await
    }

    pub fn status(&self) -> SyncStatus {
        self.status.lock().expect("status lock").clone()
    }

    /// One Sync. Does nothing with no Extension (no token) or while not connected. A failed read is logged by kind and
    /// changes nothing.
    pub async fn run(&self) {
        let Some(extension) = &self.extension else { return };
        let _running = self.hold().await;
        match self.sync(extension.as_ref()).await {
            Ok(None) => {}
            Ok(Some(waiting)) => {
                *self.status.lock().expect("status lock") =
                    SyncStatus { synced_at: Some(self.clock.now()), problem: None, deletes_waiting: waiting };
            }
            Err(failure) => {
                tracing::warn!(error = failure.cause, "a Sync failed");
                self.status.lock().expect("status lock").problem = Some(failure.problem);
            }
        }
    }

    /// Runs a Sync when the Extension's interval has passed since the last one. The background loop calls this.
    pub async fn run_if_due(&self) {
        let Some(extension) = &self.extension else { return };
        let Ok(settings) = self.store.extension_settings(extension.connector()) else { return };
        let due = self.last_run.lock().expect("last run lock").is_none_or(|last| {
            self.clock.now() - last >= chrono::Duration::minutes(i64::from(settings.interval_minutes))
        });
        if due {
            self.run().await;
        }
    }

    /// A notice from the Extension that something changed at the Connector starts a Sync (ADR 0047). Todoist sends
    /// none to a loopback backend, so only the interval starts one for it.
    pub async fn notice(&self) {
        self.run().await;
    }

    /// None when not connected; else how many named deletes were left for the next Sync.
    async fn sync(&self, extension: &dyn TaskExtension) -> Result<Option<usize>, Failure> {
        let connector = extension.connector();
        let stored = Failure::store;
        let settings = self.store.extension_settings(connector).map_err(|e| stored(&e))?;
        if settings.connected_at.is_none() {
            return Ok(None);
        }
        *self.last_run.lock().expect("last run lock") = Some(self.clock.now());
        let since = self.store.sync_point(connector).map_err(|e| stored(&e))?;
        let mut changes =
            extension.changes(since.as_deref()).await.map_err(|e| Failure::read(connector, &e))?;
        let linked = self.store.linked(connector).map_err(|e| stored(&e))?;
        let local_projects = self.store.linked_projects(connector).map_err(|e| stored(&e))?;
        // Archived as the Sync leaves them: an archived Project names none of its tasks, so none is asked for.
        let mut archived: HashSet<&str> =
            local_projects.iter().filter(|p| p.archived).map(|p| p.external_id.as_str()).collect();
        let mut unarchived = false;
        for project in &changes.projects {
            if project.archived {
                archived.insert(&project.id);
            } else {
                unarchived |= archived.remove(project.id.as_str());
            }
        }

        // A task is deleted only when the Connector says it is gone: a named delete, or no such task for that one
        // request. Absence from a read of everything is not that, so each such task is asked for.
        let delivered: HashSet<&str> = changes.tasks.iter().map(|t| t.id.as_str()).collect();
        let mut ask: Vec<String> = changes
            .removed
            .iter()
            .filter(|(_, why)| *why == Removal::Unknown)
            .map(|(id, _)| id.clone())
            .collect();
        if changes.everything {
            ask.extend(
                linked
                    .iter()
                    .filter(|item| !item.done && !delivered.contains(item.external_id.as_str()))
                    .filter(|item| {
                        item.project.as_deref().is_some_and(|project| {
                            settings.kept.holds(project) && !archived.contains(project)
                        })
                    })
                    .map(|item| item.external_id.clone()),
            );
        }
        ask.truncate(MAX_DELETES_PER_SYNC);
        for id in ask {
            match extension.task(&id).await {
                Ok(Some(task)) => changes.tasks.push(task),
                Ok(None) => changes.removed.push((id, Removal::Deleted)),
                Err(error) => tracing::debug!(error = kind(&error), "one task could not be asked for"),
            }
        }

        let index = self.with_ancestors(extension, &settings.kept, &mut changes).await?;
        let known: HashSet<&str> = linked.iter().map(|item| item.external_id.as_str()).collect();
        let waiting = in_transaction(self.transactions.as_ref(), || {
            self.apply(connector, &settings.kept, &changes, &index, &known, unarchived)
        })
        .map_err(|e| stored(&e))?;
        Ok(Some(waiting))
    }

    /// Writes one read in the caller's transaction. Returns how many named deletes it left for the next Sync.
    fn apply(
        &self,
        connector: &str,
        kept: &Kept,
        changes: &TaskChanges,
        index: &HashMap<String, RemoteTask>,
        known: &HashSet<&str>,
        unarchived: bool,
    ) -> Result<usize, StoreError> {
        for project in &changes.projects {
            self.store.put_connector_project(connector, project)?;
        }
        for id in &changes.removed_projects {
            self.store.drop_connector_project(connector, id)?;
        }
        for project in changes.projects.iter().filter(|p| kept.holds(&p.id)) {
            self.store.put_linked_project(connector, project)?;
        }
        let local: HashMap<String, ProjectId> = self
            .store
            .linked_projects(connector)?
            .into_iter()
            .map(|project| (project.external_id, project.id))
            .collect();
        let delivered = changes.tasks.iter().filter(|t| kept.holds(&t.project_id));
        let (children, roots): (Vec<&RemoteTask>, Vec<&RemoteTask>) =
            delivered.partition(|t| t.parent.is_some());
        for task in roots {
            self.put_task(connector, &local, task)?;
        }
        // A sub-task goes under the top-level Task, which exists by now. Direct sub-tasks come before deeper ones.
        let mut subtasks = Vec::new();
        for task in children {
            match self.top_of(connector, index, task)? {
                Some(top) => subtasks.push((top, task)),
                None => self.put_task(connector, &local, task)?,
            }
        }
        subtasks.sort_by_key(|((_, depth), _)| *depth);
        for ((parent, _), task) in subtasks {
            self.store.put_linked_subtask(connector, parent, task)?;
        }
        let (mut deleted, mut waiting) = (0, 0);
        for (id, why) in &changes.removed {
            match why {
                Removal::Completed => {
                    self.store.complete_linked(connector, id)?;
                }
                Removal::Deleted if deleted < MAX_DELETES_PER_SYNC => {
                    if self.store.delete_linked(connector, id)? {
                        deleted += 1;
                    }
                }
                Removal::Deleted if known.contains(id.as_str()) => waiting += 1,
                Removal::Deleted | Removal::Unknown => {}
            }
        }
        for id in &changes.removed_projects {
            self.store.delete_linked_project(connector, id)?;
        }
        if unarchived {
            // Whether un-archiving names the tasks is not known, so the next Sync reads everything.
            self.store.clear_sync_point(connector)?;
        } else if waiting == 0 {
            self.store.save_sync_point(connector, &changes.next)?;
        }
        Ok(waiting)
    }

    fn put_task(
        &self,
        connector: &str,
        local: &HashMap<String, ProjectId>,
        task: &RemoteTask,
    ) -> Result<(), StoreError> {
        if let Some(project) = local.get(&task.project_id) {
            self.store.put_linked_task(connector, *project, task)?;
        }
        Ok(())
    }

    /// The Task a sub-task goes under and how many parents up it is: the top-level task in this read or the local one.
    fn top_of(
        &self,
        connector: &str,
        index: &HashMap<String, RemoteTask>,
        task: &RemoteTask,
    ) -> Result<Option<(TaskId, usize)>, StoreError> {
        let Some(mut parent) = task.parent.as_deref() else { return Ok(None) };
        for depth in 1..=MAX_PARENT_WALK {
            match index.get(parent).and_then(|p| p.parent.as_deref()) {
                Some(next) => parent = next,
                None => {
                    return Ok(self.store.top_level_of(connector, parent)?.map(|top| (top, depth)));
                }
            }
        }
        Ok(None)
    }

    /// Every task of the read by id, and each ancestor of a delivered sub-task that is neither in the read nor local,
    /// asked for by id and added to the read. A parent the Connector no longer has leaves the sub-task a Task. An
    /// answer that fails fails the Sync.
    async fn with_ancestors(
        &self,
        extension: &dyn TaskExtension,
        kept: &Kept,
        changes: &mut TaskChanges,
    ) -> Result<HashMap<String, RemoteTask>, Failure> {
        let connector = extension.connector();
        let mut index: HashMap<String, RemoteTask> =
            changes.tasks.iter().map(|t| (t.id.clone(), t.clone())).collect();
        let sub_tasks: Vec<RemoteTask> = changes
            .tasks
            .iter()
            .filter(|t| t.parent.is_some() && kept.holds(&t.project_id))
            .cloned()
            .collect();
        for task in sub_tasks {
            let mut parent = task.parent.expect("a sub-task has a parent");
            for _ in 0..MAX_PARENT_WALK {
                if let Some(known) = index.get(&parent) {
                    match &known.parent {
                        Some(next) => parent = next.clone(),
                        None => break,
                    }
                    continue;
                }
                if self.store.top_level_of(connector, &parent).map_err(|e| Failure::store(&e))?.is_some() {
                    break;
                }
                match extension.task(&parent).await.map_err(|e| Failure::read(connector, &e))? {
                    Some(found) => {
                        index.insert(found.id.clone(), found.clone());
                        changes.tasks.push(found);
                    }
                    None => break,
                }
            }
        }
        Ok(index)
    }
}
