//! The use cases the inbound adapters drive: the HTTP API, the reply stream and the server-rendered pages.

use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use chrono_tz::Tz;
use pa_domain::attachment::Attachment;
use pa_domain::audit::AuditPage;
use pa_domain::connector::{ApprovalChoice, Disclosure, Link, PendingApproval, StandingApproval};
use pa_domain::delegation::{Agent, Delegation, Step};
use pa_domain::egress::BlockedCall;
use pa_domain::mail::{
    InboxRowClosed, InboxRowState, InboxRun, MailAssistFailure, MailFailureCause, MailProposal, MailVerdict,
    ProposedAct,
};
use pa_domain::matter::{Matter, MatterAnswer};
use pa_domain::model::{
    ApprovalId, AttachmentId, ClientGroupRef, DelegationId, DisclosureId, Fact, FactId, MatterId, MessageId,
    ProjectId, Relation, RelationId, ScheduledTaskId, Session, SessionId, SubtaskId, TaskId, UserMessage,
};
use pa_domain::notebook::{PageKind, ReadingPage};
use pa_domain::round::{Round, RoundBrief, ScheduledTask, Skip, TaskRun, Trigger};
use pa_domain::tasks::{ExtensionSettings, Fields, Kept, Project, RemoteProject, Subtask, Task, Unkept};

use crate::harness::{Harness, InvalidSetting};
use crate::port::outbound::{
    DownloadRefusal, DownloadableModels, ErasedData, ErasedVaultNotes, ExtensionDescription, InstallRefusal,
    MatterSweep, MemoryShortfall, ModelError, ModelSwitch, ServedModels, SpeechStatus, StoreError,
    TranscriptionError,
};
pub use crate::port::outbound::{MailAssistUnavailable, MailMessage, TaskAssignment};
use crate::transcription::TranscriptionSettings;

/// A batch of Messages from the user. At most one of `session_id` and `client_group_ref`: neither mints a Session
/// for the batch; a client group ref maps every batch with that ref to one Session (ADR 0011).
/// `attached` names, per Message, the uploads the user sent with it, in order (ADR 0059); a Message it leaves out has
/// none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendMessages {
    pub session_id: Option<SessionId>,
    pub client_group_ref: Option<ClientGroupRef>,
    pub messages: Vec<UserMessage>,
    pub attached: HashMap<MessageId, Vec<AttachmentId>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendOutcome {
    /// A durable write: the reply follows on its own (ADR 0010, ADR 0011).
    Accepted {
        session_id: SessionId,
        accepted: Vec<MessageId>,
    },
    UnknownSession(SessionId),
    ClosedSession(SessionId),
    /// Nothing is stored: an upload a Message names is unknown, was sent with another Message, or is one too many.
    /// The text says which, never what the file holds.
    InvalidAttachments(String),
}

/// What came of the user asking for a failed reply again (ADR 0052).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RetryOutcome {
    /// The reply to these Messages is queued again.
    Queued(Vec<MessageId>),
    UnknownSession,
    ClosedSession,
    /// None of the Messages is an unanswered Message from the user in the Session: answered since, waiting on an
    /// Approval, or not the Session's.
    NothingToRetry,
}

/// Whether the model server has memory for the model (ADR 0052). `shortfall` is set while the last model call was
/// refused for memory and none succeeded since; `waiting` counts the Extractions and Thread summaries still to do.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelHealth {
    pub shortfall: Option<MemoryShortfall>,
    pub waiting: usize,
}

/// A Session as the user sees it: its Messages, the name of its Thread, and the Facts its replies were given.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionView {
    pub session: Session,
    pub thread: Option<String>,
    /// The Facts the replies recalled. An erased Fact is absent.
    pub recalled: HashMap<FactId, Fact>,
    /// The calls that left the machine for each reply (ADR 0020), shown under it.
    pub disclosures: HashMap<MessageId, Vec<Disclosure>>,
    /// Set when the user opened the Session with Discuss in chat (ADR 0058).
    pub mail: Option<SessionMail>,
    /// The Tasks and mails the calls of each reply touched or listed (ADR 0071), each once, shown under it.
    pub links: HashMap<MessageId, Vec<Link>>,
}

/// The mail attached to the opening Message of a Session. `mail_id` is None once the mail was removed from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionMail {
    pub mail_id: Option<String>,
}

/// A Session as the session list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionListItem {
    pub id: SessionId,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub thread: Option<String>,
    pub title: Option<String>,
    pub last_activity_at: DateTime<Utc>,
}

#[async_trait]
pub trait Sessions: Send + Sync {
    /// The user opens a Session. An Onboarding Session starts with the opening Message.
    async fn open(&self, onboarding: bool) -> Result<SessionView, StoreError>;

    /// Stores the batch and queues its reply.
    async fn send(&self, command: SendMessages) -> Result<SendOutcome, StoreError>;

    /// Queues the reply to `answers` again, after it failed (ADR 0052). Only the Messages among them that are still
    /// unanswered and wait on no Approval are answered.
    async fn retry(&self, id: &SessionId, answers: &[MessageId]) -> Result<RetryOutcome, StoreError>;

    /// The user Messages of the Session whose reply was lost: it failed, or the backend stopped before it was stored,
    /// and nothing works on it now. `retry` asks for it again.
    fn lost(&self, id: &SessionId) -> Result<Vec<MessageId>, StoreError>;

    /// Stops the reply being written in the Session, and the batches queued behind it: none of them is answered.
    fn cancel(&self, id: &SessionId);

    async fn get(&self, id: &SessionId) -> Result<Option<SessionView>, StoreError>;

    /// Every Session with a Message from the user, newest first.
    async fn list(&self) -> Result<Vec<SessionListItem>, StoreError>;

    /// Only the user closes a Session (ADR 0011). Closing twice keeps the first close time and consolidates once.
    async fn close(&self, id: &SessionId) -> Result<Option<SessionView>, StoreError>;

    /// Blanks the mail attached to the Session (ADR 0058). Replies that quoted it stay. None: no such Session, or no
    /// mail is attached to it.
    async fn remove_mail(&self, id: &SessionId) -> Result<Option<SessionView>, StoreError>;

    /// The Audit Export: every Session, Thread and Subject as linked pages.
    async fn audit(&self) -> Result<Vec<AuditPage>, StoreError>;
}

/// A voice note from the user's phone (ADR 0056): one Braindump, with the capture id and the capture time the device
/// gave it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceNote {
    pub message_id: MessageId,
    pub authored_at: DateTime<Utc>,
    pub content: VoiceNoteContent,
}

