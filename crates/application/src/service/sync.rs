use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use pa_domain::connector::{ApprovalChoice, Disclosure};
use pa_domain::model::{ApprovalId, DisclosureId, ProjectId, TaskId};
use pa_domain::tasks::{
    Author, CONSENT_VERSION, Change, Completion, Consent, ExtensionSettings, Fields, Kept, NewTask, Notice,
    PendingChange, RemoteTask, Removal, Replaced, TaskChange, TaskChanges, Unkept,
    given_up as given_up_merge, merge,
};

use super::{Ports, kind};
use crate::port::inbound::{AccountValue, SyncChange, SyncStatus, SyncView, TaskSync};
use crate::port::outbound::{
    AccountField, Clock, DisclosureStore, ExtensionDescription, ExtensionError, ExtensionStorage, LinkedItem,
    RegisteredExtension, StoreError, SyncStore, TOKEN_KEY, TaskExtension, Transactions, in_transaction,
};

/// The most Tasks one Sync deletes (ADR 0047). The rest wait for the next Sync.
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

/// The Sync (ADR 0047) of one task Extension: a background pass, outside any Session and outside a Round, that reads the changes at a
/// Connector through its Extension and applies them to the local Projects and Tasks. Before it reads it sends the
/// completions the user made to a Linked Task, and after it reads and merges it sends the edits, under the Approval the
/// user gave when connecting (ADR 0049). An edit is never sent before the read: it could overwrite a change made at the
/// Connector that the Sync has not seen.
pub struct SyncService {
    description: ExtensionDescription,
    /// None when the build does not have the Extension: nothing is read or sent.
    extension: Option<Arc<dyn TaskExtension>>,
    /// Where the token is stored (ADR 0051). Without one nothing is read or sent either.
    storage: ExtensionStorage,
    store: Arc<dyn SyncStore>,
    transactions: Arc<dyn Transactions>,
    disclosures: Arc<dyn DisclosureStore>,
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
    /// A Sync ended because the Connector asked to slow down. Requests to sync at once are ignored until the next
    /// interval tick (`run_if_due`) clears it.
    slowed: AtomicBool,
    /// A Sync is under way.
    in_progress: AtomicBool,
}

/// The answer for a value of the account that is not there: what its Extension says of a blank one.
fn missing(field: &AccountField) -> SyncChange {
    let reason = (field.check)("").err().unwrap_or_default();
    SyncChange::InvalidAccount { key: field.key, reason }
}

/// Why a Sync changed nothing: the fixed text for the settings page, and the cause for the log.
struct Failure {
    problem: String,
    cause: String,
    /// The Connector asked to slow down.
    slow: bool,
}

impl Failure {
    fn read(name: &str, cause: &ExtensionError) -> Self {
        if cause.is_slow_down() {
            return Self::slow_down(name);
        }
        let problem = if cause.is_credentials_refused() {
            format!("{name} refused the token.")
        } else {
            format!("{name} did not answer.")
        };
        Self { problem, cause: kind(cause), slow: false }
    }

    fn slow_down(name: &str) -> Self {
        Self {
            problem: format!("{name} asked to slow down. The changes wait and are sent at a later Sync."),
            cause: "asked to slow down".into(),
            slow: true,
        }
    }

    fn store(cause: &StoreError) -> Self {
        Self { problem: "The changes could not be stored.".into(), cause: kind(cause), slow: false }
    }
}

impl SyncService {
    pub fn new(ports: &Ports, registered: &RegisteredExtension) -> Self {
        Self {
            description: registered.description.clone(),
            extension: registered.client.clone(),
            storage: ExtensionStorage::new(ports.extension_storage.clone(), &registered.description.id),
            store: ports.sync.clone(),
            transactions: ports.transactions.clone(),
            disclosures: ports.disclosures.clone(),
            clock: ports.clock.clone(),
            running: tokio::sync::Mutex::new(()),
            last_run: std::sync::Mutex::new(None),
            status: std::sync::Mutex::new(SyncStatus::default()),
            asked_last: std::sync::Mutex::new(HashSet::new()),
            slowed: AtomicBool::new(false),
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

    /// Whether a token is stored for the Extension.
    fn token_stored(&self) -> Result<bool, StoreError> {
        Ok(self.storage.get(TOKEN_KEY)?.is_some())
    }

    fn account(&self) -> &'static [AccountField] {
        self.extension.as_ref().map_or(&[], |extension| extension.account())
    }

    fn missing_account(&self) -> Result<Option<&'static AccountField>, StoreError> {
        for field in self.account() {
            if self.storage.get(field.key)?.is_none() {
                return Ok(Some(field));
            }
        }
        Ok(None)
    }

    /// Whether a token is stored, and the account it is for.
    fn credentials_stored(&self) -> Result<bool, StoreError> {
        Ok(self.token_stored()? && self.missing_account()?.is_none())
    }

    fn holds_linked(&self) -> Result<bool, StoreError> {
        let connector = self.id();
        Ok(!self.store.linked_projects(connector)?.is_empty() || !self.store.linked(connector)?.is_empty())
    }

    /// Whether there is an Extension to call and (for one that needs a credential) a token to call it with.
    fn ready(&self) -> bool {
        if self.extension.is_none() {
            return false;
        }
        if self.description.no_credential {
            return true;
        }
        self.credentials_stored().unwrap_or_else(|error| {
            tracing::warn!(error = kind(&error), "the token could not be looked up");
            false
        })
    }

