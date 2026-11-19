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
}

/// The counterpart of a Project, a Task or a Subtask at a Connector (ADR 0047).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub connector: String,
    pub external_id: String,
    /// A change the user made here is stored and not yet sent to the Connector (ADR 0049).
    pub pending: bool,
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

/// A completion or a reopening of a linked item, stored with the change to the item and sent by the next Sync
/// (ADR 0049). The key is made once and sent on every retry, so the Connector carries the change out once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingChange {
    pub connector: String,
    pub external_id: String,
    /// True completes the item at the Connector, false reopens it.
    pub done: bool,
    pub key: String,
    pub author: Author,
    pub made_at: DateTime<Utc>,
    /// How many sends of this change were started. A change that reaches the Connector is removed, so each was lost.
    pub attempts: u32,
    /// The key and the done value of the last send started for this item, kept when a later change replaces this one:
    /// the same value asked for again reuses the key, so a send whose answer was lost is not carried out twice.
    pub tried: Option<(String, bool)>,
}

/// How many sends of one change are started before the Sync leaves it unsent.
pub const MAX_SEND_ATTEMPTS: u32 = 3;

impl PendingChange {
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

/// What happens to the Tasks of a project the user stops keeping (ADR 0047).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unkept {
    /// They stay as Tasks that are not linked.
    Keep,
    /// They are removed with the local Project.
    Remove,
}

/// The title of a linked Project: the Connector's name for it, and the Connector's own name added when another local
/// Project already has exactly that title.
pub fn linked_title(connector: &str, name: &str, taken: bool) -> String {
    if !taken {
        return name.to_string();
    }
    let mut connector = connector.to_string();
    if let Some(first) = connector.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    format!("{name} ({connector})")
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
/// 1 says that a task completed or reopened here is completed or reopened there.
pub const CONSENT_VERSION: u32 = 1;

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