/// What the phone sends of a voice note: the audio for the laptop to transcribe, or the transcript the phone made
/// itself when the user chose transcription on the phone (ADR 0057).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceNoteContent {
    /// A WAV file. Dropped when the call returns.
    Audio(Vec<u8>),
    Transcript(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceNoteOutcome {
    /// The transcript is stored as a Braindump Message in a Session minted for it, and its reply follows.
    Stored { session_id: SessionId },
    /// Nothing was said in the audio. Nothing is stored; the device may delete the voice note.
    Silent,
    /// The audio was not transcribed now. The device keeps the voice note and sends it again.
    Unavailable,
    /// The transcription server refused this audio. The device keeps the voice note for the user to decide on.
    Unreadable,
    /// Transcription is switched off or not installed on this machine (ADR 0068). The device keeps the voice note
    /// and sends it again. The text says why, for the user.
    Off(String),
}

/// A file the client uploads before the Message it is sent with (ADR 0059). The client mints `id`; an upload sent again
/// under the same id is stored once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upload {
    pub id: AttachmentId,
    pub name: String,
    /// The type the client declared; the bytes decide an image, a video or a document.
    pub media_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UploadOutcome {
    Stored(Attachment),
    Empty,
    /// Over the limit for its kind, in bytes.
    TooLarge {
        limit: u64,
    },
    /// The client declared an image or a video and the bytes are not one.
    NotTheDeclaredType,
}

/// The files the user sends with a Message (ADR 0059).
#[async_trait]
pub trait Attachments: Send + Sync {
    async fn upload(&self, upload: Upload) -> Result<UploadOutcome, StoreError>;

    /// The Attachment and its bytes, for the client to show or save.
    fn download(&self, id: AttachmentId) -> Result<Option<(Attachment, Vec<u8>)>, StoreError>;
}

/// Voice notes as the phone sends them (ADR 0056).
#[async_trait]
pub trait VoiceNotes: Send + Sync {
    /// Transcribes the audio, unless the phone sent its own transcript, and stores the transcript as a Braindump
    /// Message. A repeated `message_id` is stored
    /// once (ADR 0010).
    async fn receive(&self, note: VoiceNote) -> Result<VoiceNoteOutcome, StoreError>;
}

/// The Transcription of voice notes on this machine as the client's Settings show it (ADR 0068).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranscriptionView {
    pub settings: TranscriptionSettings,
    pub status: SpeechStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallOutcome {
    Started(Box<TranscriptionView>),
    Refused(InstallRefusal),
}

/// Install, look at and remove what the laptop transcribes with (ADR 0068). Switching it on and choosing the model are
/// Harness Settings.
#[async_trait]
pub trait Transcription: Send + Sync {
    async fn view(&self) -> TranscriptionView;

    /// Installs what the chosen model needs, in the background.
    async fn install(&self) -> InstallOutcome;

    /// Removes a downloaded model. None: no model of that name is in the list.
    async fn remove(&self, model: &str) -> Result<Option<TranscriptionView>, StoreError>;

    /// The words spoken in `audio`, a WAV file the client recorded in a conversation (ADR 0061). Nothing is stored:
    /// the client puts the text in its composer, and the user sends it or not.
    async fn transcribe(&self, audio: Vec<u8>) -> Result<String, TranscriptionError>;
}

/// Erase as the user asks for it (ADR 0013): a find step that destroys nothing, then an erase of the Facts the user
/// confirmed in the client.
#[async_trait]
pub trait Erase: Send + Sync {
    /// The Facts that match what the user asked to erase, in their own words, best match first, superseded ones
    /// included.
    async fn find(&self, request: &str) -> Result<Vec<Fact>, StoreError>;

    /// Destroys the Facts and every Thread summary made from them, then writes those summaries again (ADR 0001).
    /// Returns the ids it erased; an id of no Fact is left out.
    async fn erase_all(&self, ids: &[FactId]) -> Result<Vec<FactId>, StoreError>;

    async fn erase(&self, id: FactId) -> Result<(), StoreError> {
        self.erase_all(&[id]).await.map(drop)
    }

    /// Erase applied to a Relation: destroys every Fact about the Relation, every link Fact that names it, and the
    /// Relation, as `erase_all` does for Facts. The user's own Facts that mention the person stay (ADR 0007).
    /// `shown` are the Facts the confirmation listed (ADR 0033): when the Relation holds a Fact outside them, nothing
    /// is erased.
    async fn erase_subject(&self, id: RelationId, shown: &[FactId]) -> Result<SubjectErasure, StoreError>;

    /// Erase Everything (ADR 0041): destroys all Personal Data the assistant holds, and every page it owns in the
    /// Notebook folder, so it starts again as for a new user. The Connectors, the Approvals that stand for every
    /// Session and the settings stay. Only when `confirmation` is [`ERASE_EVERYTHING_CONFIRMATION`], as the user
    /// typed it in the client; otherwise nothing is erased. With `vault_notes`, also the notes the assistant wrote in
    /// the Vault that the user did not change.
    async fn erase_everything(
        &self,
        confirmation: &str,
        vault_notes: bool,
    ) -> Result<EverythingErasure, StoreError>;
}

/// What the user types in the client to confirm Erase Everything.
pub const ERASE_EVERYTHING_CONFIRMATION: &str = "ERASE";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EverythingErasure {
    /// Everything is gone: this much from the store, this many files from the Notebook folder and, when asked, the
    /// notes the assistant wrote in the Vault.
    Erased { data: ErasedData, notebook_files: usize, vault_notes: ErasedVaultNotes },
    /// The confirmation was not the one the client asks for. Nothing is erased.
    NotConfirmed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubjectErasure {
    /// The Relation is gone, with these Facts.
    Erased(Vec<FactId>),
    Unknown,
    /// The Relation holds a Fact the confirmation did not list. Nothing is erased.
    Changed,
}

/// A Relation as the client lists it (ADR 0033): its name, how many Facts are about it, and the current links that
/// join it to other names.
#[derive(Clone, Debug, PartialEq)]
pub struct RelationListing {
    pub relation: Relation,
    /// The Facts about the Relation that are not links, superseded ones included: Erase destroys them all.
    pub facts: usize,
    pub links: Vec<RelationLink>,
    /// The mail addresses the user gave the Relation (ADR 0072), by address.
    pub addresses: Vec<String>,
    /// The Gmail search for the mail from or to the addresses of the Relation and of the Relations linked to it.
    /// None when Gmail is not connected or none of them has an address.
    pub mail_query: Option<String>,
}

/// The answer to adding or removing a mail address of a Relation (ADR 0072).
#[derive(Clone, Debug, PartialEq)]
pub enum AddressChange {
    Changed(RelationListing),
    /// No such Relation.
    Unknown,
    /// On a remove: the Relation does not hold the address.
    NotHeld,
    /// Not an address this backend stores: it could change a Gmail search.
    Invalid,
    /// Another Relation holds the address.
    Taken(Relation),
}

/// A current link Fact as seen from one of the two Relations it joins.
#[derive(Clone, Debug, PartialEq)]
pub struct RelationLink {
    pub fact: Fact,
    pub other: Relation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rename {
    Renamed(Relation),
    Unknown,
    /// Another Relation has the name. The user links the two names, or erases one.
    Taken(Relation),
    Blank,
}

/// The people in the user's life as the user manages them in the client (ADR 0033).
#[async_trait]
pub trait Relations: Send + Sync {
    /// Every Relation, by name.
    async fn list(&self) -> Result<Vec<RelationListing>, StoreError>;

    /// The Facts Erase of the Relation destroys: those about it and the link Facts that name it, in any state, oldest
    /// first. None for an unknown Relation.
    async fn held(&self, id: RelationId) -> Result<Option<Vec<Fact>>, StoreError>;

    /// Correct applied to a Relation's name: a misheard name is rewritten in place, and no copy of it is kept. The
    /// Facts and links stay; their Statements are Corrected one by one.
    async fn rename(&self, id: RelationId, name: &str) -> Result<Rename, StoreError>;

    /// Gives the Relation a mail address, in lower case, on the user's press (ADR 0072).
    async fn add_address(&self, id: RelationId, address: &str) -> Result<AddressChange, StoreError>;

    async fn remove_address(&self, id: RelationId, address: &str) -> Result<AddressChange, StoreError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskEdit<T> {
    Edited(T),
    Unknown,
    Blank,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskCreation {
    Created(Task),
    UnknownProject,
    Blank,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubtaskCreation {
    Created(Box<Subtask>),
    UnknownTask,
    Blank,
}

/// What a refused change would have touched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Linked {
    Project,
    Task,
    Subtask,
}

/// A change to a Task or Subtask was not made.
#[derive(Debug, thiserror::Error)]
pub enum TaskError {
    /// The Project it is in, or is put in, is archived: the user brings it back first.
    #[error("the project is archived")]
    Archived,
    /// The Project, Task or Subtask comes from a Connector and is read-only here (ADR 0047). The text is the id of its
    /// Extension.
    #[error("it comes from a Connector and is read-only here")]
    Linked(Linked, String),
    /// The Task or Subtask repeats at its Connector, and its due day is changed there (ADR 0050). The text is the id of
    /// its Extension.
    #[error("it repeats, and its due day is changed at the Connector")]
    Repeats(String),
    /// A Linked Task has a Subtask that exists only here, which the delete at the Connector would not mirror: the user
    /// deletes or moves that Subtask first. The text is the id of the Task's Extension.
    #[error("it has a subtask that exists only here")]
    LocalSubtasks(String),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// The user's Projects in their order of priority, and every Task in one global rank across Projects. Every write to a
/// Task or Subtask of an archived Project, or into one, is refused with `TaskError::Archived`; so is editing the Project.
/// Every change to a linked Project is refused with `TaskError::Linked`, and so is every change to a Linked Task or a
/// linked Subtask except moving in the order, completing, editing the title, description and due day, adding a Subtask
/// and deleting it (ADR 0047, ADR 0049). Only the user changes a linked item: an edit of the title, description or due
/// day is stored in the same transaction and sent by the next Sync. The due day of an item that repeats is refused with
/// `TaskError::Repeats`. A Task the user adds to a linked Project, and a Subtask the user adds to a Linked Task, is
/// stored with a create the Sync sends after it has read (`Task::unsent`). A delete of a Linked Task or linked Subtask
/// keeps the item, hidden from every listing, until the Sync has the Connector's answer (decision D6); the answer to the
/// delete is the item with `Link::deleting` set. A Linked Task with a Subtask that exists only here is refused with
/// `TaskError::LocalSubtasks`.
#[async_trait]
pub trait Tasks: Send + Sync {
    /// Every Project, first priority first.
    async fn projects(&self) -> Result<Vec<Project>, StoreError>;

    /// A new Project, last in the order. None, storing nothing, when the title is blank.
    async fn create_project(&self, title: &str, description: &str) -> Result<Option<Project>, StoreError>;

    /// Every Project in the order after the move. None for an unknown Project.
    async fn move_project(&self, id: ProjectId, position: usize) -> Result<Option<Vec<Project>>, StoreError>;

    /// Rewrites the title and description, trimmed; the title must not be blank. Archived is refused.
    async fn edit_project(
        &self,
        id: ProjectId,
        title: &str,
        description: &str,
    ) -> Result<TaskEdit<Project>, TaskError>;

    /// Deletes the Project and leaves its Tasks in none, keeping their places in the global rank. The deleted Project,
    /// or None for an unknown one.
    async fn delete_project(&self, id: ProjectId) -> Result<Option<Project>, TaskError>;

    /// Archives the Project, or brings it back (`archived` false): it and its Tasks stay as they are, in their places.
    /// None for an unknown Project.
    async fn archive_project(&self, id: ProjectId, archived: bool) -> Result<Option<Project>, TaskError>;

    /// Every Task of every Project that is not archived, in the one global rank, first priority first.
    async fn all_tasks(&self) -> Result<Vec<Task>, StoreError>;

    /// The Tasks of the archived Projects, in the global rank.
    async fn archived_tasks(&self) -> Result<Vec<Task>, StoreError>;

    /// A new Task, last in the global rank, in the Project or in none, not done.
    async fn create_task(
        &self,
        project: Option<ProjectId>,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<TaskCreation, TaskError>;

    /// Every Task in the global rank after the move, `position` counting the Tasks of `all_tasks`. None for an unknown
    /// Task.
    async fn move_task(&self, id: TaskId, position: usize) -> Result<Option<Vec<Task>>, TaskError>;

    /// Puts the Task in the Project, or in none, keeping its place in the global rank.
    async fn assign_task(&self, id: TaskId, project: Option<ProjectId>) -> Result<TaskAssignment, TaskError>;

    /// Rewrites the title and description, trimmed, and the due day, keeping the Task's Project, done state and place in
    /// the global rank.
    async fn edit_task(
        &self,
        id: TaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<TaskEdit<Task>, TaskError> {
        self.edit_task_with_base(id, title, description, due, None).await
    }

    /// As `edit_task`, with the values the form was opened with: a field submitted unchanged from `base` keeps the value
    /// stored now, so a Sync's change in the meantime is not written back.
    async fn edit_task_with_base(
        &self,
        id: TaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
        base: Option<&Fields>,
    ) -> Result<TaskEdit<Task>, TaskError>;

    /// Marks the Task done or not done, keeping its place in the global rank. Done also completes its open Subtasks;
    /// not done leaves them as they are. None for an unknown Task. The user's change: for a Linked Task or a linked
    /// Subtask it is stored in the same transaction, to be sent by the next Sync (ADR 0049).
    async fn set_task_done(&self, id: TaskId, done: bool) -> Result<Option<Task>, TaskError>;

    /// The deleted Task and its Subtasks, or None for an unknown one or one that is being deleted. A Linked Task of a
    /// connected Connector is deleted at the Connector too, with its sub-tasks, and here when it has answered.
    async fn delete_task(&self, id: TaskId) -> Result<Option<Task>, TaskError>;

    /// Every Subtask of every Task, grouped by Task in the order of the Task's Subtasks. None are in `all_tasks`.
    async fn all_subtasks(&self) -> Result<Vec<Subtask>, StoreError>;

    /// A new Subtask, last among the Subtasks of the Task, not done. Title and description are trimmed.
    async fn create_subtask(
        &self,
        task: TaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<SubtaskCreation, TaskError>;

    /// The Subtasks of the Task after the move, 0 first. None for an unknown Subtask. The global rank is untouched.
    async fn move_subtask(&self, id: SubtaskId, position: usize) -> Result<Option<Vec<Subtask>>, TaskError>;

    /// Rewrites the title and description, trimmed, and the due day, keeping the done mark and the place.
    async fn edit_subtask(
        &self,
        id: SubtaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<TaskEdit<Subtask>, TaskError> {
        self.edit_subtask_with_base(id, title, description, due, None).await
    }

    /// As `edit_subtask`, with the values the form was opened with: a field submitted unchanged from `base` keeps the value
    /// stored now, so a Sync's change in the meantime is not written back.
    async fn edit_subtask_with_base(
        &self,
        id: SubtaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
        base: Option<&Fields>,
    ) -> Result<TaskEdit<Subtask>, TaskError>;

    /// Marks the Subtask done or not done. None for an unknown Subtask. For a linked Subtask the change is stored to be
    /// sent, as `set_task_done` does.
    async fn set_subtask_done(&self, id: SubtaskId, done: bool) -> Result<Option<Subtask>, TaskError>;

    /// The deleted Subtask, or None for an unknown one.
    async fn delete_subtask(&self, id: SubtaskId) -> Result<Option<Subtask>, TaskError>;

    /// Clears the mark that a Sync replaced a change here with the Connector's value. None for an unknown Task, or one
    /// that is not linked.
    async fn dismiss_replaced_task(&self, id: TaskId) -> Result<Option<Task>, StoreError>;

    /// As `dismiss_replaced_task`, for a Subtask.
    async fn dismiss_replaced_subtask(&self, id: SubtaskId) -> Result<Option<Subtask>, StoreError>;
}

#[async_trait]
pub trait Consolidation: Send + Sync {
    /// Records the Threads of the closed Session as pending, then writes their summaries in the background.
    async fn consolidate(&self, session: &Session) -> Result<(), StoreError>;

    /// Writes the pending summaries and returns when they are written.
    async fn write_pending_summaries(&self);
}

/// The answer to a request for an Approval.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnswerOutcome {
    Unknown,
    NotOffered,
    /// Recorded: this answer is the one that counts.
    Recorded(PendingApproval),
    /// The request was answered or withdrawn before: the request holds what was recorded.
    Conflict(PendingApproval),
}

/// What the user does with Approvals in the client (ADR 0020).
#[async_trait]
pub trait Approvals: Send + Sync {
    /// Only the first answer counts. An answer continues the turn the request ended.
    async fn answer(
        &self,
        id: ApprovalId,
        choice: ApprovalChoice,
        reason: Option<String>,
    ) -> Result<AnswerOutcome, StoreError>;

    /// The requests waiting for an answer, oldest first.
    async fn pending(&self) -> Result<Vec<PendingApproval>, StoreError>;

    async fn standing_always(&self) -> Result<Vec<StandingApproval>, StoreError>;

    /// A revoke applies to the next call.
    async fn revoke(&self, id: ApprovalId) -> Result<Option<StandingApproval>, StoreError>;

    /// Every Disclosure, newest first.
    async fn disclosures(&self) -> Result<Vec<Disclosure>, StoreError>;

    /// The user erases a Disclosure, with what its request and the stored result still hold of what was sent.
    async fn erase_disclosure(&self, id: DisclosureId) -> Result<Option<Disclosure>, StoreError>;

    /// Every Blocked Call, newest first (ADR 0031).
    async fn blocked_calls(&self) -> Result<Vec<BlockedCall>, StoreError>;

    /// The user erases every Blocked Call. Returns how many there were.
    async fn erase_blocked_calls(&self) -> Result<usize, StoreError>;
}

/// The assistant's name (ADR 0055), the configured one until the user gives another.
#[async_trait]
pub trait Assistant: Send + Sync {
    async fn name(&self) -> Result<String, StoreError>;

    /// The name as stored, or None when it is not a valid name and nothing changed.
    async fn rename(&self, name: &str) -> Result<Option<String>, StoreError>;
}

/// The Modes the user manages in the client (ADR 0043).
#[async_trait]
pub trait Modes: Send + Sync {
    async fn catalog(&self) -> Result<pa_domain::modes::ModeCatalog, StoreError>;

    /// The most characters a Mode's prompt may have now: fewer than the field allows when the System Framing's cap
    /// leaves less room.
    async fn prompt_limit(&self) -> Result<usize, StoreError>;

    /// Saves every Mode at once, or none: a refused catalog names the field and changes nothing.
    async fn save(
        &self,
        catalog: pa_domain::modes::ModeCatalog,
    ) -> Result<Result<pa_domain::modes::ModeCatalog, pa_domain::modes::InvalidMode>, StoreError>;
}

/// The model switcher (ADR 0024).
#[async_trait]
pub trait Models: Send + Sync {
    async fn list(&self) -> Result<ServedModels, ModelError>;

    async fn switch(&self, name: &str) -> Result<ModelSwitch, ModelError>;

    /// Whether the model server has memory for the model, and how much background work waits for it (ADR 0052).
    async fn health(&self) -> Result<ModelHealth, StoreError>;

    /// The chat models the user can download, and the download that runs (ADR 0092).
    fn downloadable(&self) -> DownloadableModels;

    fn download(&self, name: &str) -> Result<DownloadableModels, DownloadRefusal>;

    /// Starts a login at Hugging Face.
    async fn log_in_to_hub(&self) -> DownloadableModels;
}

/// The Harness Settings as the client shows them (ADR 0036). `saved` is what the user saved over `defaults`, the
/// configuration and its environment overrides. `overridden`: the keys whose saved value differs from the default.
/// `restart_pending`: the keys of values that apply at a restart and differ from what runs now. `fixed`: values of the
/// configuration the client shows and never changes; no secret is among them. `secrets`: whether each secret is set,
/// and where it comes from; never a value or any part of one. `unreachable`: why a running Connector's service does
/// not answer now, one sentence each.
#[derive(Clone, Debug, PartialEq)]
pub struct HarnessView {
    pub saved: Harness,
    pub defaults: Harness,
    pub overridden: Vec<&'static str>,
    pub restart_pending: Vec<&'static str>,
    pub fixed: Vec<(&'static str, Option<String>)>,
    pub secrets: Vec<SecretStatus>,
    pub unreachable: Vec<String>,
}

/// A secret the backend reads from outside the configuration file, as the client may see it: its name, where it comes
/// from, and whether it is set. The composition root works out `set`; the value never reaches the application core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretStatus {
    pub name: String,
    pub source: String,
    pub set: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HarnessSave {
    Saved(Box<HarnessView>),
    /// Nothing was saved.
    Invalid(InvalidSetting),
}

/// The settings page of the client (ADR 0036).
#[async_trait]
pub trait HarnessSettings: Send + Sync {
    async fn view(&self) -> HarnessView;

    /// The view without asking any Connector whether its service answers: `unreachable` is empty. Cheap enough for
    /// the Features page to read on each poll.
    async fn settings_view(&self) -> HarnessView {
        self.view().await
    }

    /// Sets each key to its value over what is saved, all or none.
    async fn save(&self, values: &[(String, String)]) -> Result<HarnessSave, StoreError>;

    /// Removes every override: the configuration applies again.
    async fn reset(&self) -> Result<HarnessView, StoreError>;
}

/// The Notebook (ADR 0025).
#[async_trait]
pub trait Notebook: Send + Sync {
    /// The pages for reading outside Obsidian, links shown as page names.
    async fn read(&self) -> Result<NotebookReading, StoreError>;

    /// Reads Page edits back and writes every page whose sources changed; returns when it is done.
    async fn update(&self);

    /// The pages a mail is about (ADR 0072), at most five: the page of the person whose address sent it, only when
    /// Gmail's DMARC check passed (else no sender at all), then the Thread pages whose Facts match its subject and the
    /// start of its body. No chat-model call; the mail's text goes to the embedding model only and is not stored.
    async fn related(&self, mail: &MailMessage) -> Result<RelatedPages, StoreError>;
}

/// The Notebook view: `markdown` heads it, or says why it has no pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotebookReading {
    pub markdown: String,
    pub pages: Vec<ReadingPage>,
}

impl NotebookReading {
    /// The view as one Markdown page.
    pub fn whole(&self) -> String {
        let mut text = self.markdown.clone();
        for page in &self.pages {
            text.push('\n');
            text.push_str(&page.markdown);
            text.push('\n');
        }
        text
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RelatedPages {
    pub pages: Vec<RelatedPage>,
    pub sender: MailSender,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RelatedPage {
    pub title: String,
    pub kind: PageKind,
    pub reason: RelatedReason,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelatedReason {
    /// The page of the person who holds the sender's address.
    Sender,
    /// A Thread page whose Facts match the subject or the body.
    Topic,
}

/// The sender of a mail: its address, when the `From` header has one and Gmail's DMARC check passed for it, and the
/// Relation that holds it. `unconfirmed`: the `From` header has an address, but the check did not pass (ADR 0072).
#[derive(Clone, Debug, PartialEq)]
pub struct MailSender {
    pub address: Option<String>,
    pub relation: Option<Relation>,
    pub unconfirmed: bool,
}

/// Why a change to a Calendar or an Event was not made (ADR 0077).
#[derive(Debug, thiserror::Error)]
pub enum CalendarRefusal {
    #[error("not found")]
    NotFound,
    /// The fields named in the text are blank or do not parse.
    #[error("invalid fields: {0}")]
    Invalid(String),
    /// A Linked Calendar's name comes from its Connector, and it is removed in its Extension's settings.
    #[error("linked calendar")]
    LinkedCalendar,
    /// The last Local Calendar stays.
    #[error("last calendar")]
    LastCalendar,
    #[error("read-only calendar")]
    ReadOnly,
    #[error(transparent)]
    Store(#[from] crate::port::outbound::StoreError),
}

/// An Event to write, as the client sends it: wall times in the place's zone, `YYYY-MM-DDTHH:MM`, or `YYYY-MM-DD` for
/// an all-day Event, the end exclusive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventInput {
    pub calendar_id: String,
    pub title: String,
    pub start: String,
    pub end: String,
    pub all_day: bool,
    pub location: Option<String>,
    pub notes: String,
}

/// The Calendars and their Events, as the Calendar tab changes them (ADR 0077).
pub trait Calendars: Send + Sync {
    /// The place's zone, in which the clients read the Events.
    fn zone(&self) -> Tz;

    fn calendars(
        &self,
    ) -> Result<Vec<crate::port::outbound::StoredCalendar>, crate::port::outbound::StoreError>;

    fn create_calendar(
        &self,
        name: &str,
        colour: Option<&str>,
    ) -> Result<crate::port::outbound::StoredCalendar, CalendarRefusal>;

    /// For a Linked Calendar a new name is refused.
    fn edit_calendar(
        &self,
        id: &str,
        name: &str,
        colour: Option<&str>,
        assistant_reads: Option<bool>,
    ) -> Result<crate::port::outbound::StoredCalendar, CalendarRefusal>;

    fn delete_calendar(&self, id: &str) -> Result<crate::port::outbound::StoredCalendar, CalendarRefusal>;

    /// The Events of the days `from` up to, not including, `until` in the place's zone; None for the next
    /// `calendar.days` days.
    fn events(
        &self,
        days: Option<(NaiveDate, NaiveDate)>,
    ) -> Result<Vec<crate::port::outbound::ListedEvent>, crate::port::outbound::StoreError>;

    fn create_event(&self, input: &EventInput)
    -> Result<crate::port::outbound::ListedEvent, CalendarRefusal>;

    fn edit_event(
        &self,
        id: &str,
        input: &EventInput,
    ) -> Result<crate::port::outbound::ListedEvent, CalendarRefusal>;

    fn delete_event(&self, id: &str) -> Result<crate::port::outbound::ListedEvent, CalendarRefusal>;
}

/// The calendars of an Extension that the user adds by address, as the ICS Extension's are (ADR 0077). The address is
/// secret: nothing here returns it.
#[async_trait]
pub trait CalendarAddresses: Send + Sync {
    /// Each calendar's id and name.
    fn list(&self) -> Result<Vec<(String, String)>, crate::port::outbound::StoreError>;

    /// Adds one and starts a Sync. Refused as `Invalid` for a blank name or an address that is not https.
    async fn add(&self, name: &str, address: &str) -> Result<(String, String), CalendarRefusal>;

    /// Removes one and starts a Sync.
    async fn remove(&self, id: &str) -> Result<(String, String), CalendarRefusal>;
}

/// One hit of a mail search, as the Mail tab lists it (ADR 0034). `date` is the header text Gmail returned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailSummary {
    pub id: String,
    /// Empty when the Connector does not say.
    pub thread_id: String,
    pub from: String,
    pub subject: String,
    pub date: String,
    pub snippet: String,
}

/// One page of a mail search. `next` asks for the page after it. `capped` is true when the search has more mails than
/// the Mail tab ever reads: it stops at the [`MAIL_CAP`] most recent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailSearch {
    pub messages: Vec<MailSummary>,
    pub next: Option<String>,
    pub capped: bool,
}

/// The most mails one search of the Mail tab reads, newest first.
pub const MAIL_CAP: u32 = 200;

#[derive(Debug, thiserror::Error)]
pub enum MailAssistError {
    #[error(transparent)]
    Unavailable(#[from] MailAssistUnavailable),
    #[error(transparent)]
    Store(#[from] super::outbound::StoreError),
    /// The drafts are at their cap; a new draft is refused, and none is deleted to make room.
    #[error("the drafts are at their cap")]
    DraftsFull,
    /// The mail has a draft already, and `create_draft` does not replace it.
    #[error("the mail has a draft already")]
    DraftExists,
    /// The verdict flags the mail for spam or phishing or for assistant instructions, so no proposal is made (ADR 0066).
    #[error("the verdict flags the mail")]
    Flagged,
}

/// The user's saved draft reply to a mail. The sweeper deletes it after `kept_until`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailDraft {
    pub body: String,
    pub kept_until: DateTime<Utc>,
}

/// What is stored for one mail, each part None when there is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredAssist {
    pub summary: Option<String>,
    pub verdict: Option<MailVerdict>,
    pub draft: Option<MailDraft>,
    pub proposal: Option<MailProposal>,
    /// The last failure of the summary or the verdict that is not stored (PER-151).
    pub summary_failure: Option<MailAssistFailure>,
    pub verdict_failure: Option<MailAssistFailure>,
}

/// The summary, the verdict and the draft reply of one mail, for the reading pane (ADR 0038). None in an Ok: no such
/// mail.
#[async_trait]
pub trait MailAssist: Send + Sync {
    /// What is stored for the mail. No mailbox call and no model call.
    async fn stored(&self, mail_id: &str) -> Result<StoredAssist, MailAssistError>;

    /// The stored summary of the mail, or one the model writes now and that is stored.
    async fn summary(&self, mail_id: &str) -> Result<Option<String>, MailAssistError>;

    /// The stored verdict, or one the detector gives now and that is stored.
    async fn verdict(&self, mail_id: &str) -> Result<Option<MailVerdict>, MailAssistError>;

    /// A reply the model writes now: a new one, or a rewrite of `current` as `instruction` asks. Never stored.
    async fn draft_revision(
        &self,
        mail_id: &str,
        current: Option<&str>,
        instruction: Option<&str>,
    ) -> Result<Option<String>, MailAssistError>;

    /// The stored proposal of one act for the mail, or one the model makes now, outside any Session, and that is
    /// stored (ADR 0066). Never prefetched.
    async fn propose(&self, mail_id: &str) -> Result<Option<MailProposal>, MailAssistError>;

    /// Stores the user's draft for a mail. A new draft at the cap is refused; a draft that exists is replaced.
    async fn save_draft(&self, mail_id: &str, body: &str) -> Result<Option<MailDraft>, MailAssistError>;

    /// Stores a draft only for a mail that has none (`DraftExists` otherwise); the cap refuses as for `save_draft`.
    async fn create_draft(&self, mail_id: &str, body: &str) -> Result<Option<MailDraft>, MailAssistError>;

    /// Deletes the draft of the mail only when its text is `body`, in one step: a draft saved a moment ago stays.
    async fn delete_draft_if(&self, mail_id: &str, body: &str) -> Result<(), StoreError>;

    /// Deletes the draft of the mail, if there is one.
    async fn delete_draft(&self, mail_id: &str) -> Result<(), StoreError>;

    /// A page of the mails with a saved draft, newest draft first, each with the headers Gmail returns for it and the
    /// draft as its snippet. A mail Gmail does not return is listed too, so its draft can be discarded. `after` is the
    /// `next` of the page before. Empty without Gmail, as a search is.
    async fn drafts(&self, after: Option<&str>) -> Result<MailSearch, StoreError>;

    /// Opens a new Session with the mail, and the saved draft if there is one, attached to its opening Message
    /// (ADR 0058). No model call.
    async fn discuss(&self, mail_id: &str) -> Result<Option<SessionId>, MailAssistError>;
}

/// A Gmail label; `kind` is `system` or `user`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailLabel {
    pub id: String,
    pub name: String,
    pub kind: String,
}

/// The Connector did not answer, or answered with something that is not mail. The text is fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the mailbox did not answer")]
pub struct MailUnavailable;

/// A mail account the Mail tab can show. `id` is the name of its Connector. The rest says what the account can do
/// besides searching and reading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailAccount {
    pub id: String,
    /// "Gmail", or the short name the user gave the account.
    pub name: String,
    pub address: Option<String>,
    pub labels: bool,
    pub archive: bool,
    pub spam: bool,
}

/// Why an account gave no list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MailListRefused {
    #[error(transparent)]
    Unavailable(#[from] MailUnavailable),
    /// The account does not do this search. The text is for the user: one of `MAIL_SEARCH_REFUSALS`.
    #[error("{0}")]
    Query(&'static str),
    /// The server of the account refused its password. The text is for the user.
    #[error("{}", super::outbound::MAIL_SIGN_IN_REFUSED)]
    SignIn,
}

/// The user's mailboxes as the Mail tab reads them (ADR 0034). Read-only; the model is not involved.
#[async_trait]
pub trait Mail: Send + Sync {
    /// False when the Gmail Connector is off; `labels` and `search` then answer empty.
    fn configured(&self) -> bool;

    /// The mail accounts, Gmail first.
    fn accounts(&self) -> Vec<MailAccount>;

    /// As `search`, in the mail account with this id. Unavailable for an account that is not there.
    async fn list(
        &self,
        account: &str,
        query: &str,
        after: Option<&str>,
    ) -> Result<MailSearch, MailListRefused>;

    async fn labels(&self) -> Result<Vec<MailLabel>, MailUnavailable>;

    /// A page of the mails in Gmail matching a Gmail search `query`, newest first, and never more than [`MAIL_CAP`] mails
    /// over all pages. A blank query lists the inbox. `after` is the `next` of the page before.
    async fn search(&self, query: &str, after: Option<&str>) -> Result<MailSearch, MailUnavailable>;

    /// From the account the id names. None when there is no such mail, or when it is Gmail's and Gmail is off.
    async fn message(&self, id: &str) -> Result<Option<MailMessage>, MailUnavailable>;
}

/// A change to the mailbox the user starts with a button in the Mail tab (ADR 0066).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MailAct {
    /// Removes the INBOX label.
    Archive,
    /// Adds the INBOX label: Undo after Archive, and Move to inbox.
    Unarchive,
    /// Moves the mail to Spam (ADR 0078). Offers once and deny only.
    ReportSpam,
    /// Moves a mail in Spam back to the inbox: Undo after Report spam, and Not spam.
    UnreportSpam,
}

impl MailAct {
    /// The Gmail Connector's tool for the act.
    pub fn tool(self) -> &'static str {
        match self {
            MailAct::Archive => "archive_message",
            MailAct::Unarchive => "unarchive_message",
            MailAct::ReportSpam => "report_spam",
            MailAct::UnreportSpam => "unreport_spam",
        }
    }
}

/// Why a button act does not offer Always: the stored verdict flags the mail or its sender check failed, or the mail
/// has no verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlwaysWithheld {
    Flagged,
    Unchecked,
    /// The act never offers always, whatever the verdict says (ADR 0078).
    Never,
}

/// What the user is asked to approve for a button act: the exact request and the choices the backend offers for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailActRequest {
    pub connector: String,
    pub tool: String,
    pub arguments: String,
    pub offered: Vec<ApprovalChoice>,
    pub always_withheld: Option<AlwaysWithheld>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MailActOutcome {
    /// The call was sent: under the user's choice, or under an Always the button holds.
    Done(MailActRequest),
    /// The user must choose. Nothing was stored or sent.
    ApprovalNeeded(MailActRequest),
    /// The user denied. Nothing was sent.
    Denied(MailActRequest),
    /// The choice is not one the backend offers for this mail. Nothing was stored or sent.
    NotOffered,
    /// The call failed after its Disclosure was written: the change may have been made.
    Failed,
    /// The Connector refused the call, such as Move to inbox of a mail in Trash. Its Disclosure stays; nothing changed.
    Refused,
    /// The server of the account refused its password. The Disclosure stays; nothing changed.
    SignInRefused,
    /// Gmail is not connected, or the id is not a mail id. Nothing was stored or sent.
    Unavailable,
    /// Not spam for a mail that is not in Spam. Nothing was asked, stored or sent (ADR 0078).
    NotInSpam,
    /// Only for Inform: the mail is in no run.
    NotInRun,
    /// Only for Inform: the row, the verdict or the note does not allow it, or the note changed. Nothing was sent.
    NotAllowed,
    /// Only for Inform: the note or the text is not usable. Nothing was sent.
    Invalid,
    /// Only for the undo of Inform: the text cannot be removed (changed, removed, or the note is over 24 kB). The
    /// record is dropped and nothing was sent; the request shows the note the text stays in.
    TextStays(MailActRequest),
}

/// Inform of the Mail Inbox Run Report and its undo (ADR 0081): text added to a Vault note, and taken out again. Each
/// is a button act of the Vault with its own Approval, Once only. No pending Approval is stored: a request with a
/// choice is the user's answer, and the backend decides again what it offers.
#[async_trait]
pub trait MailInforms: Send + Sync {
    /// Adds `text` at the end of the note `note`, or makes the note when it does not exist, after the user chose Once.
    async fn inform(
        &self,
        mail_id: &str,
        note: &str,
        text: &str,
        choice: Option<ApprovalChoice>,
    ) -> Result<MailActOutcome, StoreError>;

    /// Takes the text Inform wrote out of the note again: moves a note Inform made to `.trash/` while its text is
    /// unchanged, else removes the text from the note.
    async fn undo(&self, mail_id: &str, choice: Option<ApprovalChoice>)
    -> Result<MailActOutcome, StoreError>;
}

/// The acts on a mail in the Mail tab, in the mail account the id names (ADR 0066, ADR 0078). No pending Approval is stored: each request decides again
/// what is offered, and a request with a choice is the user's answer.
#[async_trait]
pub trait MailActs: Send + Sync {
    async fn act(
        &self,
        mail_id: &str,
        act: MailAct,
        choice: Option<ApprovalChoice>,
    ) -> Result<MailActOutcome, StoreError>;
}

/// One row of the Mail Inbox Run Report: a mail a run took, with what Gmail returns for it now. `found` is false
/// when Gmail did not return the mail: `from` and `subject` are then empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InboxRow {
    pub mail_id: String,
    pub run_id: i64,
    pub from: String,
    pub subject: String,
    pub date: String,
    pub found: bool,
    pub state: InboxRowState,
    /// Set for a `Proposed` row, in the order the report offers them: Waiting-for, the Task, Archive, or Keep when
    /// nothing else fits. The reason is empty for spam or phishing.
    pub proposals: Vec<MailProposal>,
    /// The acts the user applied from the report and not yet undone: the Tasks made (ADR 0076).
    pub applied: Vec<ProposedAct>,
    /// The verdict flags the mail as spam or phishing: the row offers Archive only.
    pub spam: bool,
    /// Why a `NoVerdict` row has none, when a failure is stored.
    pub failure: Option<MailFailureCause>,
    pub closed_as: Option<InboxRowClosed>,
    /// The note Inform added its text to, while Inform is applied (ADR 0081).
    pub inform_note: Option<String>,
}

/// The Mail Inbox Run Report (ADR 0074): the latest run, and its rows with the open rows of earlier runs, oldest
/// first. `open` counts the rows that no act or Skip closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InboxReport {
    pub run: InboxRun,
    pub rows: Vec<InboxRow>,
    pub open: usize,
    /// A run is going now. Its rows appear as it takes them.
    pub running: bool,
}

/// Why a run did not start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunRefusal {
    /// Another run is going.
    Running,
    /// The Mail Inbox Run feature is off.
    Off,
    /// A reply is running.
    Turn,
    /// The model server refused for memory.
    Memory,
    /// Gmail is not connected, or did not answer.
    Mailbox,
}

impl RunRefusal {
    /// The code for the client, and its words: the one place both inbound adapters take them from.
    pub fn code_and_text(self) -> (&'static str, &'static str) {
        match self {
            Self::Running => ("mail-run-running", "No run started: a run is going."),
            Self::Off => ("mail-run-off", "No run started: the Mail inbox run is off."),
            Self::Turn => ("mail-run-turn", "No run started: a reply is running."),
            Self::Memory => ("mail-run-memory", "No run started: the model server is out of memory."),
            Self::Mailbox => ("mail-run-mailbox", "No run started: Gmail is off or did not answer."),
        }
    }
}

/// The Mail Inbox Run (ADR 0074): a pass over a batch of inbox mail that proposes and changes nothing.
#[async_trait]
pub trait MailInboxRuns: Send + Sync {
    /// Starts a run in the background and answers at once; `running` and the report show how it goes. A run with no
    /// mail to take ends at once and leaves no run row.
    async fn run_now(&self) -> Result<Result<(), RunRefusal>, StoreError>;

    /// One wake of the background task: starts a run when a set hour has passed since the last scheduled one, and
    /// waits for it to end. Does nothing while a run is going or the feature is off.
    async fn wake(&self);

    /// Whether a run is going.
    fn running(&self) -> bool;

    /// None before the first run that took a mail, and while the first run goes.
    async fn report(&self) -> Result<Option<InboxReport>, StoreError>;

    /// Marks the row of the mail as kept or skipped. Sends nothing to Gmail. False: the mail is in no run.
    async fn close(&self, mail_id: &str, closed: InboxRowClosed) -> Result<bool, StoreError>;

    /// Whether the user gave the standing Approval for the Gmail label "Assistant" on the mails a run takes (ADR 0075).
    fn labelling(&self) -> Result<bool, StoreError>;

    /// Stores that standing Approval, unless it is stored already.
    fn label_on(&self) -> Result<(), StoreError>;

    /// Takes that standing Approval back. Labels already put on stay.
    fn label_off(&self) -> Result<(), StoreError>;
}

/// A Task to make from a Proposal of the report: the user's title and due day, after any change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProposedTask {
    /// `Task` or `WaitingFor`; `Reply` for the draft the run wrote (the title and day are not read).
    pub act: ProposedAct,
    pub title: String,
    pub due: Option<chrono::NaiveDate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyOutcome {
    Applied,
    /// The mail is in no run.
    NotInRun,
    /// The row has no Proposal to apply (it instructs the assistant, or no check passed), or its acts were applied
    /// already: Undo all comes first. Also a row the user kept, skipped or that is gone.
    Refused,
    /// No Task, a blank title, or an act that makes no Task. Nothing was made.
    Blank,
    /// A Task could not be made. Those made before it are removed again and the row stays open.
    Failed,
    /// The set holds a Reply and the drafts are at their cap: the whole set is refused, nothing was made and no draft was
    /// deleted, and the row stays open (ADR 0083).
    DraftsFull,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UndoOutcome {
    Undone,
    NotInRun,
    /// A Task is in an archived Project, where it cannot be deleted: the user brings the Project back first. Those
    /// removed before it stay removed; the others stay recorded.
    ProjectArchived,
    /// A Task could not be removed. Those removed stay removed; the others stay recorded for another try.
    Failed,
    /// A Task is a Linked Task or its create waits for a Connector: it was left as it is, so no delete reaches the
    /// Connector. The others were removed and the row stays applied; the user deletes the Task in Tasks and tries again.
    Linked,
}

/// Apply and Undo all of the Mail Inbox Run Report (ADR 0076): the Tasks of the Proposals the user ticked. Archive is
/// not part of it: it is a button act of `MailActs` with its own Approval, and the client sends it after Apply.
#[async_trait]
pub trait MailRunActs: Send + Sync {
    /// Makes one local Task for each of `tasks` in no Project, linked to the mail, and closes the row as applied
    /// unless the mail was archived. Nothing is made unless every title is usable.
    async fn apply(&self, mail_id: &str, tasks: &[ProposedTask]) -> Result<ApplyOutcome, StoreError>;

    /// Removes every Task made for the mail, also one the user changed since, and opens an applied row again.
    async fn undo(&self, mail_id: &str) -> Result<UndoOutcome, StoreError>;
}

/// Where the Vault in use comes from (ADR 0037): chosen in the client, or the configuration, or neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VaultSource {
    Saved,
    Configuration,
    None,
}

/// The Vault as the settings show it. `path` is the folder as the user or the configuration gave it, None when the
/// Vault is off. `available` is true when that folder exists now, so the model is offered the Vault's tools.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultView {
    pub path: Option<String>,
    pub writable_folder: String,
    pub source: VaultSource,
    pub available: bool,
}

/// Why a Vault was not saved. The text says which rule, for the client to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VaultRefusal {
    /// The path is not an existing folder.
    NotAFolder,
    /// The writable folder is not a folder inside the Vault.
    WritableFolder(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VaultChange {
    Changed(VaultView),
    Refused(VaultRefusal),
}

/// The user's choice of Vault (ADR 0037), for the settings and the setup.
#[async_trait]
pub trait VaultSettings: Send + Sync {
    async fn vault(&self) -> Result<VaultView, StoreError>;

    /// Saves the Vault at `path`, with the folder inside it the assistant writes in (`Assistant` when None). A blank
    /// path saves the Vault as off, also when the configuration names one.
    async fn choose(&self, path: &str, writable_folder: Option<&str>) -> Result<VaultChange, StoreError>;

    /// Forgets the saved choice, so the configuration's Vault is used again.
    async fn forget(&self) -> Result<VaultView, StoreError>;
}

/// Where Rounds stand (ADR 0040): whether they are on, the last Round, when the next is due, whether it is the quiet
/// hours now, and the newest Latest developments, with whether they are still current.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundStatus {
    pub enabled: bool,
    pub last: Option<Round>,
    pub next_due_at: Option<DateTime<Utc>>,
    pub quiet: bool,
    pub brief: Option<RoundBrief>,
    pub brief_current: bool,
}

/// What came of a request to run a Round.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoundRun {
    Ran(Round),
    Skipped(Skip),
}

/// Rounds, for the client (ADR 0040).
#[async_trait]
pub trait Rounds: Send + Sync {
    async fn status(&self) -> Result<RoundStatus, StoreError>;

    /// Runs a Round now. It ignores the switch, the interval, the idle time and the quiet hours, and still gives way
    /// to a turn.
    async fn run(&self) -> Result<RoundRun, StoreError>;

    /// The Scheduled Tasks (ADR 0080): the built-in "One thing off the list", then those the user wrote, oldest first, each with its newest run and its line for the
    /// Features page.
    async fn tasks(&self) -> Result<Vec<TaskStatus>, StoreError>;

    /// Stores a new task. `at` is a time on the user's clock: when a one-off runs, and when a repeating task runs
    /// first, or next after now when it has passed; a repeating task without one runs first a full hour, day or week
    /// from now. None, and nothing stored, for a one-off whose time has passed.
    async fn add_task(&self, task: NewScheduledTask) -> Result<Option<ScheduledTask>, StoreError>;

    /// False, and nothing changed, while a Round or a task runs.
    async fn delete_task(&self, id: ScheduledTaskId) -> Result<bool, StoreError>;

    /// Changes what `change` holds. A repeating task switched on moves to its next time after now, or to a full step
    /// from now when it has none: switching a task on never runs it at once. A new schedule is taken as creating the task takes it: the task is due at its new time, and
    /// a mail trigger with another query, or a task that becomes or stops being one, looks at the mail afresh.
    async fn change_task(&self, id: ScheduledTaskId, change: TaskChange) -> Result<TaskChanged, StoreError>;

    /// Runs the task now, as `run` does a Round. None when there is no such task.
    async fn run_task(&self, id: ScheduledTaskId) -> Result<Option<Result<TaskRun, Skip>>, StoreError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskStatus {
    pub task: ScheduledTask,
    pub line: String,
    /// When it is due next, on the user's clock.
    pub next_local: Option<NaiveDateTime>,
    pub last: Option<TaskRun>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewScheduledTask {
    pub name: Option<String>,
    pub prompt: String,
    pub trigger: Trigger,
    pub at: Option<NaiveDateTime>,
    pub wait_for_idle: bool,
    pub scope: Vec<String>,
}

/// A change to a Scheduled Task: each part that is Some replaces what the task holds. `name` Some(None) clears it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskChange {
    pub name: Option<Option<String>>,
    pub prompt: Option<String>,
    pub enabled: Option<bool>,
    pub schedule: Option<TaskSchedule>,
    pub wait_for_idle: Option<bool>,
    pub scope: Option<Vec<String>>,
}

/// When a task runs: its trigger and, for a time trigger, the time on the user's clock it runs at or first runs at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskSchedule {
    pub trigger: Trigger,
    pub at: Option<NaiveDateTime>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskChanged {
    Changed,
    /// Nothing changed: a Round or a task runs.
    Busy,
    /// Nothing changed: the new schedule runs once, at a time that has passed.
    Passed,
}

/// What the last Sync did, for the settings page. Kept in memory, not stored.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncStatus {
    pub synced_at: Option<DateTime<Utc>>,
    /// Fixed text, such as "Acme did not answer." Never text from the Connector.
    pub problem: Option<String>,
    /// Deletes that the Connector named and this Sync left for the next one.
    pub deletes_waiting: usize,
    /// A Sync is requested or under way.
    pub running: bool,
}

/// A value the user enters beside the token (ADR 0093), and what is stored for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountValue {
    pub key: &'static str,
    pub label: &'static str,
    pub note: &'static str,
    pub value: Option<String>,
}

/// A task Extension as the settings show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncView {
    pub extension: ExtensionDescription,
    /// Whether a token is stored for the Extension (ADR 0051), and all of `account`; the token is never in a view.
    /// False: the client then offers no connect.
    pub token_set: bool,
    /// Empty for an Extension that needs no more than a token.
    pub account: Vec<AccountValue>,
    pub settings: ExtensionSettings,
    pub status: SyncStatus,
    /// Every project at the Connector, kept or not, by name.
    pub projects: Vec<RemoteProject>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncChange {
    Saved(Box<SyncView>),
    /// No task Extension has this id.
    UnknownExtension,
    NoToken,
    NotConnected,
    /// The Extension is connected: a stored token cannot be replaced or removed.
    Connected,
    Invalid,
    /// The token or a value of the account is refused, or missing, in words.
    InvalidAccount {
        key: &'static str,
        reason: String,
    },
    /// Linked Tasks of the account before are still here, and their ids mean something else at another one.
    AccountInUse,
    /// A project that has a local Project is no longer kept, and the answer for its Tasks is missing. Nothing was
    /// saved.
    ChoiceNeeded,
}

/// The user's controls for the task Extensions and their Syncs (ADR 0047). The model has none of them. Each call
/// names the Extension by its id; one that is not registered answers `UnknownExtension` or None.
#[async_trait]
pub trait TaskSync: Send + Sync {
    /// Every registered task Extension, also one with no token.
    async fn list(&self) -> Result<Vec<SyncView>, StoreError>;

    /// Stores the user's answer as the standing Approval and starts a Sync.
    async fn connect(&self, extension: &str) -> Result<SyncChange, StoreError>;

    /// Removes the answer. No Sync runs after it. The kept projects, the interval and the Linked Tasks stay. Nothing
    /// of another Extension changes.
    async fn disconnect(&self, extension: &str) -> Result<Option<SyncView>, StoreError>;

    /// Saves the kept projects and the interval and starts a Sync. When the kept projects changed, the point is
    /// cleared first so that Sync reads everything. Invalid for an interval outside 1 to 1440. A project that has a
    /// local Project and is no longer kept needs `unkept`: its Tasks stay as Tasks that are not linked, or go with
    /// the Project. Nothing is sent to the Connector either way.
    async fn save(
        &self,
        extension: &str,
        kept: Kept,
        interval_minutes: u32,
        unkept: Option<Unkept>,
    ) -> Result<SyncChange, StoreError>;

    /// Stores the token for the Extension, trimmed (ADR 0051). Invalid for a blank one. Connected while the Extension is
    /// connected. The token is never read back out through this port.
    async fn set_token(&self, extension: &str, token: &str) -> Result<SyncChange, StoreError>;

    /// Stores values of the account and the token as one change, by key; one left out stays as it is. Another account
    /// needs its token in the same call, so a stored token never goes to an account it was not given for. Waits for a
    /// Sync under way. AccountInUse while Linked Tasks of the account before are here. Connected while connected.
    async fn set_account(
        &self,
        extension: &str,
        values: &[(String, String)],
        token: Option<&str>,
    ) -> Result<SyncChange, StoreError>;

    /// Removes the Extension's token, and its account unless Linked Tasks still belong to it, also for one the build no longer registers. Connected while connected.
    async fn remove_token(&self, extension: &str) -> Result<SyncChange, StoreError>;

    /// Starts a Sync now, for the user's button and after a change to a Linked item of this Extension.
    async fn run_now(&self, extension: &str) -> Result<Option<SyncView>, StoreError>;

    /// Erases the local copy of what the Extension brought in (ADR 0069): its linked Projects, Linked Tasks and linked
    /// Subtasks, and the projects it listed. Nothing is sent to the Connector, which keeps everything. A Task of the
    /// user's own in a linked Project stays, in no Project. The token, the kept projects and the interval stay.
    /// Connected while connected: the next Sync would bring the copy back.
    async fn remove_local(&self, extension: &str) -> Result<SyncChange, StoreError>;
}

/// The Delegations and what a new one can choose from (ADR 0103).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelegationsView {
    /// The Feature's switch.
    pub on: bool,
    pub agents: Vec<Agent>,
    pub folders: Vec<String>,
    /// Newest first.
    pub delegations: Vec<Delegation>,
}

