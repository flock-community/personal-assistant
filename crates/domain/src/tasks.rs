//! Projects and Tasks: Projects in the order of priority the user gives them, Tasks in one global rank, each in at most one
//! Project. A Task has Subtasks, one level deep.

use chrono::{DateTime, NaiveDate, Utc};

use crate::model::{ApprovalId, ProjectId, SubtaskId, TaskId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub id: ProjectId,
    pub title: String,
    pub description: String,
    /// An archived Project and its Tasks are kept, hidden and unchangeable until it is brought back.
    pub archived: bool,
    /// Some for the local copy of a project at a Connector.
    pub link: Option<Link>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub id: TaskId,
    pub project: Option<ProjectId>,
    pub title: String,
    pub description: String,
    /// A done Task keeps its place in the global rank.
    pub done: bool,
    /// A day, no time.
    pub due: Option<NaiveDate>,
    /// Some for a Linked Task.
    pub link: Option<Link>,
    /// The Connector's rule as text, for a Linked Task that repeats (ADR 0050).
    pub repeats: Option<String>,
    /// The Connector a create waits for, to give it a counterpart there (ADR 0049). It has no link until the Sync
    /// sent it.
    pub unsent: Option<String>,
}

impl Task {
    /// The Connector whose Sync a change of the user's to it, or its create, waits for.
    pub fn waiting_for(&self) -> Option<&str> {
        waiting_for(&self.unsent, &self.link)
    }

    pub fn waiting(&self) -> bool {
        self.waiting_for().is_some()
    }
}

impl Subtask {
    /// The Connector whose Sync a change of the user's to it, or its create, waits for.
    pub fn waiting_for(&self) -> Option<&str> {
        waiting_for(&self.unsent, &self.link)
    }

    pub fn waiting(&self) -> bool {
        self.waiting_for().is_some()
    }
}

fn waiting_for<'a>(unsent: &'a Option<String>, link: &'a Option<Link>) -> Option<&'a str> {
    unsent
        .as_deref()
        .or_else(|| link.as_ref().filter(|link| link.pending).map(|link| link.connector.as_str()))
}

/// One piece of a Task. It is ordered among the Subtasks of its Task, has no place in the global rank and no Project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subtask {
    pub id: SubtaskId,
    pub task: TaskId,
    pub title: String,
    pub description: String,
    pub done: bool,
    /// A day, no time.
    pub due: Option<NaiveDate>,
    pub link: Option<Link>,
    pub repeats: Option<String>,
    /// The Connector a create waits for, to give it a counterpart there. It has no link until the Sync sent it.
    pub unsent: Option<String>,
    /// The Subtasks whose chain of parents at the Connector leads to it. Levels below the first are Subtasks here, so
    /// the sub-tasks that a delete of this one takes with it at the Connector are these. Set by the service.
    pub below: Vec<SubtaskId>,
}

/// The counterpart of a Project, a Task or a Subtask at a Connector (ADR 0047).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub connector: String,
    pub external_id: String,
    /// A change the user made here is stored and not yet sent to the Connector (ADR 0049).
    pub pending: bool,
    /// The user's values that a Sync replaced with the Connector's, because both sides changed the field (ADR 0049).
    /// Empty when none, or once the user dismissed it or changed the item again.
    pub replaced: Box<Replaced>,
    /// The user deleted it here and the Connector has not answered yet: it is hidden everywhere until it has.
    pub deleting: bool,
    /// Why a Sync left it as it is after the user deleted it here.
    pub notice: Option<Notice>,
}

/// What a Sync tells the user about a Linked Task or linked Subtask they deleted here (ADR 0049). Kept until the user
/// dismisses it or changes the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The Connector did not carry the delete out in `MAX_SEND_ATTEMPTS` sends. The item is here again.
    DeleteFailed,
    /// The Connector's copy was changed since the last Sync, so the delete was not sent. The item is here again, with
    /// the Connector's values.
    ChangedAtConnector,
}

/// A project as an Extension delivers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteProject {
    pub id: String,
    pub name: String,
    pub archived: bool,
}

/// A task as an Extension delivers it. The Rank is not part of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteTask {
    pub id: String,
    pub project_id: String,
    /// The id of the task this is a sub-task of. None for a top-level task.
    pub parent: Option<String>,
    pub title: String,
    pub description: String,
    pub done: bool,
    pub due: Option<NaiveDate>,
    pub repeats: Option<String>,
}

/// What a write that completes or reopens a task returns (ADR 0050): the task as the Connector now has it, and the next
/// task when the Connector made one. A repeating task comes back not done with a later due day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    pub task: RemoteTask,
    pub next: Option<RemoteTask>,
}

/// Who made a change to a Linked Task. A Sync never makes one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Author {
    User,
    Model,
}

