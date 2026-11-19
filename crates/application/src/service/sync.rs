use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use pa_domain::model::{ProjectId, TaskId};
use pa_domain::tasks::{ExtensionSettings, Kept, RemoteTask, Removal, TaskChanges, Unkept};

use super::{Ports, kind};
use crate::port::inbound::{SyncChange, SyncStatus, SyncView, TaskSync};
use crate::port::outbound::{
    Clock, ExtensionError, StoreError, SyncStore, TaskExtension, Transactions, in_transaction,
};

/// The most Tasks one Sync deletes (ADR 0045). The rest wait for the next Sync.
pub const MAX_DELETES_PER_SYNC: usize = 50;

/// How many parents the walk up from a sub-task takes before it gives up and keeps the task as a Task.
const MAX_PARENT_WALK: usize = 10;

/// What a Sync does with the point of the last read once it has applied a read.
#[derive(Clone, Copy)]
enum Point {
    /// Save the point of this read.
    Advance,
    /// Leave the old one, so the next Sync reads the same changes again (replay is harmless).
    Keep,
    /// Remove it, so the next Sync is a read of everything.
    Clear,
}

/// The Sync (ADR 0045): a background pass, outside any Session and outside a Round, that reads the changes at a
/// Connector through its Extension and applies them to the local Projects and Tasks. This phase reads only.
pub struct SyncService {
    extension: Option<Arc<dyn TaskExtension>>,
    store: Arc<dyn SyncStore>,
    transactions: Arc<dyn Transactions>,
    clock: Arc<dyn Clock>,
    running: tokio::sync::Mutex<()>,
    last_run: std::sync::Mutex<Option<DateTime<Utc>>>,
    status: std::sync::Mutex<SyncStatus>,
    /// Every id asked for one by one since the set was last cleared, so the ones not in it are asked first. Cleared
    /// once every current candidate is in it.
    asked_last: std::sync::Mutex<HashSet<String>>,
    /// Woken by `notice`; the background loop runs the Sync, so a request never waits on the Connector.
    wake: tokio::sync::Notify,
    /// A Sync is requested and has not started.
    requested: AtomicBool,
    /// A Sync is under way.
    in_progress: AtomicBool,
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
        // The Extension answers 401 or 403 when the Connector refuses the token.
        let problem = if matches!(cause.0.as_str(), "status 401" | "status 403") {
            format!("{name} refused the token.")
        } else {
            format!("{name} did not answer.")
        };
        Self { problem, cause: kind(cause) }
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
            asked_last: std::sync::Mutex::new(HashSet::new()),
            wake: tokio::sync::Notify::new(),
            requested: AtomicBool::new(false),
            in_progress: AtomicBool::new(false),
        }
    }

    /// Waits for the Sync under way and keeps the next from starting while the guard lives (ADR 0041).
    pub async fn hold(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.running.lock().await
    }

    pub fn status(&self) -> SyncStatus {
        let mut status = self.status.lock().expect("status lock").clone();
        status.running = self.requested.load(Ordering::SeqCst) || self.in_progress.load(Ordering::SeqCst);
        status
    }

    /// Completes when `notice` was called since the last wait.
    pub async fn woken(&self) {
        self.wake.notified().await;
    }

    /// One Sync. Does nothing with no Extension (no token) or while not connected. A failed read is logged by kind and
    /// changes nothing.
    pub async fn run(&self) {
        let Some(extension) = &self.extension else { return };
        let _running = self.hold().await;
        // In progress is set before the request is taken, so `running` never drops between the two.
        self.in_progress.store(true, Ordering::SeqCst);
        self.requested.store(false, Ordering::SeqCst);
        let outcome = self.sync(extension.as_ref()).await;
        self.in_progress.store(false, Ordering::SeqCst);
        match outcome {
            Ok(None) => {}
            Ok(Some(waiting)) => {
                *self.status.lock().expect("status lock") = SyncStatus {
                    synced_at: Some(self.clock.now()),
                    deletes_waiting: waiting,
                    ..SyncStatus::default()
                };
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

    /// A notice from the Extension that something changed at the Connector requests a Sync (ADR 0045). Todoist sends
    /// none to a loopback backend, so only the interval and the user's requests make one. Returns at once: the loop
    /// that waits on `woken` runs the Sync.
    pub fn notice(&self) {
        if self.extension.is_some() {
            self.request();
        }
    }

    fn request(&self) {
        self.requested.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }

    /// None when not connected or when the settings changed during the read; else how many named deletes were left for
    /// the next Sync.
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
        // What is left over is asked after the next read of everything, so the point is cleared (see `apply`).
        let overflow = ask.len() > MAX_DELETES_PER_SYNC;
        // Ids not asked since the set was cleared go first, so ids that keep answering an error cannot keep the others
        // from being asked, however many they are.
        {
            let mut asked = self.asked_last.lock().expect("asked lock");
            ask.sort_by_key(|id| asked.contains(id));
            let candidates = std::mem::take(&mut ask);
            ask = candidates.iter().take(MAX_DELETES_PER_SYNC).cloned().collect();
            asked.extend(ask.iter().cloned());
            if candidates.iter().all(|id| asked.contains(id)) {
                asked.clear();
            }
        }
        for id in ask {
            match extension.task(&id).await {
                Ok(Some(task)) => changes.tasks.push(task),
                Ok(None) => changes.removed.push((id, Removal::Deleted)),
                Err(error) => tracing::debug!(error = kind(&error), "one task could not be asked for"),
            }
        }

        let (index, skipped) = self.with_ancestors(extension, &settings.kept, &mut changes).await?;
        changes.tasks.retain(|task| !skipped.contains(&task.id));
        let known: HashSet<&str> = linked.iter().map(|item| item.external_id.as_str()).collect();
        let point = if unarchived || overflow {
            Point::Clear
        } else if skipped.is_empty() {
            Point::Advance
        } else {
            Point::Keep
        };
        let waiting = in_transaction(self.transactions.as_ref(), || {
            // The user saved other settings or disconnected during the read: this read was made for the old ones.
            if self.store.extension_settings(connector)? != settings {
                return Ok(None);
            }
            self.apply(connector, &settings.kept, &changes, &index, &known, point).map(Some)
        })
        .map_err(|e| stored(&e))?;
        if waiting.is_none() {
            self.request();
        }
        Ok(waiting)
    }

    /// Writes one read in the caller's transaction. Returns how many named deletes it left for the next Sync.
    fn apply(
        &self,
        connector: &str,
        kept: &Kept,
        changes: &TaskChanges,
        index: &HashMap<String, RemoteTask>,
        known: &HashSet<&str>,
        point: Point,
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
        // A task moved at the Connector into a project that is not kept loses its link and stays where it is.
        for task in
            changes.tasks.iter().filter(|t| !kept.holds(&t.project_id) && known.contains(t.id.as_str()))
        {
            self.store.unlink_linked(connector, &task.id)?;
        }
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
        match point {
            // Un-archiving may not name its tasks, and tasks beyond the cap of asks were not asked for: the next Sync
            // reads everything.
            Point::Clear => self.store.clear_sync_point(connector)?,
            Point::Advance if waiting == 0 => self.store.save_sync_point(connector, &changes.next)?,
            Point::Advance | Point::Keep => {}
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
    /// asked for by id and added to the read. A parent the Connector no longer has leaves the sub-task a Task. A parent
    /// that cannot be asked for leaves its sub-task out: the ids of those are returned.
    async fn with_ancestors(
        &self,
        extension: &dyn TaskExtension,
        kept: &Kept,
        changes: &mut TaskChanges,
    ) -> Result<(HashMap<String, RemoteTask>, HashSet<String>), Failure> {
        let connector = extension.connector();
        let mut index: HashMap<String, RemoteTask> =
            changes.tasks.iter().map(|t| (t.id.clone(), t.clone())).collect();
        let sub_tasks: Vec<RemoteTask> = changes
            .tasks
            .iter()
            .filter(|t| t.parent.is_some() && kept.holds(&t.project_id))
            .cloned()
            .collect();
        let mut skipped = HashSet::new();
        let mut unreachable = HashSet::new();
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
                let asked = if unreachable.contains(&parent) {
                    Err(ExtensionError("asked before".into()))
                } else {
                    extension.task(&parent).await
                };
                match asked {
                    Ok(Some(found)) => {
                        index.insert(found.id.clone(), found.clone());
                        changes.tasks.push(found);
                    }
                    Ok(None) => break,
                    Err(error) => {
                        tracing::warn!(error = kind(&error), "a sub-task is left for the next Sync");
                        unreachable.insert(parent);
                        skipped.insert(task.id.clone());
                        break;
                    }
                }
            }
        }
        Ok((index, skipped))
    }
}

#[async_trait]
impl TaskSync for SyncService {
    async fn view(&self) -> Result<SyncView, StoreError> {
        let connector = self.connector();
        Ok(SyncView {
            connector: connector.clone(),
            token_set: self.extension.is_some(),
            settings: self.store.extension_settings(&connector)?,
            status: self.status(),
            projects: self.store.connector_projects(&connector)?,
        })
    }

    async fn connect(&self) -> Result<SyncChange, StoreError> {
        if self.extension.is_none() {
            return Ok(SyncChange::NoToken);
        }
        self.change_settings(|settings| settings.connected_at = Some(self.clock.now()))?;
        self.notice();
        Ok(SyncChange::Saved(self.view().await?))
    }

    async fn disconnect(&self) -> Result<SyncView, StoreError> {
        self.change_settings(|settings| settings.connected_at = None)?;
        self.view().await
    }

    async fn save(
        &self,
        kept: Kept,
        interval_minutes: u32,
        unkept: Option<Unkept>,
    ) -> Result<SyncChange, StoreError> {
        if !(1..=1440).contains(&interval_minutes) {
            return Ok(SyncChange::Invalid);
        }
        if self.connector_settings()?.connected_at.is_none() {
            return Ok(SyncChange::NotConnected);
        }
        let connector = self.connector();
        // Settings and the projects dropped are read and written in one transaction, not after a Sync under way: such a
        // Sync sees the change and applies nothing (see `sync`).
        let saved = in_transaction(self.transactions.as_ref(), || {
            let mut settings = self.store.extension_settings(&connector)?;
            let dropped: Vec<String> = self
                .store
                .linked_projects(&connector)?
                .into_iter()
                .map(|project| project.external_id)
                .filter(|id| !kept.holds(id))
                .collect();
            let unkept = match (unkept, dropped.is_empty()) {
                (Some(answer), _) => answer,
                (None, true) => Unkept::Keep,
                (None, false) => return Ok(false),
            };
            // A delta does not resend the tasks of a project that is newly kept, so the next read holds everything.
            let kept_changed = settings.kept != kept;
            settings.kept = kept;
            settings.interval_minutes = interval_minutes;
            for id in &dropped {
                match unkept {
                    Unkept::Keep => self.store.unlink_project(&connector, id)?,
                    Unkept::Remove => self.store.remove_linked_project(&connector, id)?,
                }
            }
            self.store.save_extension_settings(&connector, &settings)?;
            if kept_changed {
                self.store.clear_sync_point(&connector)?;
            }
            Ok(true)
        })?;
        if !saved {
            return Ok(SyncChange::ChoiceNeeded);
        }
        self.notice();
        Ok(SyncChange::Saved(self.view().await?))
    }

    async fn run_now(&self) -> Result<SyncView, StoreError> {
        self.notice();
        self.view().await
    }
}

impl SyncService {
    /// The Connector's name; "todoist" also when the token is not set, so the settings can be read and kept.
    fn connector(&self) -> String {
        self.extension.as_ref().map_or_else(|| "todoist".to_string(), |e| e.connector().to_string())
    }

    fn connector_settings(&self) -> Result<ExtensionSettings, StoreError> {
        self.store.extension_settings(&self.connector())
    }

    fn change_settings(&self, change: impl FnOnce(&mut ExtensionSettings)) -> Result<(), StoreError> {
        let connector = self.connector();
        in_transaction(self.transactions.as_ref(), || {
            let mut settings = self.store.extension_settings(&connector)?;
            change(&mut settings);
            self.store.save_extension_settings(&connector, &settings)
        })
    }
}