/// What the agent said and did so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelegationProgress {
    pub steps: Vec<Step>,
    /// The command that opens the agent's own session, once it ended and has one.
    pub resume: Option<String>,
}

/// Why nothing was started, stored or deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelegationRefusal {
    /// The Feature is off.
    Off,
    /// The agent is not known or not on this machine.
    Agent,
    /// The folder is not one the user listed.
    Folder,
    /// The Brief is blank or too long.
    Brief,
    NotFound,
    /// It was started already.
    NotADraft,
    /// It waits or works: stop it first.
    Active,
}

/// The work the user hands to external agents (ADR 0103).
#[async_trait]
pub trait Delegations: Send + Sync {
    async fn view(&self) -> Result<DelegationsView, StoreError>;

    /// None for an unknown one.
    async fn progress(&self, id: DelegationId) -> Result<Option<DelegationProgress>, StoreError>;

    /// Stores a draft. Nothing leaves the machine: the user reads it in the Agents view, chooses the agent and the folder
    /// there, and starts it. `source` says what proposed it, such as the name of a Matter.
    async fn propose(
        &self,
        brief: &str,
        source: Option<&str>,
    ) -> Result<Result<Delegation, DelegationRefusal>, StoreError>;

    /// The user's Approval, Once, of this draft with exactly this agent, folder and Brief. Only a control the user presses
    /// may call it, never the model.
    async fn start(
        &self,
        id: DelegationId,
        agent: &str,
        folder: &str,
        brief: &str,
    ) -> Result<Result<Delegation, DelegationRefusal>, StoreError>;