/// What a stored change sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// True completes the item at the Connector, false reopens it.
    Done(bool),
    /// The title, description and due day that differ from the values both sides last agreed on. The values are read
    /// from the item when it is sent.
    Edit,
    /// Adds the Task or Subtask at the Connector. `PendingChange::external_id` is its local id: it has no link yet. The
    /// key is made once and never replaced.
    Create,
    /// Deletes the item, with its sub-tasks, at the Connector. The item stays here, hidden, until the Connector answered.
    Delete,
}

/// A change of a linked item, stored with the change to the item and sent by the next Sync (ADR 0049). The key is made
/// once and sent on every retry, so the Connector carries the change out once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingChange {
    pub connector: String,
    pub external_id: String,
    pub change: Change,
    pub key: String,
    pub author: Author,
    pub made_at: DateTime<Utc>,
    /// How many sends of this change were started. A change that reaches the Connector is removed, so each was lost.
    pub attempts: u32,
    /// The key and the done value of the last send started for this item, kept when a later change replaces this one:
    /// the same value asked for again reuses the key, so a send whose answer was lost is not carried out twice. For a
    /// Delete: the key and value of the waiting completion it replaced, kept for as long as the Delete is stored.
    pub tried: Option<(String, bool)>,
    /// The title, description and due day (as `Replaced` holds them, empty when none) that the sends started for this
    /// item's edits carried, kept when a later edit replaces this one. A value at the Connector equal to one of them
    /// is the Sync's own write that came back, not a change made there.
    pub tried_edit: Replaced,
}

/// How many sends of one change are started before the Sync leaves it unsent.
pub const MAX_SEND_ATTEMPTS: u32 = 3;

impl PendingChange {
    /// What a completion or reopening asks for; None for another kind of change.
    pub fn done_value(&self) -> Option<bool> {
        match self.change {
            Change::Done(done) => Some(done),
            Change::Edit | Change::Create | Change::Delete => None,
        }
    }

    /// The Sync does not send it again; the user changes the item again, or disconnects, to clear it.
    pub fn stopped(&self) -> bool {
        self.attempts >= MAX_SEND_ATTEMPTS
    }

    /// A new write key: a UUID.
    pub fn new_key() -> String {
        uuid::Uuid::new_v4().to_string()
    }
}

/// Why a task is gone from the Connector (ADR 0050).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removal {
    Deleted,
    Completed,
    Unknown,
}

/// One read of the changes since a point. `everything` is true when it holds every open task instead.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TaskChanges {
    pub everything: bool,
    pub projects: Vec<RemoteProject>,
    pub removed_projects: Vec<String>,
    pub tasks: Vec<RemoteTask>,
    pub removed: Vec<(String, Removal)>,
    pub next: String,
}

/// The fields a merge compares: the values both sides last agreed on, the local ones, the Connector's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fields {
    pub title: String,
    pub description: String,
    pub due: Option<NaiveDate>,
}

/// The user's values a merge replaced with the Connector's. Empty when none. `due`: Some(None) is a cleared due day.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Replaced {
    pub title: Option<String>,
    pub description: Option<String>,
    pub due: Option<Option<NaiveDate>>,
}

impl Replaced {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// These values, with each field `newer` names taken from `newer`.
    pub fn overlaid(&self, newer: &Replaced) -> Replaced {
        Replaced {
            title: newer.title.clone().or_else(|| self.title.clone()),
            description: newer.description.clone().or_else(|| self.description.clone()),
            due: newer.due.or(self.due),
        }
    }
}

impl Fields {
    /// These values, with each field whose `remote` value is the one `tried` names taken from `remote`.
    pub fn settled_by(&self, tried: &Replaced, remote: &Fields) -> Fields {
        Fields {
            title: if tried.title.as_ref() == Some(&remote.title) {
                remote.title.clone()
            } else {
                self.title.clone()
            },
            description: if tried.description.as_ref() == Some(&remote.description) {
                remote.description.clone()
            } else {
                self.description.clone()
            },
            due: if tried.due == Some(remote.due) { remote.due } else { self.due },
        }
    }
}

/// What a merge keeps here, and the user's values it dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Merged {
    pub local: Fields,
    pub replaced: Replaced,
}

/// Merges one task field by field against the values both sides last agreed on (ADR 0049). A field changed here only
/// keeps the local value, and one changed at the Connector only takes the Connector's. One changed on both sides to
/// different values takes the Connector's, and the local value is named as replaced. The due day of a task that repeats
/// is the Connector's whatever the local one is (ADR 0050).
pub fn merge(local: &Fields, agreed: &Fields, remote: &Fields, remote_repeats: bool) -> Merged {
    fn field<T: Clone + PartialEq>(
        local: &T,
        agreed: &T,
        remote: &T,
        connector_owns: bool,
    ) -> (T, Option<T>) {
        if local == agreed || local == remote {
            (remote.clone(), None)
        } else if remote == agreed && !connector_owns {
            (local.clone(), None)
        } else {
            (remote.clone(), Some(local.clone()))
        }
    }
    let title = field(&local.title, &agreed.title, &remote.title, false);
    let description = field(&local.description, &agreed.description, &remote.description, false);
    let due = field(&local.due, &agreed.due, &remote.due, remote_repeats);
    Merged {
        local: Fields { title: title.0, description: description.0, due: due.0 },
        replaced: Replaced { title: title.1, description: description.1, due: due.1 },
    }
}

