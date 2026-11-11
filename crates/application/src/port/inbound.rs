//! The use cases the inbound adapters drive: the HTTP API, the reply stream and the server-rendered pages.

use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use pa_domain::audit::AuditPage;
use pa_domain::calendar::CalendarEvent;
use pa_domain::connector::{ApprovalChoice, Disclosure, PendingApproval, StandingApproval};
use pa_domain::egress::BlockedCall;
use pa_domain::model::{
    ApprovalId, ClientGroupRef, DisclosureId, Fact, FactId, MessageId, Relation, RelationId, Session,
    SessionId, UserMessage,
};

use crate::port::outbound::{MemoryShortfall, ModelError, ModelSwitch, ServedModels, StoreError};

/// A batch of Messages from the user. At most one of `session_id` and `client_group_ref`: neither mints a Session
/// for the batch; a client group ref maps every batch with that ref to one Session (ADR 0011).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendMessages {
    pub session_id: Option<SessionId>,
    pub client_group_ref: Option<ClientGroupRef>,
    pub messages: Vec<UserMessage>,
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
}

/// What came of the user asking for a failed reply again (ADR 0028).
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

/// Whether the model server has memory for the model (ADR 0028). `shortfall` is set while the last model call was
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
}

/// A Session as the session list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionListItem {
    pub id: SessionId,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub thread: Option<String>,
    pub title: Option<String>,
}

#[async_trait]
pub trait Sessions: Send + Sync {
    /// The user opens a Session. An Onboarding Session starts with the opening Message.
    async fn open(&self, onboarding: bool) -> Result<SessionView, StoreError>;

    /// Stores the batch and queues its reply.
    async fn send(&self, command: SendMessages) -> Result<SendOutcome, StoreError>;

    /// Queues the reply to `answers` again, after it failed (ADR 0028). Only the Messages among them that are still
    /// unanswered and wait on no Approval are answered.
    async fn retry(&self, id: &SessionId, answers: &[MessageId]) -> Result<RetryOutcome, StoreError>;

    async fn get(&self, id: &SessionId) -> Result<Option<SessionView>, StoreError>;

    /// Every Session with a Message from the user, newest first.
    async fn list(&self) -> Result<Vec<SessionListItem>, StoreError>;

    /// Only the user closes a Session (ADR 0011). Closing twice keeps the first close time and consolidates once.
    async fn close(&self, id: &SessionId) -> Result<Option<SessionView>, StoreError>;

    /// The Audit Export: every Session, Thread and Subject as linked pages.
    async fn audit(&self) -> Result<Vec<AuditPage>, StoreError>;
}

/// A voice note from the user's phone (ADR 0034): one Braindump, with the capture id and the capture time the device
/// gave it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceNote {
    pub message_id: MessageId,
    pub authored_at: DateTime<Utc>,
    pub content: VoiceNoteContent,
}

/// What the phone sends of a voice note: the audio for the laptop to transcribe, or the transcript the phone made
/// itself when the user chose transcription on the phone (ADR 0035).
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
}

/// Voice notes as the phone sends them (ADR 0034).
#[async_trait]
pub trait VoiceNotes: Send + Sync {
    /// Transcribes the audio, unless the phone sent its own transcript, and stores the transcript as a Braindump
    /// Message. A repeated `message_id` is stored
    /// once (ADR 0010).
    async fn receive(&self, note: VoiceNote) -> Result<VoiceNoteOutcome, StoreError>;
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

/// The model switcher (ADR 0024).
#[async_trait]
pub trait Models: Send + Sync {
    async fn list(&self) -> Result<ServedModels, ModelError>;

    async fn switch(&self, name: &str) -> Result<ModelSwitch, ModelError>;

    /// Whether the model server has memory for the model, and how much background work waits for it (ADR 0028).
    async fn health(&self) -> Result<ModelHealth, StoreError>;
}

/// The Notebook (ADR 0025).
#[async_trait]
pub trait Notebook: Send + Sync {
    /// The pages as one Markdown page for reading outside Obsidian, links shown as page names.
    async fn read(&self) -> Result<String, StoreError>;

    /// Reads Page edits back and writes every page whose sources changed; returns when it is done.
    async fn update(&self);
}

/// The coming events as a client lists them (ADR 0023), in `zone`. `events` is None while no read has worked yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Upcoming {
    pub configured: bool,
    pub zone: Tz,
    pub events: Option<Vec<CalendarEvent>>,
}

/// The user's calendar as the clients show it (ADR 0023).
#[async_trait]
pub trait CalendarEvents: Send + Sync {
    /// The events of the configured days from now, soonest first.
    async fn upcoming(&self) -> Upcoming;
}