    /// Stops one that waits or works. What the agent changed stays on its branch. One that ended stays as it is.
    async fn stop(&self, id: DelegationId) -> Result<Result<Delegation, DelegationRefusal>, StoreError>;

    /// Deletes a draft or one that ended. Its branch stays.
    async fn delete(&self, id: DelegationId) -> Result<Result<(), DelegationRefusal>, StoreError>;
}

/// The user's list of Matters (ADR 0102).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MattersView {
    /// The switch of the Feature.
    pub on: bool,
    /// The open ones, the most pressing first, then the closed ones, the last closed first.
    pub matters: Vec<Matter>,
    pub last: Option<MatterSweep>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatterChange {
    Changed(Box<Matter>),
    Unknown,
    /// Only an open Matter is answered or dismissed, and only a dismissed one is put back.
    WrongState,
    /// The answer names no option of the Matter and holds no text, or too much, or lacks the message or the day that
    /// its option needs.
    Invalid,
    /// The act or the source refused, in words for the user. The Matter stays open.
    Refused(String),
}

/// When the Event of an option is: days or wall times, as in [`EventInput`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatterEvent {
    pub start: String,
    pub end: String,
    pub all_day: bool,
}

/// Decisions the user has to make, found by the assistant or asked by a `DecisionSource` (ADR 0102).
#[async_trait]
pub trait Matters: Send + Sync {
    async fn view(&self) -> Result<MattersView, StoreError>;

    /// Stores the answer, does the act of the option, and hands it to where the work is. `event` is for an option that
    /// plans an Event.
    async fn answer(
        &self,
        id: MatterId,
        answer: MatterAnswer,
        event: Option<MatterEvent>,
    ) -> Result<MatterChange, StoreError>;

    /// The message the model writes for an option that keeps one, for the user to read and change. Stores nothing.
    async fn message(
        &self,
        id: MatterId,
        option: usize,
        words: Option<&str>,
    ) -> Result<Result<String, MatterChange>, StoreError>;

    /// Needs no decision: closed, and not raised again until one of its items changes.
    async fn dismiss(&self, id: MatterId) -> Result<MatterChange, StoreError>;

    /// Puts a dismissed Matter back on the list.
    async fn reopen(&self, id: MatterId) -> Result<MatterChange, StoreError>;

    /// Looks for Matters now. It ignores the switch, the interval, the idle time and the quiet hours, and still gives
    /// way to a turn.
    async fn sweep(&self) -> Result<Result<MatterSweep, Skip>, StoreError>;
}