/// What a change that is given up leaves: the Connector's values here, and the values the user changed that differ from
/// them as replaced. For a stopped edit and a due day the Connector refused.
pub fn given_up(local: &Fields, agreed: &Fields, remote: &Fields) -> Merged {
    fn field<T: Clone + PartialEq>(local: &T, agreed: &T, remote: &T) -> Option<T> {
        (local != agreed && local != remote).then(|| local.clone())
    }
    Merged {
        local: remote.clone(),
        replaced: Replaced {
            title: field(&local.title, &agreed.title, &remote.title),
            description: field(&local.description, &agreed.description, &remote.description),
            due: field(&local.due, &agreed.due, &remote.due),
        },
    }
}

/// One field of a write: the value both sides agreed on and the new one. `was` lets an Extension whose Connector has no
/// write key read the task first and skip a write already carried out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Was<T> {
    pub was: T,
    pub now: T,
}

/// The fields of a linked item that differ from the agreed values; only those are sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskChange {
    pub title: Option<Was<String>>,
    pub description: Option<Was<String>>,
    pub due: Option<Was<Option<NaiveDate>>>,
}

impl TaskChange {
    /// The fields of `local` that differ from `agreed`. The due day only when `with_due`.
    pub fn between(agreed: &Fields, local: &Fields, with_due: bool) -> TaskChange {
        let differs =
            |was: &String, now: &String| (was != now).then(|| Was { was: was.clone(), now: now.clone() });
        TaskChange {
            title: differs(&agreed.title, &local.title),
            description: differs(&agreed.description, &local.description),
            due: (with_due && agreed.due != local.due).then_some(Was { was: agreed.due, now: local.due }),
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == TaskChange::default()
    }
}

/// A task to add at a Connector: its values, the project and the task it goes under. It has no Rank (the Connector puts
/// it last) and no label or priority.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewTask {
    pub project_id: String,
    /// The id at the Connector of the task this is a sub-task of.
    pub parent: Option<String>,
    pub title: String,
    pub description: String,
    pub due: Option<NaiveDate>,
}

/// What happens to the Tasks of a project the user stops keeping (ADR 0047).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unkept {
    /// They stay as Tasks that are not linked.
    Keep,
    /// They are removed with the local Project.
    Remove,
}

/// The title of a linked Project: the Connector's name for it, and the Extension's display name added when another local
/// Project already has exactly that title.
pub fn linked_title(extension_name: &str, name: &str, taken: bool) -> String {
    if taken { format!("{name} ({extension_name})") } else { name.to_string() }
}

/// Which of a Connector's projects the user keeps. `Some(vec![])` is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kept {
    All,
    Some(Vec<String>),
}

impl Kept {
    pub fn holds(&self, project_id: &str) -> bool {
        match self {
            Kept::All => true,
            Kept::Some(ids) => ids.iter().any(|id| id == project_id),
        }
    }
}

/// What the connect dialog said the Extension changes. 0 is the text of the first version: nothing at the Connector.
/// 1 says that a task completed or reopened here is completed or reopened there. 2 adds that the title, description and
/// due day changed here are changed there too. 3 adds that a task or sub-task added here to a kept project is added
/// there, and one deleted here is deleted there.
pub const CONSENT_VERSION: u32 = 3;

/// The user's answer to the connect dialog, which is the Approval a send is made under (ADR 0049): its id, and which
/// text it covered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Consent {
    pub id: ApprovalId,
    pub version: u32,
}

/// What the user set up for an Extension. The default is not connected, none kept, 5 minutes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionSettings {
    /// When the user confirmed what the Extension reads and changes: the standing Approval (ADR 0047).
    pub connected_at: Option<DateTime<Utc>>,
    /// What that answer covered. None for an answer given before the version was kept.
    pub consent: Option<Consent>,
    pub kept: Kept,
    pub interval_minutes: u32,
}

impl Default for ExtensionSettings {
    fn default() -> Self {
        Self { connected_at: None, consent: None, kept: Kept::Some(Vec::new()), interval_minutes: 5 }
    }
}

impl ExtensionSettings {
    /// The answer the user gave covers sending a change, and it still stands: the Approval to send (ADR 0049).
    pub fn approves_changes(&self) -> Option<Consent> {
        self.connected_at?;
        self.consent.filter(|consent| consent.version >= CONSENT_VERSION)
    }
}

/// `order` with `id` moved to `position`, 0 first; a position past the end moves it last. None when `id` is not in
/// `order`.
pub fn moved<T: Copy + PartialEq>(order: &[T], id: T, position: usize) -> Option<Vec<T>> {
    let from = order.iter().position(|each| *each == id)?;
    let mut moved = order.to_vec();
    moved.remove(from);
    moved.insert(position.min(moved.len()), id);
    Some(moved)
}