    /// One Sync. Does nothing with no Extension or no token, or while not connected. A failed read is logged by kind and
    /// changes nothing.
    pub async fn run(&self) {
        let Some(extension) = &self.extension else { return };
        if !self.ready() {
            return;
        }
        let _running = self.hold().await;
        // A request made after the Connector asked to slow down (or woken before it) waits for the interval tick.
        if self.slowed.load(Ordering::SeqCst) {
            self.requested.store(false, Ordering::SeqCst);
            return;
        }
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
                self.slowed.store(failure.slow, Ordering::SeqCst);
                self.status.lock().expect("status lock").problem = Some(failure.problem);
            }
        }
    }

    /// Runs a Sync when the Extension's interval has passed since the last one. The background loop calls this.
    pub async fn run_if_due(&self) {
        if !self.ready() {
            return;
        }
        let Ok(settings) = self.store.extension_settings(self.id()) else { return };
        let due = self.last_run.lock().expect("last run lock").is_none_or(|last| {
            self.clock.now() - last >= chrono::Duration::minutes(i64::from(settings.interval_minutes))
        });
        if due {
            self.slowed.store(false, Ordering::SeqCst);
            self.run().await;
        }
    }

    /// Requests a Sync (ADR 0047): the user saved the settings or asked to run now. No Extension sends a notice, so only
    /// the interval and these requests make a Sync. Ignored after the Connector asked to slow down, until the next
    /// interval tick. Returns at once: the loop that waits on `woken` runs the Sync.
    pub fn notice(&self) {
        if self.ready() && !self.slowed.load(Ordering::SeqCst) {
            self.request();
        }
    }

    fn request(&self) {
        self.requested.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }

    /// None when not connected or when the settings changed during the Sync; else how many named deletes were left for
    /// the next Sync.
    async fn sync(&self, extension: &dyn TaskExtension) -> Result<Option<usize>, Failure> {
        let connector = self.id();
        let stored = Failure::store;
        let settings = self.store.extension_settings(connector).map_err(|e| stored(&e))?;
        if settings.connected_at.is_none() {
            return Ok(None);
        }
        *self.last_run.lock().expect("last run lock") = Some(self.clock.now());
        // Changes stopped before this Sync: the read puts the Connector's state on their items and removes them. Its
        // point is cleared so the read holds every item.
        let stopped_rows: Vec<PendingChange> = self
            .store
            .pending_changes()
            .map_err(|e| stored(&e))?
            .into_iter()
            .filter(|c| c.connector == connector && c.stopped() && c.change != Change::Create)
            .collect();
        let stopped: HashSet<String> = stopped_rows.iter().map(|c| c.key.clone()).collect();
        let stopped_items: HashSet<&str> = stopped_rows.iter().map(|c| c.external_id.as_str()).collect();
        if !stopped.is_empty() {
            self.store.clear_sync_point(connector).map_err(|e| stored(&e))?;
        }
        self.give_up_deletes(connector).map_err(|e| stored(&e))?;
        self.send(extension, &settings, false, &HashSet::new(), &HashSet::new(), false).await?;
        let since = self.store.sync_point(connector).map_err(|e| stored(&e))?;
        let mut changes =
            extension.changes(since.as_deref()).await.map_err(|e| Failure::read(self.name(), &e))?;
        if self.changed_during(&settings)? {
            return Ok(None);
        }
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
                    // A read of everything lists no completed task, so an item with a stopped change is asked for
                    // whatever its done mark: the read that names it removes the change.
                    .filter(|item| {
                        (!item.done || stopped_items.contains(item.external_id.as_str()))
                            && !delivered.contains(item.external_id.as_str())
                    })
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
        let mut ask_failed = false;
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
            if self.changed_during(&settings)? {
                return Ok(None);
            }
            match extension.task(&id).await {
                Ok(Some(task)) => changes.tasks.push(task),
                Ok(None) => changes.removed.push((id, Removal::Deleted)),
                Err(error) if error.is_slow_down() => return Err(Failure::read(self.name(), &error)),
                Err(error) => {
                    ask_failed = true;
                    tracing::debug!(error = kind(&error), "one task could not be asked for");
                }
            }
        }

        if self.description.shared {
            // The parent went to someone else and its sub-task can still be the user's: it stands on its own from now on,
            // so that it does not go with the parent.
            for task in &mut changes.tasks {
                let gone = |parent: &String| {
                    changes.removed.iter().any(|(id, why)| id == parent && *why == Removal::Deleted)
                };
                task.parent.take_if(|parent| gone(parent));
            }
        }
        let Some((index, skipped)) = self.with_ancestors(extension, &settings, &mut changes).await? else {
            return Ok(None);
        };
        changes.tasks.retain(|task| !skipped.contains(&task.id));
        let known: HashSet<&str> = linked.iter().map(|item| item.external_id.as_str()).collect();
        // Items with a task below them that this read delivers new or changed: a delete of one is not sent.
        let rows: Vec<PendingChange> = self
            .store
            .pending_changes()
            .map_err(|e| stored(&e))?
            .into_iter()
            .filter(|c| c.connector == connector)
            .collect();
        let touched = changed_below(&linked, &rows, &changes, &index);
        let point = if unarchived || overflow {
            Point::Clear
        } else if skipped.is_empty() && !ask_failed {
            Point::Advance
        } else {
            // A task that could not be asked for is asked for again: the next Sync reads the same changes.
            Point::Keep
        };
        let waiting = in_transaction(self.transactions.as_ref(), || {
            // The user saved other settings or disconnected during the read: this read was made for the old ones.
            if self.store.extension_settings(connector)? != settings {
                return Ok(None);
            }
            self.keep_deletes(connector, &touched)?;
            self.apply(connector, &settings.kept, &changes, &index, &known, &stopped, point).map(Some)
        })
        .map_err(|e| stored(&e))?;
        if waiting.is_none() {
            self.request();
        } else {
            // A completed sub-task is seen only by asking for it: without every answer a delete could take one unseen.
            let partial = !skipped.is_empty() || ask_failed || overflow;
            self.send(extension, &settings, true, &skipped, &touched, partial).await?;
        }
        Ok(waiting)
    }

    /// Sends the stored completions (`after_read` false, before the read) or the stored creates, edits and deletes
    /// (`after_read` true, after the read and the merge, in that order), each oldest first (ADR 0049). Nothing is sent
    /// while the answer the user gave does not cover it: after a disconnect, or an answer to an older text of the
    /// dialog. Each change is checked again just before its send (see `begin_send`), as the user can disconnect or
    /// change the item while an earlier send waits on the network. A send that fails leaves its change, sent again with
    /// the same key at the next Sync, until it has been tried `MAX_SEND_ATTEMPTS` times. A change whose item is no longer
    /// linked or kept is dropped, and one a model made is not sent: the user is asked first (a later change). Nothing
    /// is sent for an item in `skipped`: this Sync did not merge its changes at the Connector, and a send could
    /// overwrite them. At most `MAX_DELETES_PER_SYNC` deletes are sent; the rest wait for the next Sync. No delete is sent
    /// in a Sync with a partial picture (`partial`: it skipped a sub-task, an ask for a missing task failed, or more were
    /// missing than are asked for): such a task may be below the item, and the delete would take it. Nothing is sent for
    /// a Subtask that goes with an item whose delete waits: the delete takes it. A delete of an item in
    /// `touched` (a task below it was delivered new or changed) is not sent either (see `send_delete`).
    async fn send(
        &self,
        extension: &dyn TaskExtension,
        settings: &ExtensionSettings,
        after_read: bool,
        skipped: &HashSet<String>,
        touched: &HashSet<String>,
        partial: bool,
    ) -> Result<(), Failure> {
        let connector = self.id();
        let Some(approval) = settings.approves_changes() else { return Ok(()) };
        let stored = Failure::store;
        let going = {
            let rows: Vec<PendingChange> = self
                .store
                .pending_changes()
                .map_err(|e| stored(&e))?
                .into_iter()
                .filter(|c| c.connector == connector)
                .collect();
            going_with_deletes(&self.store.linked(connector).map_err(|e| stored(&e))?, &rows)
        };
        let phases: &[Phase] =
            if after_read { &[Phase::Create, Phase::Edit, Phase::Delete] } else { &[Phase::Done] };
        let mut attempted: HashSet<String> = HashSet::new();
        let mut deletes = 0;
        for phase in phases {
            if *phase == Phase::Delete && partial {
                continue;
            }
            // A Subtask whose Task is created in this pass is sent in it: the second round finds the Task's id.
            for _ in 0..if *phase == Phase::Create { 2 } else { 1 } {
                let waiting: Vec<PendingChange> = self
                    .store
                    .pending_changes()
                    .map_err(|e| stored(&e))?
                    .into_iter()
                    .filter(|c| {
                        c.connector == connector
                            && Phase::of(c.change) == *phase
                            && !skipped.contains(&c.external_id)
                            && !going.contains(&c.external_id)
                            && !attempted.contains(&c.key)
                    })
                    .collect();
                for change in waiting {
                    match change.change {
                        Change::Create => {
                            if self.send_create(extension, approval, &change).await? {
                                attempted.insert(change.key.clone());
                            }
                        }
                        Change::Delete => {
                            if deletes < MAX_DELETES_PER_SYNC
                                && self.send_delete(extension, approval, &change, touched).await?
                            {
                                deletes += 1;
                            }
                        }
                        Change::Done(_) | Change::Edit => {
                            self.send_one(extension, approval, &change).await?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Sends one stored completion or edit.
    async fn send_one(
        &self,
        extension: &dyn TaskExtension,
        approval: Consent,
        change: &PendingChange,
    ) -> Result<(), Failure> {
        let connector = self.id();
        let stored = Failure::store;
        let Some(outgoing) = self.begin_send(connector, approval, change).map_err(|e| stored(&e))? else {
            return Ok(());
        };
        let id = &change.external_id;
        let answer = match &outgoing {
            Outgoing::Done(done) => extension.complete(id, *done, &change.key).await.map(|answer| {
                answer.map(|Completion { task, next }| std::iter::once(task).chain(next).collect())
            }),
            Outgoing::Edit(diff) => {
                extension.change(id, diff, &change.key).await.map(|answer| answer.map(|task| vec![task]))
            }
            Outgoing::Delete => return Ok(()),
        };
        match answer {
            Ok(tasks) => {
                let wrote = match &outgoing {
                    Outgoing::Edit(diff) => Some(diff),
                    Outgoing::Done(_) | Outgoing::Delete => None,
                };
                self.sent(connector, change, tasks, wrote).map_err(|e| stored(&e))?;
            }
            Err(error) if error.is_slow_down() => return Err(self.slowed_down(change)),
            Err(error) => tracing::warn!(error = kind(&error), "a change is sent again at the next Sync"),
        }
        Ok(())
    }

    /// The Connector refused the send and asked to slow down: the attempt `begin_*` counted is not counted (`change` is
    /// the row as it was before), and the Sync ends with the problem for the settings page.
    fn slowed_down(&self, change: &PendingChange) -> Failure {
        match in_transaction(self.transactions.as_ref(), || self.store.restore_attempt(change)) {
            Ok(()) => Failure::slow_down(self.name()),
            Err(error) => Failure::store(&error),
        }
    }

    /// Sends one stored create. True when a send was started. The Task or Subtask is linked in the transaction that
    /// removes the change, with the id the Connector answered (also an answer to an earlier send with this key).
    async fn send_create(
        &self,
        extension: &dyn TaskExtension,
        approval: Consent,
        change: &PendingChange,
    ) -> Result<bool, Failure> {
        let connector = self.id();
        let stored = Failure::store;
        let Some(new) = self.begin_create(connector, approval, change).map_err(|e| stored(&e))? else {
            return Ok(false);
        };
        match extension.create(&new, &change.key).await {
            Ok(Some(task)) => self.created(connector, change, &task).map_err(|e| stored(&e))?,
            Ok(None) => self.not_created(connector, change).map_err(|e| stored(&e))?,
            Err(error) if error.is_slow_down() => return Err(self.slowed_down(change)),
            Err(error) => tracing::warn!(error = kind(&error), "a create is sent again at the next Sync"),
        }
        Ok(true)
    }

    /// Sends one stored delete, after reading the task again: one changed at the Connector since the Sync last agreed on
    /// it is kept here with its new values and nothing is sent. True when a send was started.
    async fn send_delete(
        &self,
        extension: &dyn TaskExtension,
        approval: Consent,
        change: &PendingChange,
        touched: &HashSet<String>,
    ) -> Result<bool, Failure> {
        let connector = self.id();
        let stored = Failure::store;
        let id = &change.external_id;
        // The delete names the id the link held when it was stored. An item that no longer has that link is not deleted
        // at the Connector, and nothing is asked for it.
        if !self.store.linked(connector).map_err(|e| stored(&e))?.iter().any(|i| i.external_id == *id) {
            // A delete named by a local id waits while the create of that item is stored: the create may have reached
            // the Connector, and the delete is sent once it links.
            let create_waits = self
                .store
                .pending_changes()
                .map_err(|e| stored(&e))?
                .iter()
                .any(|c| c.connector == connector && c.change == Change::Create && c.external_id == *id);
            if !create_waits {
                // The create was dropped: the item is deleted here, as the user asked. An id at the Connector names no
                // unlinked item, so one whose link was removed stays.
                in_transaction(self.transactions.as_ref(), || {
                    self.store.remove_change(&change.key)?;
                    self.store.delete_unsent(id).map(drop)
                })
                .map_err(|e| stored(&e))?;
            }
            return Ok(false);
        }
        // The one-task read cannot tell what is below the item, so the check is against what this Sync's read delivered:
        // a task below it new or changed there keeps the item (the delete would take that task too).
        if touched.contains(id) {
            in_transaction(self.transactions.as_ref(), || self.keep_deletes(connector, touched))
                .map_err(|e| stored(&e))?;
            return Ok(false);
        }
        // The user can disconnect while an earlier send waits: nothing is asked for after that.
        let settings = self.store.extension_settings(connector).map_err(|e| stored(&e))?;
        if settings.approves_changes() != Some(approval) {
            return Ok(false);
        }
        let seen = match extension.task(id).await {
            Ok(seen) => seen,
            Err(error) if error.is_slow_down() => return Err(Failure::read(self.name(), &error)),
            Err(error) => {
                tracing::warn!(error = kind(&error), "a delete waits for the next Sync");
                return Ok(false);
            }
        };
        let Some(seen) = seen else {
            // Deleted at the Connector too: deleted here, nothing sent.
            self.deleted(connector, change).map_err(|e| stored(&e))?;
            return Ok(false);
        };
        let unchanged = in_transaction(self.transactions.as_ref(), || {
            let items = self.store.linked(connector)?;
            let Some(item) = items.iter().find(|i| i.external_id == *id) else { return Ok(true) };
            let done_counts = !self.completed_then_deleted(connector, id)?;
            if !changed_at_connector(item, item.agreed.as_ref(), &seen, done_counts) {
                return Ok(true);
            }
            // The read of this one task: the merge keeps the task and shows that it came back changed.
            let settings = self.store.extension_settings(connector)?;
            let changes = TaskChanges { tasks: vec![seen.clone()], ..TaskChanges::default() };
            let index = HashMap::from([(seen.id.clone(), seen.clone())]);
            let known: HashSet<&str> = items.iter().map(|i| i.external_id.as_str()).collect();
            self.apply(connector, &settings.kept, &changes, &index, &known, &HashSet::new(), Point::Keep)?;
            Ok(false)
        })
        .map_err(|e| stored(&e))?;
        if !unchanged {
            return Ok(false);
        }
        let Some(Outgoing::Delete) = self.begin_send(connector, approval, change).map_err(|e| stored(&e))?
        else {
            return Ok(false);
        };
        match extension.delete(id, &change.key).await {
            Ok(()) => self.deleted(connector, change).map_err(|e| stored(&e))?,
            Err(error) if error.is_slow_down() => return Err(self.slowed_down(change)),
            Err(error) => tracing::warn!(error = kind(&error), "a delete is sent again at the next Sync"),
        }
        Ok(true)
    }

    /// Deletes the item here and removes its delete, when that is still the stored change: the Connector has deleted the
    /// task. The link must still be the id the delete names.
    fn deleted(&self, connector: &str, change: &PendingChange) -> Result<(), StoreError> {
        in_transaction(self.transactions.as_ref(), || {
            if !self.store.pending_changes()?.iter().any(|c| c.key == change.key) {
                return Ok(());
            }
            self.store.remove_change(&change.key)?;
            // The Connector deletes the sub-tasks below a task with it, and here they are Subtasks next to it.
            // Only this Extension's rows: another may hold the same external ids.
            let rows: Vec<PendingChange> =
                self.store.pending_changes()?.into_iter().filter(|c| c.connector == connector).collect();
            for below in below_of(&self.store.linked(connector)?, &change.external_id) {
                self.store.delete_linked(connector, &below.external_id)?;
                // What the user changed there went with it.
                for row in rows.iter().filter(|c| c.external_id == below.external_id) {
                    self.store.remove_change(&row.key)?;
                }
            }
            self.store.delete_linked(connector, &change.external_id).map(drop)
        })
    }

    /// A delete whose sends were given up (`MAX_SEND_ATTEMPTS`) leaves the item here with a notice, and the completion it
    /// replaced is stored again. A create given up
    /// for an item the user deleted meanwhile deletes it here: the user's delete stands.
    fn give_up_deletes(&self, connector: &str) -> Result<(), StoreError> {
        in_transaction(self.transactions.as_ref(), || {
            let rows: Vec<PendingChange> =
                self.store.pending_changes()?.into_iter().filter(|c| c.connector == connector).collect();
            for row in rows.iter().filter(|c| c.stopped()) {
                match row.change {
                    Change::Delete => {
                        self.store.remove_change(&row.key)?;
                        self.restore_completion(row)?;
                        self.store.set_notice(connector, &row.external_id, Some(Notice::DeleteFailed))?;
                    }
                    Change::Create => {
                        let delete = rows
                            .iter()
                            .find(|c| c.change == Change::Delete && c.external_id == row.external_id);
                        if let Some(delete) = delete {
                            self.store.remove_change(&delete.key)?;
                            self.store.remove_change(&row.key)?;
                            self.store.delete_unsent(&row.external_id)?;
                        }
                    }
                    Change::Done(_) | Change::Edit => {}
                }
            }
            Ok(())
        })
    }

    /// What to create for the change now, or None. In one transaction, as `begin_send`: the same Approval still stands,
    /// the change is still the stored one and the user's and not stopped. An item that is gone or already linked, or
    /// whose Project is no longer linked or kept, drops the change and stays here. One whose Project is archived, or a
    /// Subtask whose Task has no id yet, waits. Then the attempt is counted and the Disclosure written, before the call:
    /// what is sent, and the key.
    fn begin_create(
        &self,
        connector: &str,
        approval: Consent,
        change: &PendingChange,
    ) -> Result<Option<NewTask>, StoreError> {
        in_transaction(self.transactions.as_ref(), || {
            let settings = self.store.extension_settings(connector)?;
            if settings.approves_changes() != Some(approval) {
                return Ok(None);
            }
            let rows = self.store.pending_changes()?;
            let Some(current) = rows.iter().find(|c| c.key == change.key) else { return Ok(None) };
            if current.author != Author::User || current.stopped() {
                return Ok(None);
            }
            let local = &change.external_id;
            let Some(item) = self.store.unsent_item(connector, local)? else {
                self.store.remove_change(&change.key)?;
                return Ok(None);
            };
            let Some(project) = item.project.clone().filter(|project| settings.kept.holds(project)) else {
                self.store.remove_change(&change.key)?;
                return Ok(None);
            };
            let archived =
                self.store.linked_projects(connector)?.iter().any(|p| p.archived && p.external_id == project);
            if archived {
                return Ok(None);
            }
            if let (Some(task), None) = (&item.task, &item.parent) {
                let parent_waits = rows.iter().any(|c| c.change == Change::Create && c.external_id == *task);
                if !parent_waits {
                    // Its Task never got an id: the Subtask stays here.
                    self.store.remove_change(&change.key)?;
                }
                return Ok(None);
            }
            let new = NewTask {
                project_id: project,
                parent: item.parent.clone(),
                title: item.title.clone(),
                description: item.description.clone(),
                due: item.due,
            };
            self.store.note_attempt(&change.key, &Replaced::default())?;
            let mut arguments = serde_json::json!({
                "key": change.key,
                "project_id": new.project_id,
                "title": new.title,
                "description": new.description,
            });
            if let Some(parent) = &new.parent {
                arguments["parent"] = parent.clone().into();
            }
            if let Some(due) = new.due {
                arguments["due"] = due.to_string().into();
            }
            self.disclosures.save(&Disclosure {
                id: DisclosureId::mint(),
                session_id: None,
                reply_id: None,
                connector: connector.to_string(),
                tool: "create".into(),
                arguments: arguments.to_string(),
                destination: None,
                approval_id: approval.id,
                choice: ApprovalChoice::Always,
                disclosed_at: self.clock.now(),
            })?;
            Ok(Some(new))
        })
    }

    /// The Connector made the task: the Task or Subtask is linked to it, with what the Connector holds as the agreed
    /// values, and the change is removed, in one transaction. What the item holds here beyond that (the user changed or
    /// completed it while the create waited or was under way) is stored as an edit and a completion, sent after. A
    /// delete the user made while the create was under way now names the id. When the change is no longer stored (the user
    /// disconnected during the call), the item is still linked, if it exists: the Connector made the task.
    fn created(&self, connector: &str, change: &PendingChange, task: &RemoteTask) -> Result<(), StoreError> {
        in_transaction(self.transactions.as_ref(), || {
            let rows = self.store.pending_changes()?;
            let Some(row) = rows.iter().find(|c| c.key == change.key) else {
                // The change was removed during the call (the user disconnected): the task exists at the Connector now,
                // so the item here is linked to it. Linking writes nothing there, and a create sent again would make a
                // second task.
                return self.store.link_created(connector, &change.external_id, task).map(drop);
            };
            self.store.remove_change(&row.key)?;
            let copy = self
                .store
                .linked(connector)?
                .iter()
                .any(|i| i.external_id == task.id && i.local_id != change.external_id);
            if !self.store.link_created(connector, &change.external_id, task)? {
                return Ok(());
            }
            let delete_of = |id: &str| -> Vec<&PendingChange> {
                rows.iter()
                    .filter(|c| c.change == Change::Delete && c.connector == connector && c.external_id == id)
                    .collect()
            };
            let (own, of_copy) = (delete_of(&change.external_id), delete_of(&task.id));
            let mut delete = own.first().copied();
            if copy {
                // A read brought in the Connector's copy and the link merged it into the original. A delete of either
                // meant one of the two: one Task stays, visible, and the delete is dropped. Only a delete of both is sent.
                for stored in &of_copy {
                    self.store.remove_change(&stored.key)?;
                }
                if let (true, Some(own)) = (of_copy.is_empty(), delete) {
                    self.store.remove_change(&own.key)?;
                    delete = None;
                }
            }
            if let Some(delete) = delete {
                self.store.remove_change(&delete.key)?;
                return self
                    .store
                    .add_change(&PendingChange { external_id: task.id.clone(), ..delete.clone() });
            }
            let Some(item) = self.store.linked(connector)?.into_iter().find(|i| i.external_id == task.id)
            else {
                return Ok(());
            };
            let made = |change: Change| PendingChange {
                connector: connector.to_string(),
                external_id: task.id.clone(),
                change,
                key: PendingChange::new_key(),
                author: row.author,
                made_at: self.clock.now(),
                attempts: 0,
                tried: None,
                tried_edit: Replaced::default(),
            };
            // The copy the read brought in can have a change waiting of its own: one row per item and kind.
            let waiting = |kind: fn(&PendingChange) -> bool| {
                rows.iter().any(|c| c.connector == connector && c.external_id == task.id && kind(c))
            };
            if fields_of(&item) != fields_of_task(task) && !waiting(|c| c.change == Change::Edit) {
                self.store.add_change(&made(Change::Edit))?;
            }
            if item.done && !task.done && !waiting(|c| c.done_value().is_some()) {
                self.store.add_change(&made(Change::Done(true)))?;
            }
            Ok(())
        })
    }

    /// The Connector says the project or parent is gone: the change is removed and the item stays here, not linked. One
    /// the user deleted meanwhile is deleted here.
    fn not_created(&self, connector: &str, change: &PendingChange) -> Result<(), StoreError> {
        in_transaction(self.transactions.as_ref(), || {
            let rows = self.store.pending_changes()?;
            if !rows.iter().any(|c| c.key == change.key) {
                return Ok(());
            }
            self.store.remove_change(&change.key)?;
            let delete = rows.iter().find(|c| {
                c.change == Change::Delete && c.connector == connector && c.external_id == change.external_id
            });
            if let Some(delete) = delete {
                self.store.remove_change(&delete.key)?;
                self.store.delete_unsent(&change.external_id)?;
            }
            Ok(())
        })
    }

    /// What to send for the change now, or None. In one transaction, so a disconnect or a change of the item comes before
    /// the check or after the Disclosure: the same Approval still stands, the change is still the stored one (not
    /// replaced meanwhile), its item is still linked, under the id the change names, in a kept Project that is not
    /// archived, and it is the user's and not stopped. An edit sends the fields that differ from the agreed values now,
    /// and none when they no longer do. Then the attempt is counted and the Disclosure written, before the call. It
    /// records what leaves the machine: the id, the key and, for an edit, the text and day sent. A delete adds `described`
    /// (the title and how many sub-tasks go with it), which is not sent.
    fn begin_send(
        &self,
        connector: &str,
        approval: Consent,
        change: &PendingChange,
    ) -> Result<Option<Outgoing>, StoreError> {
        in_transaction(self.transactions.as_ref(), || {
            let settings = self.store.extension_settings(connector)?;
            if settings.approves_changes() != Some(approval) {
                return Ok(None);
            }
            let Some(current) = self.store.pending_changes()?.into_iter().find(|c| c.key == change.key)
            else {
                return Ok(None);
            };
            let item =
                self.store.linked(connector)?.into_iter().find(|i| i.external_id == change.external_id);
            let kept = item
                .as_ref()
                .is_some_and(|i| i.project.as_deref().is_some_and(|project| settings.kept.holds(project)));
            let Some(item) = item.filter(|_| kept) else {
                self.store.remove_change(&change.key)?;
                return Ok(None);
            };
            if current.author != Author::User || current.stopped() {
                return Ok(None);
            }
            let mut arguments = serde_json::json!({ "id": change.external_id, "key": change.key });
            let mut sent = Replaced::default();
            let archived = self
                .store
                .linked_projects(connector)?
                .iter()
                .any(|p| p.archived && item.project.as_deref() == Some(p.external_id.as_str()));
            if archived {
                return Ok(None);
            }
            // Never a create: `send_create` has its own `begin_create`.
            let (outgoing, tool) = if let Some(done) = change.done_value() {
                (Outgoing::Done(done), if done { "complete" } else { "reopen" })
            } else if change.change == Change::Delete {
                // Not part of what is sent: what the delete takes, so the record says what was deleted.
                let items = self.store.linked(connector)?;
                let subtasks = if item.task.is_none() {
                    items.iter().filter(|i| i.task.as_deref() == Some(item.local_id.as_str())).count()
                } else {
                    below_of(&items, &item.external_id).len()
                };
                arguments["described"] = serde_json::json!({ "title": item.title, "subtasks": subtasks });
                (Outgoing::Delete, "delete")
            } else {
                let local = fields_of(&item);
                let agreed = item.agreed.clone().unwrap_or_else(|| local.clone());
                let diff = TaskChange::between(&agreed, &local, item.repeats.is_none());
                if diff.is_empty() {
                    self.store.remove_change(&change.key)?;
                    return Ok(None);
                }
                if let Some(title) = &diff.title {
                    arguments["title"] = title.now.clone().into();
                }
                if let Some(description) = &diff.description {
                    arguments["description"] = description.now.clone().into();
                }
                if let Some(due) = &diff.due {
                    arguments["due"] = due.now.map(|day| day.to_string()).into();
                }
                sent = Replaced {
                    title: diff.title.as_ref().map(|t| t.now.clone()),
                    description: diff.description.as_ref().map(|d| d.now.clone()),
                    due: diff.due.as_ref().map(|d| d.now),
                };
                (Outgoing::Edit(diff), "change")
            };
            self.store.note_attempt(&change.key, &current.tried_edit.overlaid(&sent))?;
            self.disclosures.save(&Disclosure {
                id: DisclosureId::mint(),
                session_id: None,
                reply_id: None,
                connector: connector.to_string(),
                tool: tool.into(),
                arguments: arguments.to_string(),
                destination: None,
                approval_id: approval.id,
                choice: ApprovalChoice::Always,
                disclosed_at: self.clock.now(),
            })?;
            Ok(Some(outgoing))
        })
    }

    /// Removes the change the Connector took and applies what it answered, in one transaction: the tasks as they now are.
    /// For an edit, what was sent first becomes the agreed values, so the answer is not read as a change made at the
    /// Connector, and what the Connector made of the text (trimmed) is what both sides then hold. An edit made here while
    /// the send was under way has its own row and stays. An edit back to the agreed values of before the send, made in
    /// that time, is stored again, as the Connector now holds the sent values. For a task that is gone the change is
    /// dropped and the item stays here as the user left it, without its link (ADR 0049: a change on one side and a
    /// delete on the other keeps the Task).
    fn sent(
        &self,
        connector: &str,
        change: &PendingChange,
        answer: Option<Vec<RemoteTask>>,
        wrote: Option<&TaskChange>,
    ) -> Result<(), StoreError> {
        let Some(tasks) = answer else {
            return in_transaction(self.transactions.as_ref(), || {
                // A Task with its open Subtasks is created again, as when a read names it deleted.
                let gone = [(change.external_id.clone(), Removal::Deleted)];
                let rows = self.store.pending_changes()?;
                if change.change == Change::Edit
                    && !self.description.shared
                    && !self.add_again_with_subtasks(connector, &rows, &gone)?.is_empty()
                {
                    return Ok(());
                }
                self.store.remove_change(&change.key)?;
                let item =
                    self.store.linked(connector)?.into_iter().find(|i| i.external_id == change.external_id);
                self.store.unlink_linked(connector, &change.external_id)?;
                match item {
                    Some(item) if change.change == Change::Edit => {
                        self.add_again(connector, &item, change.author)
                    }
                    _ => Ok(()),
                }
            });
        };
        let refused_due = wrote
            .and_then(|wrote| wrote.due.as_ref())
            .is_some_and(|due| tasks.first().is_some_and(|task| task.due != due.now));
        let changes = TaskChanges { tasks, ..TaskChanges::default() };
        in_transaction(self.transactions.as_ref(), || {
            self.store.remove_change(&change.key)?;
            if let Some(wrote) = wrote {
                let items = self.store.linked(connector)?;
                if let Some(item) = items.iter().find(|i| i.external_id == change.external_id) {
                    let mut agreed = item.agreed.clone().unwrap_or_else(|| fields_of(item));
                    let mut replaced = item.replaced.clone();
                    if let Some(title) = &wrote.title {
                        agreed.title = title.now.clone();
                    }
                    if let Some(description) = &wrote.description {
                        agreed.description = description.now.clone();
                    }
                    if let Some(due) = &wrote.due {
                        agreed.due = due.now;
                        // A due day the Connector did not take is refused for good: the read gives the item the
                        // Connector's day, because here and agreed are the same, and the user's is named as replaced.
                        if refused_due {
                            replaced.due = Some(due.now);
                        }
                    }
                    self.store.save_agreed(connector, &change.external_id, &agreed, &replaced)?;
                }
            }
            let settings = self.store.extension_settings(connector)?;
            let index = changes.tasks.iter().map(|t| (t.id.clone(), t.clone())).collect();
            let linked = self.store.linked(connector)?;
            let known = linked.iter().map(|item| item.external_id.as_str()).collect();
            self.apply(connector, &settings.kept, &changes, &index, &known, &HashSet::new(), Point::Keep)?;
            if wrote.is_some() {
                self.keep_unsent_edit(connector, change)?;
            }
            Ok(())
        })
    }

    /// The Connector deleted the task of an item the user changed here (ADR 0049: a change on one side and a delete on the
    /// other keeps the Task, decision D5). The item has been unlinked; a create adds it at the Connector again, with the
    /// values here, when its Project is still linked. At a shared Connector the task can be someone else's now, so none is
    /// added: the item stays here with no link.
    fn add_again(&self, connector: &str, item: &LinkedItem, author: Author) -> Result<(), StoreError> {
        if item.project.is_none() || self.description.shared {
            return Ok(());
        }
        self.store.add_change(&PendingChange {
            connector: connector.to_string(),
            external_id: item.local_id.clone(),
            change: Change::Create,
            key: PendingChange::new_key(),
            author,
            made_at: self.clock.now(),
            attempts: 0,
            tried: None,
            tried_edit: Replaced::default(),
        })
    }

    /// An item that still differs from what the Connector holds, with no edit stored for it, gets one (see `sent`).
    fn keep_unsent_edit(&self, connector: &str, change: &PendingChange) -> Result<(), StoreError> {
        let Some(item) =
            self.store.linked(connector)?.into_iter().find(|i| i.external_id == change.external_id)
        else {
            return Ok(());
        };
        let differs = item.agreed.as_ref().is_some_and(|agreed| *agreed != fields_of(&item));
        let waiting = self.store.pending_changes()?.iter().any(|c| {
            c.connector == connector && c.external_id == change.external_id && c.change == Change::Edit
        });
        if differs && !waiting {
            self.store.add_change(&PendingChange {
                key: PendingChange::new_key(),
                made_at: self.clock.now(),
                attempts: 0,
                tried: None,
                tried_edit: Replaced::default(),
                ..change.clone()
            })?;
        }
        Ok(())
    }

    /// Writes one read in the caller's transaction. Returns how many named deletes it left for the next Sync. `stopped`
    /// holds the keys of changes that were stopped before the Sync: an item of one takes the Connector's state and the
    /// change is removed once the read names the item.
    #[allow(clippy::too_many_arguments)]
    fn apply(
        &self,
        connector: &str,
        kept: &Kept,
        changes: &TaskChanges,
        index: &HashMap<String, RemoteTask>,
        known: &HashSet<&str>,
        stopped: &HashSet<String>,
        point: Point,
    ) -> Result<usize, StoreError> {
        for project in &changes.projects {
            self.store.put_connector_project(connector, project)?;
        }
        for id in &changes.removed_projects {
            self.store.drop_connector_project(connector, id)?;
        }
        for project in changes.projects.iter().filter(|p| kept.holds(&p.id)) {
            self.store.put_linked_project(connector, self.name(), project)?;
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
        // An item with a completion or reopening waiting keeps its done mark: the read must not undo what the user did here
        // (ADR 0049). The title, description and due day are merged with what both sides last agreed on.
        let stored: Vec<PendingChange> =
            self.store.pending_changes()?.into_iter().filter(|c| c.connector == connector).collect();
        let unsent: HashSet<String> = stored
            .iter()
            .filter(|c| !stopped.contains(&c.key) && c.done_value().is_some())
            .map(|c| c.external_id.clone())
            .collect();
        // The user deleted the item here and the Connector has not answered yet: the item is hidden here.
        let deleting: HashSet<&str> = stored
            .iter()
            .filter(|c| c.change == Change::Delete && !c.stopped())
            .map(|c| c.external_id.as_str())
            .collect();
        let completed_then_deleted: HashSet<&str> = stored
            .iter()
            .filter(|c| c.change == Change::Delete && c.tried.is_some())
            .map(|c| c.external_id.as_str())
            .collect();
        // A stopped edit is not sent again: its item takes the Connector's values, and the user's are named as replaced.
        // A stopped completion has no values of its own, so a later edit of the item stays.
        let given_up: HashSet<&str> = stored
            .iter()
            .filter(|c| stopped.contains(&c.key) && c.change == Change::Edit)
            .map(|c| c.external_id.as_str())
            .collect();
        let linked = self.store.linked(connector)?;
        // Items that go with an item the user deleted here: the Connector deleting one of them deletes it here.
        let going = going_with_deletes(&linked, &stored);
        let items: HashMap<String, LinkedItem> =
            linked.into_iter().map(|item| (item.external_id.clone(), item)).collect();
        let mut agreed_now: Vec<(&str, Fields, Replaced)> = Vec::new();
        let mut settled: HashSet<&str> = HashSet::new();
        // Items deleted here that the Connector changed since: kept (ADR 0049), with their new values.
        let mut revived: Vec<&str> = Vec::new();
        let tasks: Vec<RemoteTask> = changes
            .tasks
            .iter()
            .map(|task| {
                let remote = fields_of_task(task);
                let Some(item) = items.get(&task.id) else {
                    agreed_now.push((&task.id, remote, Replaced::default()));
                    return task.clone();
                };
                let agreed_settled = settled_agreed(item, &stored, task);
                if deleting.contains(task.id.as_str())
                    && changed_at_connector(
                        item,
                        agreed_settled.as_ref(),
                        task,
                        !completed_then_deleted.contains(task.id.as_str()),
                    )
                {
                    revived.push(&task.id);
                }
                let local = fields_of(item);
                let agreed = agreed_settled.clone().unwrap_or_else(|| local.clone());
                let merged = if given_up.contains(task.id.as_str()) {
                    given_up_merge(&local, &agreed, &remote)
                } else {
                    merge(&local, &agreed, &remote, task.repeats.is_some())
                };
                if merged.local == remote {
                    settled.insert(&task.id);
                }
                agreed_now.push((&task.id, remote, item.replaced.overlaid(&merged.replaced)));
                RemoteTask {
                    title: merged.local.title,
                    description: merged.local.description,
                    due: merged.local.due,
                    // A completion the delete replaced is the user's, and is stored again if the delete is not carried out.
                    done: if unsent.contains(&task.id) || completed_then_deleted.contains(task.id.as_str()) {
                        item.done
                    } else {
                        task.done
                    },
                    ..task.clone()
                }
            })
            .collect();
        let delivered = tasks.iter().filter(|t| kept.holds(&t.project_id));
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
        // After the items are written: a Subtask moved under another Task is written as a new row, and the notice is its.
        for id in revived {
            self.revive(connector, &stored, id)?;
        }
        let in_kept: HashSet<&str> =
            tasks.iter().filter(|t| kept.holds(&t.project_id)).map(|t| t.id.as_str()).collect();
        for (id, remote, replaced) in agreed_now.iter().filter(|(id, ..)| in_kept.contains(id)) {
            self.store.save_agreed(connector, id, remote, replaced)?;
        }
        // Nothing is left to send for an edit once the Connector's values and the local ones are the same.
        for change in
            stored.iter().filter(|c| c.change == Change::Edit && settled.contains(c.external_id.as_str()))
        {
            self.store.remove_change(&change.key)?;
        }
        let (mut deleted, mut waiting) = (0, 0);
        let again = self.add_again_with_subtasks(connector, &stored, &changes.removed)?;
        for (id, why) in changes.removed.iter().filter(|(id, _)| !again.contains(id.as_str())) {
            match why {
                Removal::Completed => {
                    if deleting.contains(id.as_str()) && !completed_then_deleted.contains(id.as_str()) {
                        self.revive(connector, &stored, id)?;
                    }
                    if !unsent.contains(id) {
                        self.store.complete_linked(connector, id)?;
                    }
                }
                // Goes with an item the user deleted here, and is deleted there: deleted here with what was waiting for it.
                Removal::Deleted if going.contains(id.as_str()) => {
                    self.store.delete_linked(connector, id)?;
                    for change in stored.iter().filter(|c| c.external_id == *id) {
                        self.store.remove_change(&change.key)?;
                    }
                }
                // Deleted here and there: deleted here, nothing sent.
                Removal::Deleted
                    if stored.iter().any(|c| c.external_id == *id && c.change == Change::Delete) =>
                {
                    self.store.delete_linked(connector, id)?;
                    for change in stored.iter().filter(|c| c.external_id == *id) {
                        self.store.remove_change(&change.key)?;
                    }
                }
                // Changed here and deleted there: it stays, and is added at the Connector again (decision D5).
                Removal::Deleted
                    if stored.iter().any(|c| c.external_id == *id && c.change == Change::Edit) =>
                {
                    let author = stored
                        .iter()
                        .find(|c| c.external_id == *id && c.change == Change::Edit)
                        .map_or(Author::User, |c| c.author);
                    self.store.unlink_linked(connector, id)?;
                    for change in stored.iter().filter(|c| c.external_id == *id) {
                        self.store.remove_change(&change.key)?;
                    }
                    if let Some(item) = items.get(id) {
                        self.add_again(connector, item, author)?;
                    }
                }
                // The user completed it here and it is gone there: it stays, as a Task of this machine.
                Removal::Deleted if stored.iter().any(|c| c.external_id == *id) => {
                    self.store.unlink_linked(connector, id)?;
                    for change in stored.iter().filter(|c| c.external_id == *id) {
                        self.store.remove_change(&change.key)?;
                    }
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
        let named: HashSet<&str> = tasks
            .iter()
            .map(|t| t.id.as_str())
            .chain(
                changes
                    .removed
                    .iter()
                    .filter(|(_, why)| *why == Removal::Completed)
                    .map(|(id, _)| id.as_str()),
            )
            .collect();
        for change in
            stored.iter().filter(|c| stopped.contains(&c.key) && named.contains(c.external_id.as_str()))
        {
            self.store.remove_change(&change.key)?;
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

    /// The user completed or reopened the item here and deleted it before the Sync sent that: its done mark is the user's
    /// own and says nothing of the Connector's, so it is not compared with it.
    fn completed_then_deleted(&self, connector: &str, id: &str) -> Result<bool, StoreError> {
        Ok(self.store.pending_changes()?.iter().any(|c| {
            c.connector == connector && c.change == Change::Delete && c.external_id == id && c.tried.is_some()
        }))
    }

    /// The delete of each item in `touched` that the user made here is not sent, and the item shows again with a notice.
    fn keep_deletes(&self, connector: &str, touched: &HashSet<String>) -> Result<(), StoreError> {
        let stored: Vec<PendingChange> =
            self.store.pending_changes()?.into_iter().filter(|c| c.connector == connector).collect();
        for id in touched {
            if stored.iter().any(|c| c.change == Change::Delete && c.external_id == *id) {
                self.revive(connector, &stored, id)?;
            }
        }
        Ok(())
    }

    /// A Task the Connector deleted that the user changed here (decision D5), or one with a Subtask the user changed or
    /// added, stays and is added at the Connector again, and its open Subtasks with it, linked to their new ids. Their
    /// own removals in the same read do not delete them. The done ones went with the Task at the Connector and are
    /// deleted here. Returns the ids at the Connector of every item this handled.
    fn add_again_with_subtasks<'a>(
        &self,
        connector: &str,
        stored: &[PendingChange],
        removed: &'a [(String, Removal)],
    ) -> Result<HashSet<&'a str>, StoreError> {
        // In their order here, so the Subtasks are created again in it.
        let items = self.store.linked(connector)?;
        let mut handled = HashSet::new();
        for (id, _) in removed.iter().filter(|(_, why)| *why == Removal::Deleted) {
            let Some(task) = items.iter().find(|item| item.external_id == *id && item.task.is_none()) else {
                continue;
            };
            if stored.iter().any(|c| c.external_id == *id && c.change == Change::Delete) {
                continue;
            }
            let below: Vec<&LinkedItem> =
                items.iter().filter(|i| i.task.as_deref() == Some(task.local_id.as_str())).collect();
            // The Subtasks the user deleted, and those below them, are not created again: they go here too.
            let mut gone: HashSet<&str> = HashSet::new();
            for deleted in below.iter().filter(|i| {
                stored.iter().any(|c| c.change == Change::Delete && c.external_id == i.external_id)
            }) {
                gone.insert(&deleted.external_id);
                gone.extend(below_of(&items, &deleted.external_id).iter().map(|i| i.external_id.as_str()));
            }
            let mut author = None;
            for change in stored.iter().filter(|c| c.connector == connector) {
                let here = match change.change {
                    Change::Edit => {
                        change.external_id == *id
                            || below.iter().any(|i| {
                                i.external_id == change.external_id && !gone.contains(i.external_id.as_str())
                            })
                    }
                    Change::Create => self
                        .store
                        .unsent_item(connector, &change.external_id)?
                        .is_some_and(|new| new.task.as_deref() == Some(task.local_id.as_str())),
                    Change::Done(_) | Change::Delete => false,
                };
                if here {
                    author = author.or(Some(change.author));
                }
            }
            let Some(author) = author else { continue };
            let open: Vec<&LinkedItem> =
                below.iter().copied().filter(|i| !i.done && !gone.contains(i.external_id.as_str())).collect();
            for item in std::iter::once(task).chain(open.iter().copied()) {
                self.store.unlink_linked(connector, &item.external_id)?;
                for change in stored.iter().filter(|c| c.external_id == item.external_id) {
                    self.store.remove_change(&change.key)?;
                }
                self.add_again(connector, item, author)?;
            }
            for item in below.iter().filter(|i| i.done || gone.contains(i.external_id.as_str())) {
                self.store.delete_linked(connector, &item.external_id)?;
                for change in stored.iter().filter(|c| c.external_id == item.external_id) {
                    self.store.remove_change(&change.key)?;
                }
            }
            handled.insert(id.as_str());
            handled.extend(
                below
                    .iter()
                    .filter_map(|i| removed.iter().find(|(r, _)| *r == i.external_id))
                    .map(|(r, _)| r.as_str()),
            );
        }
        Ok(handled)
    }

    /// The Connector changed an item the user deleted here: the delete is not sent, and the item shows again with a
    /// notice.
    /// A completion the delete replaced (`tried`) is stored again with its key: the item is back, done here.
    fn revive(&self, connector: &str, stored: &[PendingChange], id: &str) -> Result<(), StoreError> {
        let waiting = self.store.pending_changes()?;
        for change in stored.iter().filter(|c| c.external_id == id && c.change == Change::Delete) {
            if !waiting.iter().any(|c| c.key == change.key) {
                continue;
            }
            self.store.remove_change(&change.key)?;
            self.restore_completion(change)?;
        }
        self.store.set_notice(connector, id, Some(Notice::ChangedAtConnector))
    }

    /// The completion a removed `delete` replaced (`tried`) is stored again with its key: the item stays, done here.
    fn restore_completion(&self, delete: &PendingChange) -> Result<(), StoreError> {
        let Some((key, done)) = &delete.tried else { return Ok(()) };
        self.store.add_change(&PendingChange {
            change: Change::Done(*done),
            key: key.clone(),
            made_at: self.clock.now(),
            attempts: 0,
            tried: None,
            tried_edit: Replaced::default(),
            ..delete.clone()
        })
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
        settings: &ExtensionSettings,
        changes: &mut TaskChanges,
    ) -> Result<Option<(HashMap<String, RemoteTask>, HashSet<String>)>, Failure> {
        let connector = self.id();
        let mut index: HashMap<String, RemoteTask> =
            changes.tasks.iter().map(|t| (t.id.clone(), t.clone())).collect();
        let sub_tasks: Vec<RemoteTask> = changes
            .tasks
            .iter()
            .filter(|t| t.parent.is_some() && settings.kept.holds(&t.project_id))
            .cloned()
            .collect();
        let mut skipped = HashSet::new();
        let mut unreachable = HashSet::new();
        let mut gone = HashSet::new();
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
                let asked = if gone.contains(&parent) {
                    Ok(None)
                } else if unreachable.contains(&parent) {
                    Err(ExtensionError("asked before".into()))
                } else if self.changed_during(settings)? {
                    return Ok(None);
                } else {
                    extension.task(&parent).await
                };
                match asked {
                    Ok(Some(found)) => {
                        index.insert(found.id.clone(), found.clone());
                        changes.tasks.push(found);
                    }
                    Ok(None) => {
                        gone.insert(parent);
                        break;
                    }
                    Err(error) if error.is_slow_down() => return Err(Failure::read(self.name(), &error)),
                    Err(error) => {
                        tracing::warn!(error = kind(&error), "a sub-task is left for the next Sync");
                        unreachable.insert(parent);
                        skipped.insert(task.id.clone());
                        break;
                    }
                }
            }
        }
        Ok(Some((index, skipped)))
    }

    /// True when the user saved other settings or disconnected since `settings` was read: the Sync was started for the
    /// old ones, so it sends no request to the Connector and applies nothing. A Sync is requested to start again.
    fn changed_during(&self, settings: &ExtensionSettings) -> Result<bool, Failure> {
        let changed = self.store.extension_settings(self.id()).map_err(|e| Failure::store(&e))? != *settings;
        if changed {
            self.request();
        }
        Ok(changed)
    }
}

/// Every task Extension's Sync, found by the Extension's id. Each has its own running flag, asked ids, slow-down state and
/// interval; the store keeps their data apart by the id.
pub struct Syncs {
    ports: Ports,
    services: Vec<Arc<SyncService>>,
}

impl Syncs {
    pub fn new(ports: &Ports) -> Self {
        Self {
            ports: ports.clone(),
            services: ports.task_extensions.iter().map(|e| Arc::new(SyncService::new(ports, e))).collect(),
        }
    }

    /// A Sync for an Extension that stored rows name and the build does not register: listed under its id, with no
    /// client, so it can be seen, disconnected and its Projects stopped being kept, and nothing is read or sent.
    fn unregistered(&self, id: &str) -> SyncService {
        let description =
            ExtensionDescription { id: id.into(), name: id.into(), no_credential: false, shared: false };
        SyncService::new(&self.ports, &RegisteredExtension { description, client: None })
    }

    /// The Sync of the Extension: a registered one, or one only stored rows name.
    fn resolve(&self, extension: &str) -> Result<Option<Arc<SyncService>>, StoreError> {
        if let Some(service) = self.get(extension) {
            return Ok(Some(service.clone()));
        }
        let stored = self.ports.sync.stored_connectors()?;
        Ok(stored.iter().any(|id| id == extension).then(|| Arc::new(self.unregistered(extension))))
    }

    pub fn services(&self) -> &[Arc<SyncService>] {
        &self.services
    }

    pub fn get(&self, extension: &str) -> Option<&Arc<SyncService>> {
        self.services.iter().find(|s| s.id() == extension)
    }

    /// Waits for every Sync under way and keeps the next from starting while the guards live (ADR 0041).
    pub async fn hold(&self) -> Vec<tokio::sync::MutexGuard<'_, ()>> {
        let mut guards = Vec::new();
        for service in &self.services {
            guards.push(service.hold().await);
        }
        guards
    }
}

#[async_trait]
impl TaskSync for Syncs {
    async fn list(&self) -> Result<Vec<SyncView>, StoreError> {
        let mut views = Vec::new();
        for service in &self.services {
            views.push(service.view().await?);
        }
        for id in self.ports.sync.stored_connectors()? {
            if self.get(&id).is_none() {
                views.push(self.unregistered(&id).view().await?);
            }
        }
        Ok(views)
    }

    async fn connect(&self, extension: &str) -> Result<SyncChange, StoreError> {
        match self.resolve(extension)? {
            Some(service) => service.connect().await,
            None => Ok(SyncChange::UnknownExtension),
        }
    }

    async fn disconnect(&self, extension: &str) -> Result<Option<SyncView>, StoreError> {
        match self.resolve(extension)? {
            Some(service) => Ok(Some(service.disconnect().await?)),
            None => Ok(None),
        }
    }

    async fn save(
        &self,
        extension: &str,
        kept: Kept,
        interval_minutes: u32,
        unkept: Option<Unkept>,
    ) -> Result<SyncChange, StoreError> {
        match self.resolve(extension)? {
            Some(service) => service.save(kept, interval_minutes, unkept).await,
            None => Ok(SyncChange::UnknownExtension),
        }
    }

    async fn set_token(&self, extension: &str, token: &str) -> Result<SyncChange, StoreError> {
        match self.resolve(extension)? {
            Some(service) => service.set_token(token).await,
            None => Ok(SyncChange::UnknownExtension),
        }
    }

    async fn set_account(
        &self,
        extension: &str,
        values: &[(String, String)],
        token: Option<&str>,
    ) -> Result<SyncChange, StoreError> {
        match self.resolve(extension)? {
            Some(service) => service.set_account(values, token).await,
            None => Ok(SyncChange::UnknownExtension),
        }
    }

    async fn remove_token(&self, extension: &str) -> Result<SyncChange, StoreError> {
        match self.resolve(extension)? {
            Some(service) => service.remove_token().await,
            None => Ok(SyncChange::UnknownExtension),
        }
    }

    async fn run_now(&self, extension: &str) -> Result<Option<SyncView>, StoreError> {
        match self.resolve(extension)? {
            Some(service) => {
                service.notice();
                Ok(Some(service.view().await?))
            }
            None => Ok(None),
        }
    }

    async fn remove_local(&self, extension: &str) -> Result<SyncChange, StoreError> {
        match self.resolve(extension)? {
            Some(service) => service.remove_local().await,
            None => Ok(SyncChange::UnknownExtension),
        }
    }
}

impl SyncService {
    pub async fn view(&self) -> Result<SyncView, StoreError> {
        let connector = self.id();
        let name = self.name();
        let mut status = self.status();
        if status.problem.is_none() {
            let stopped = self
                .store
                .pending_changes()?
                .iter()
                .filter(|c| c.connector == connector && c.stopped())
                .count();
            status.problem = match stopped {
                0 => None,
                1 => Some(format!("A change could not be sent to {name}.")),
                n => Some(format!("{n} changes could not be sent to {name}.")),
            };
        }
        Ok(SyncView {
            extension: self.description.clone(),
            token_set: self.description.no_credential || self.credentials_stored()?,
            account: self
                .account()
                .iter()
                .map(|field| {
                    let value = self.storage.get(field.key)?;
                    Ok(AccountValue { key: field.key, label: field.label, note: field.note, value })
                })
                .collect::<Result<_, StoreError>>()?,
            settings: self.store.extension_settings(connector)?,
            status,
            projects: self.store.connector_projects(connector)?,
        })
    }

    pub async fn connect(&self) -> Result<SyncChange, StoreError> {
        if self.extension.is_none() {
            return Ok(SyncChange::NoToken);
        }
        // The token is looked up in the transaction that writes the answer, so a removal cannot come between.
        let connector = self.id();
        let connected = in_transaction(self.transactions.as_ref(), || {
            if !self.description.no_credential && !self.credentials_stored()? {
                return Ok(false);
            }
            let mut settings = self.store.extension_settings(connector)?;
            settings.connected_at = Some(self.clock.now());
            settings.consent = Some(Consent { id: ApprovalId::mint(), version: CONSENT_VERSION });
            self.store.save_extension_settings(connector, &settings)?;
            Ok(true)
        })?;
        if !connected {
            return Ok(SyncChange::NoToken);
        }
        self.notice();
        Ok(SyncChange::Saved(Box::new(self.view().await?)))
    }

    /// Stores the token (ADR 0051), trimmed. Refused for an Extension the build does not have. While connected it is
    /// refused when a token is stored, because a different token can be a different account and the links would then
    /// point at the wrong tasks; it is accepted when none is stored, so a connected Extension can be given its token.
    pub async fn set_token(&self, token: &str) -> Result<SyncChange, StoreError> {
        if self.extension.is_none() {
            return Ok(SyncChange::UnknownExtension);
        }
        let token = token.trim();
        if token.is_empty() {
            return Ok(SyncChange::Invalid);
        }
        if let Some(field) = self.missing_account()? {
            return Ok(missing(field));
        }
        let stored = in_transaction(self.transactions.as_ref(), || {
            if self.connector_settings()?.connected_at.is_some() && self.token_stored()? {
                return Ok(false);
            }
            self.storage.set(TOKEN_KEY, token)?;
            Ok(true)
        })?;
        if !stored {
            return Ok(SyncChange::Connected);
        }
        self.notice();
        Ok(SyncChange::Saved(Box::new(self.view().await?)))
    }

    /// Stores the account and its token (ADR 0093). Everything that names something at the account before goes, and
    /// Linked Tasks, which the user would miss, make it refuse.
    pub async fn set_account(
        &self,
        values: &[(String, String)],
        token: Option<&str>,
    ) -> Result<SyncChange, StoreError> {
        if self.extension.is_none() {
            return Ok(SyncChange::UnknownExtension);
        }
        let invalid_token =
            |reason: &str| SyncChange::InvalidAccount { key: TOKEN_KEY, reason: reason.into() };
        let token = token.map(str::trim);
        if token == Some("") {
            return Ok(invalid_token("The token is blank."));
        }
        let mut entered = Vec::new();
        for field in self.account() {
            if let Some((_, value)) = values.iter().find(|(key, _)| key == field.key) {
                match (field.check)(value) {
                    Ok(value) => entered.push((field.key, value)),
                    Err(reason) => return Ok(SyncChange::InvalidAccount { key: field.key, reason }),
                }
            }
        }
        // A Sync reads the account on each request, so one under way ends first, all of it at the account before.
        let _running = self.hold().await;
        let connector = self.id();
        let mut another = false;
        let refusal = in_transaction(self.transactions.as_ref(), || {
            let mut settings = self.store.extension_settings(connector)?;
            if settings.connected_at.is_some() {
                return Ok(Some(SyncChange::Connected));
            }
            for (key, value) in &entered {
                another |= self.storage.get(key)?.as_ref() != Some(value);
            }
            for field in self.account() {
                if !entered.iter().any(|(key, _)| *key == field.key) && self.storage.get(field.key)?.is_none()
                {
                    return Ok(Some(missing(field)));
                }
            }
            if another {
                if token.is_none() {
                    return Ok(Some(invalid_token("Enter the token of this account too.")));
                }
                if self.holds_linked()? {
                    return Ok(Some(SyncChange::AccountInUse));
                }
                for project in self.store.connector_projects(connector)? {
                    self.store.drop_connector_project(connector, &project.id)?;
                }
                for change in self.store.pending_changes()?.iter().filter(|c| c.connector == connector) {
                    self.store.remove_change(&change.key)?;
                }
                settings.kept = ExtensionSettings::default().kept;
                self.store.save_extension_settings(connector, &settings)?;
                self.store.clear_sync_point(connector)?;
            }
            for (key, value) in &entered {
                self.storage.set(key, value)?;
            }
            if let Some(token) = token {
                self.storage.set(TOKEN_KEY, token)?;
            }
            Ok(None)
        })?;
        if let Some(refusal) = refusal {
            return Ok(refusal);
        }
        if another {
            *self.status.lock().expect("status lock") = SyncStatus::default();
            self.slowed.store(false, Ordering::SeqCst);
        }
        Ok(SyncChange::Saved(Box::new(self.view().await?)))
    }

    /// Removes the token, also for an Extension the build does not have. Refused while connected.
    pub async fn remove_token(&self) -> Result<SyncChange, StoreError> {
        let removed = in_transaction(self.transactions.as_ref(), || {
            if self.connector_settings()?.connected_at.is_some() {
                return Ok(false);
            }
            self.storage.remove(TOKEN_KEY)?;
            if !self.holds_linked()? {
                for field in self.account() {
                    self.storage.remove(field.key)?;
                }
            }
            Ok(true)
        })?;
        if !removed {
            return Ok(SyncChange::Connected);
        }
        Ok(SyncChange::Saved(Box::new(self.view().await?)))
    }

    pub async fn disconnect(&self) -> Result<SyncView, StoreError> {
        // The changes are not carried into a later Approval. The items keep their state here; the next read after a
        // reconnect is of everything and puts the Connector's state back.
        let connector = self.id();
        in_transaction(self.transactions.as_ref(), || {
            let mut settings = self.store.extension_settings(connector)?;
            settings.connected_at = None;
            self.store.save_extension_settings(connector, &settings)?;
            for change in self.store.pending_changes()?.iter().filter(|c| c.connector == connector) {
                self.store.remove_change(&change.key)?;
                // An item the user deleted before its create linked is deleted here: no later send can do it.
                if change.change == Change::Delete {
                    self.store.delete_unsent(&change.external_id)?;
                }
            }
            self.store.clear_sync_point(connector)
        })?;
        self.view().await
    }

    /// Erases the local copy of the Connector's items, with the store's own deletes: they queue no change, so nothing
    /// reaches the Connector. Refused while connected.
    pub async fn remove_local(&self) -> Result<SyncChange, StoreError> {
        let connector = self.id();
        let removed = in_transaction(self.transactions.as_ref(), || {
            if self.connector_settings()?.connected_at.is_some() {
                return Ok(false);
            }
            for project in self.store.linked_projects(connector)? {
                self.store.remove_linked_project(connector, &project.external_id)?;
            }
            // A Linked Task the user moved into a Project of their own, and its Subtasks.
            for item in self.store.linked(connector)? {
                self.store.delete_linked(connector, &item.external_id)?;
            }
            for project in self.store.connector_projects(connector)? {
                self.store.drop_connector_project(connector, &project.id)?;
            }
            self.store.clear_sync_point(connector)?;
            Ok(true)
        })?;
        if !removed {
            return Ok(SyncChange::Connected);
        }
        Ok(SyncChange::Saved(Box::new(self.view().await?)))
    }

    pub async fn save(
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
        let connector = self.id();
        // Settings and the projects dropped are read and written in one transaction, not after a Sync under way: such a
        // Sync sees the change and applies nothing (see `sync`).
        let saved = in_transaction(self.transactions.as_ref(), || {
            let mut settings = self.store.extension_settings(connector)?;
            let dropped: Vec<String> = self
                .store
                .linked_projects(connector)?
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
                    Unkept::Keep => self.store.unlink_project(connector, id)?,
                    Unkept::Remove => self.store.remove_linked_project(connector, id)?,
                }
            }
            self.store.save_extension_settings(connector, &settings)?;
            if kept_changed {
                self.store.clear_sync_point(connector)?;
            }
            Ok(true)
        })?;
        if !saved {
            return Ok(SyncChange::ChoiceNeeded);
        }
        self.notice();
        Ok(SyncChange::Saved(Box::new(self.view().await?)))
    }
}

impl SyncService {
    /// The Extension's id, which is the Connector's name in every stored row; also when the token is not set, so the
    /// settings can be read and kept.
    pub fn id(&self) -> &str {
        &self.description.id
    }

    fn name(&self) -> &str {
        &self.description.name
    }

    fn connector_settings(&self) -> Result<ExtensionSettings, StoreError> {
        self.store.extension_settings(self.id())
    }
}

/// What a send does for one stored change.
enum Outgoing {
    Done(bool),
    Edit(TaskChange),
    Delete,
}

/// The order a Sync sends the kinds of change in: completions before the read, the rest after it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Done,
    Create,
    Edit,
    Delete,
}

impl Phase {
    fn of(change: Change) -> Phase {
        match change {
            Change::Done(_) => Phase::Done,
            Change::Create => Phase::Create,
            Change::Edit => Phase::Edit,
            Change::Delete => Phase::Delete,
        }
    }
}

/// The Connector's task differs from what the Sync last agreed on with it: a field, the done mark, the project or the
/// parent. `agreed` is what was agreed on, settled by what the Sync itself wrote (see `apply`). The
/// done mark is not compared when `done_counts` is false: the item's is the user's unsent one (see `completed_then_deleted`).
fn changed_at_connector(
    item: &LinkedItem,
    agreed: Option<&Fields>,
    task: &RemoteTask,
    done_counts: bool,
) -> bool {
    agreed.is_none_or(|agreed| *agreed != fields_of_task(task))
        || (done_counts && task.done != item.done)
        || item.project.as_deref() != Some(task.project_id.as_str())
        || item.parent != task.parent
}

/// What the Sync last agreed on with the Connector for the item, with each value that the Sync's own last send of an edit
/// carried and `task` now holds taken as agreed: that is the Sync's own write, not a change made at the Connector. The
/// edit's row, or the delete's that replaced it, holds what was carried (`rows` are the Extension's).
fn settled_agreed(item: &LinkedItem, rows: &[PendingChange], task: &RemoteTask) -> Option<Fields> {
    let sent =
        rows.iter().find(|c| matches!(c.change, Change::Edit | Change::Delete) && c.external_id == task.id);
    item.agreed.as_ref().map(|agreed| {
        sent.map_or_else(|| agreed.clone(), |c| agreed.settled_by(&c.tried_edit, &fields_of_task(task)))
    })
}

/// The ids at the Connector of the items that have below them, at any depth, a task this read delivers new or changed
/// (a field, the done mark, the project or the parent), or reports completed. A delete of such an item would take that
/// task along unseen.
fn changed_below(
    items: &[LinkedItem],
    rows: &[PendingChange],
    changes: &TaskChanges,
    index: &HashMap<String, RemoteTask>,
) -> HashSet<String> {
    let known: HashMap<&str, &LinkedItem> = items.iter().map(|i| (i.external_id.as_str(), i)).collect();
    let mut touched = HashSet::new();
    let mut above = |mut parent: Option<String>| {
        for _ in 0..MAX_PARENT_WALK {
            let Some(id) = parent else { break };
            parent = index
                .get(&id)
                .map(|task| task.parent.clone())
                .unwrap_or_else(|| known.get(id.as_str()).and_then(|item| item.parent.clone()));
            touched.insert(id);
        }
    };
    for task in &changes.tasks {
        let changed = known.get(task.id.as_str()).is_none_or(|item| {
            changed_at_connector(item, settled_agreed(item, rows, task).as_ref(), task, true)
        });
        if changed {
            above(task.parent.clone());
        }
    }
    for (id, _) in changes.removed.iter().filter(|(_, why)| *why == Removal::Completed) {
        above(known.get(id.as_str()).and_then(|item| item.parent.clone()));
    }
    touched
}

/// The ids at the Connector of the Subtasks that go with an item the user deleted here (a delete waits for it): a Task
/// takes all its Subtasks, a Subtask the ones below it.
fn going_with_deletes(items: &[LinkedItem], rows: &[PendingChange]) -> HashSet<String> {
    let mut going = HashSet::new();
    for item in rows
        .iter()
        .filter(|c| c.change == Change::Delete)
        .filter_map(|c| items.iter().find(|i| i.external_id == c.external_id))
    {
        let below: Vec<&LinkedItem> = if item.task.is_none() {
            items.iter().filter(|i| i.task.as_deref() == Some(item.local_id.as_str())).collect()
        } else {
            below_of(items, &item.external_id)
        };
        going.extend(below.into_iter().map(|i| i.external_id.clone()));
    }
    going
}

/// The Subtasks whose chain of parents at the Connector leads to the item `root` (an id at the Connector), at any depth.
pub(super) fn below_of<'a>(items: &'a [LinkedItem], root: &str) -> Vec<&'a LinkedItem> {
    let mut ids = vec![root];
    let mut found = Vec::new();
    let mut at = 0;
    while at < ids.len() {
        let parent = ids[at];
        for item in items.iter().filter(|i| i.task.is_some() && i.parent.as_deref() == Some(parent)) {
            if !ids.contains(&item.external_id.as_str()) {
                ids.push(&item.external_id);
                found.push(item);
            }
        }
        at += 1;
    }
    found
}

fn fields_of(item: &LinkedItem) -> Fields {
    Fields { title: item.title.clone(), description: item.description.clone(), due: item.due }
}

fn fields_of_task(task: &RemoteTask) -> Fields {
    Fields { title: task.title.clone(), description: task.description.clone(), due: task.due }
}
