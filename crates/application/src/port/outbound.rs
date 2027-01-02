//! What the core needs from the world. Storage ports are synchronous: the store is a local SQLite file and one
//! write is short. The model port is async: it is the only one that crosses a network (ADR 0002).

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use pa_domain::attachment::{Attachment, DocumentFormat};
use pa_domain::calendar::CalendarEvent;
use pa_domain::connector::{
    ApprovalChoice, ConnectorTool, Disclosure, ModelTool, PendingApproval, StandingApproval, ToolCall,
    ToolExchange,
};
use pa_domain::consolidation::ThreadSummaryPrompt;
use pa_domain::context::{Context, SessionState};
use pa_domain::delegation::{Agent, Delegation, Step, StepKind};
use pa_domain::egress::BlockedCall;
use pa_domain::extraction::{ExtractionPrompt, ExtractionReply};
use pa_domain::mail::{
    AppliedAct, AppliedDraft, AppliedInform, InboxRowClosed, InboxRun, InboxRunMail, InboxRunOrigin,
    MailAssistEntry, MailAssistFailure, MailAssistKind, MailAssistRun, MailFailureCause, MailPrompt,
    MailProposal, MailRunOutcome, MailVerdict, VerdictReply,
};
use pa_domain::matter::{DraftMatter, Matter, MatterAnswer, MatterPrompt, SeenItem};
use pa_domain::model::{
    ApprovalId, AssistantMessage, AttachmentId, ClientGroupRef, ConnectorExchange, DelegationId,
    DisclosureId, Fact, FactId, Message, MessageId, ProjectId, Relation, RelationId, ScheduledTaskId,
    Session, SessionId, SubtaskId, TaskId, Thread, ThreadId, ThreadSummary,
};
use pa_domain::notebook::PagePrompt;
use pa_domain::recall::ChoicePrompt;
use pa_domain::round::{BriefReply, NoteTask, Round, RoundBrief, RoundPrompt, ScheduledTask, TaskRun};
use pa_domain::tasks::{
    Completion, ExtensionSettings, Fields, NewTask, Notice, PendingChange, Project, RemoteProject,
    RemoteTask, Replaced, Subtask, Task, TaskChange, TaskChanges,
};
use pa_domain::vault::{ConflictedNote, Vault, VaultChoice, VaultNote};

use crate::feature::{Outcome, SecretSource};
use crate::transcription::SpeechModel;

/// A store failed. The text names the operation and the cause, never stored Personal Data.
#[derive(Debug, thiserror::Error)]
#[error("store: {0}")]
pub struct StoreError(pub String);

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    /// The model answered the Extraction turn, but its output does not parse. Running it again is a later decision
    /// (ADR 0015).
    #[error("the model's Extraction output does not parse")]
    UnparseableExtraction,
    /// The model server did not answer, or answered with a failure. The text holds a status or a cause, never a
    /// body, which can carry model output (threat model, logging requirement 1).
    #[error("model: {0}")]
    Failed(String),
    /// The model server had no room to load the model (oMLX answers 507, ADR 0052). `model` is the model the call
    /// named, when it named one; the sizes are the server's, in GB, when it gave them. Numbers only: the text they
    /// came in is never kept.
    #[error("model: no memory to load {}", model.as_deref().unwrap_or("the model"))]
    OutOfMemory { model: Option<String>, model_gb: Option<f64>, ceiling_gb: Option<f64> },
}

impl ModelError {
    pub fn is_out_of_memory(&self) -> bool {
        matches!(self, Self::OutOfMemory { .. })
    }
}

/// A model the model server could not load for lack of memory, as the user is shown it (ADR 0052). `fits` are the
/// served models whose size, learned from an earlier refusal, is under the ceiling; `size_unknown` are the served
/// models whose size the backend has not learned. Neither lists `model`.
#[derive(Clone, Debug, PartialEq)]
pub struct MemoryShortfall {
    pub model: String,
    pub model_gb: Option<f64>,
    pub ceiling_gb: Option<f64>,
    pub fits: Vec<String>,
    pub size_unknown: Vec<String>,
    pub at: DateTime<Utc>,
}

/// How much memory each served model needs and the ceiling it must fit under, as the model server estimates them
/// before loading anything (ADR 0052). In GB.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelSizes {
    pub ceiling_gb: Option<f64>,
    pub sizes: HashMap<String, f64>,
}

/// Why a reply failed, as far as the user is told.
#[derive(Clone, Debug, PartialEq)]
pub enum ReplyFailure {
    OutOfMemory(MemoryShortfall),
    /// The user stopped the reply.
    Cancelled,
    Other,
}

pub trait FactStore: Send + Sync {
    /// Stores the Fact. Fails when a Fact with the same id exists, when the Fact is inferred about a Relation, or
    /// when its Subject or the Relation it links to is not stored.
    fn save(&self, fact: &Fact) -> Result<(), StoreError>;

    fn find_by_id(&self, id: FactId) -> Result<Option<Fact>, StoreError>;

    /// At most `limit` current Facts whose Statement contains a content word of the query, best full-text match
    /// first. Nothing for a blank query. A match that scores below `min_score` is left out.
    fn search_by_keyword(&self, query: &str, limit: usize, min_score: f64) -> Result<Vec<Fact>, StoreError>;

    /// At most `limit` current Facts with an embedding, closest by cosine distance first, none further than
    /// `max_distance`.
    fn search_by_embedding(
        &self,
        embedding: &[f32],
        limit: usize,
        max_distance: f64,
    ) -> Result<Vec<Fact>, StoreError>;

    /// At most `limit` Facts, superseded ones included, whose Statement contains a content word of the query, best
    /// full-text match first. The find step of Erase searches with it (ADR 0013): a superseded Fact is still held.
    fn search_history_by_keyword(&self, query: &str, limit: usize) -> Result<Vec<Fact>, StoreError>;

    /// At most `limit` Facts with an embedding, superseded ones included, closest by cosine distance first, none
    /// further than `max_distance`.
    fn search_history_by_embedding(
        &self,
        embedding: &[f32],
        limit: usize,
        max_distance: f64,
    ) -> Result<Vec<Fact>, StoreError>;

    /// At most `limit` current Facts that have no embedding.
    fn find_current_without_embedding(&self, limit: usize) -> Result<Vec<Fact>, StoreError>;

    /// Stores the embedding of the Fact's Statement. Does nothing when the id is unknown.
    fn set_embedding(&self, id: FactId, embedding: &[f32]) -> Result<(), StoreError>;

    /// At most `limit` Facts of the Thread that are true now, newest first.
    fn find_current_by_thread(&self, thread_id: ThreadId, limit: usize) -> Result<Vec<Fact>, StoreError>;

    /// The Preferences that are true now, newest first.
    fn find_current_preferences(&self) -> Result<Vec<Fact>, StoreError>;

    /// The Backstory that is true now and that the user said or confirmed, newest first.
    fn find_current_backstory(&self) -> Result<Vec<Fact>, StoreError>;

    /// The Terms of the Thread's Lexicon that are true now, newest first.
    fn find_current_terms(&self, thread_id: ThreadId) -> Result<Vec<Fact>, StoreError>;

    /// The Facts extracted from the Messages, in any state, oldest first.
    fn find_by_messages(&self, message_ids: &[MessageId]) -> Result<Vec<Fact>, StoreError>;

    /// The Facts, in any state, whose Subject is one of the Relations or that link to one, oldest first.
    fn find_by_relations(&self, ids: &[RelationId]) -> Result<Vec<Fact>, StoreError>;

    /// The link Facts that are true now.
    fn find_current_links(&self) -> Result<Vec<Fact>, StoreError>;

    /// Closes the interval of a current Fact at `at`. The Fact stays in history.
    fn supersede(&self, id: FactId, at: DateTime<Utc>) -> Result<(), StoreError>;

    /// Replaces the Statement and its full-text entry in place; the old text is not kept (ADR 0014). Replaces the
    /// embedding with the one of the new text, or clears it.
    fn correct(&self, id: FactId, statement: &str, embedding: Option<&[f32]>) -> Result<(), StoreError>;

    /// Destroys the Fact, its full-text entry and its embedding (ADR 0001).
    fn erase(&self, id: FactId) -> Result<(), StoreError>;
}

/// A reply whose Extraction has not run (ADR 0015, Restart). For a long input, `chunks_done` chunks ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingExtraction {
    pub session_id: SessionId,
    pub reply_id: MessageId,
    pub chunks_done: usize,
}

/// A Session as the session list shows it, without its Messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedSession {
    pub id: SessionId,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub thread_id: Option<ThreadId>,
    pub title: Option<String>,
    pub last_activity_at: DateTime<Utc>,
}

pub trait SessionRepository: Send + Sync {
    fn find(&self, id: &SessionId) -> Result<Option<Session>, StoreError>;

    /// The Sessions with a Message from the user or a title, such as one a Scheduled Task posted in, newest first.
    fn listed(&self) -> Result<Vec<ListedSession>, StoreError>;

    fn all(&self) -> Result<Vec<Session>, StoreError>;

    /// The Session minted for this client group ref, with its Messages, or None when there is none.
    fn find_by_group_ref(&self, reference: &ClientGroupRef) -> Result<Option<Session>, StoreError>;

    /// Stores the Session, unless one with the same client group ref exists. Returns the id of the stored Session.
    fn open(&self, session: &Session) -> Result<SessionId, StoreError>;

    /// Stores the thread, title and close time of the changed Session; Messages change only through `append`.
    /// Returns the new Session, or None when the id is unknown.
    fn update(
        &self,
        id: &SessionId,
        change: &mut dyn FnMut(&mut Session),
    ) -> Result<Option<Session>, StoreError>;

    /// Appends the Messages whose id is not stored yet, and returns them. Appends nothing to an unknown Session.
    fn append(&self, id: &SessionId, messages: &[Message]) -> Result<Vec<Message>, StoreError>;

    /// Appends the reply with the Connector exchanges of its turn and records its Extraction as pending, in one
    /// write.
    fn append_reply(
        &self,
        id: &SessionId,
        reply: &AssistantMessage,
        exchanges: &[ToolExchange],
    ) -> Result<(), StoreError>;

    /// Records that the user stopped the reply to these user Messages of the Session (PER-192). They stay unanswered.
    fn interrupt(&self, id: &SessionId, messages: &[MessageId]) -> Result<(), StoreError>;

    /// Stores a new Session with its opening Message and one exchange on it, in one write: a mail the user attached
    /// with Discuss in chat (ADR 0058). No Extraction is recorded as pending.
    fn open_with_exchange(
        &self,
        session: &Session,
        opening: &AssistantMessage,
        exchange: &ToolExchange,
    ) -> Result<(), StoreError>;

    /// The Connector exchanges of the Session by the reply they led to, in the order they were made.
    fn exchanges(&self, id: &SessionId) -> Result<HashMap<MessageId, Vec<ConnectorExchange>>, StoreError>;

    /// Blanks what the exchanges of the reply that made `model_tool` with `arguments` hold of the result and the
    /// request (Erase of a Disclosure).
    fn erase_exchange_content(
        &self,
        reply_id: MessageId,
        model_tool: &str,
        arguments: &str,
    ) -> Result<(), StoreError>;

    /// Blanks, as `erase_exchange_content` does, the exchanges of every Session opened before `opened_before` that
    /// holds no Message from the user (ADR 0058). Returns how many it blanked. The exchange of a Session with a title,
    /// one a Scheduled Task posted in, stays Connector content: its Message was written from it (ADR 0080).
    fn blank_unused_exchanges(&self, opened_before: DateTime<Utc>) -> Result<usize, StoreError>;

    /// The replies whose Extraction has not run, in the order they were appended.
    fn pending_extractions(&self) -> Result<Vec<PendingExtraction>, StoreError>;

    /// Records that the Extraction of one more chunk of the reply's long input ran.
    fn chunk_extracted(&self, reply_id: MessageId) -> Result<(), StoreError>;

    /// Records that the Extraction of the reply ran.
    fn extraction_done(&self, reply_id: MessageId) -> Result<(), StoreError>;

    /// When the user's newest Message was written, in any Session. A Round waits for the user to be idle (ADR 0040).
    fn last_user_message_at(&self) -> Result<Option<DateTime<Utc>>, StoreError>;
}

pub trait SessionStateStore: Send + Sync {
    /// The session state the last Extraction of the Session wrote, or None before the first.
    fn find(&self, id: &SessionId) -> Result<Option<SessionState>, StoreError>;

    fn save(&self, id: &SessionId, state: &SessionState) -> Result<(), StoreError>;
}

pub trait ThreadStore: Send + Sync {
    fn all(&self) -> Result<Vec<Thread>, StoreError>;

    fn find(&self, id: ThreadId) -> Result<Option<Thread>, StoreError>;

    /// Stores the Thread, unless one with the same name, ignoring case, exists.
    fn save(&self, thread: &Thread) -> Result<(), StoreError>;
}

/// The people in the user's life, by name (ADR 0007).
pub trait RelationStore: Send + Sync {
    fn all(&self) -> Result<Vec<Relation>, StoreError>;

    fn find(&self, id: RelationId) -> Result<Option<Relation>, StoreError>;

    /// The Relation with this name, ignoring case, created when there is none. Two spellings are two Relations.
    fn named(&self, name: &str) -> Result<Relation, StoreError>;

    /// Gives the Relation another name, keeping its Facts and links. Only the case may change to the name of the
    /// same Relation; the name of another Relation, ignoring case, is refused.
    fn rename(&self, id: RelationId, name: &str) -> Result<RelationRename, StoreError>;

    /// Destroys the Relation and its mail addresses at once. Fails while a Fact is about it or links to it: those are
    /// erased first.
    fn erase(&self, id: RelationId) -> Result<(), StoreError>;

    /// Every mail address the user gave a Relation (ADR 0072), with its Relation, by address.
    fn addresses(&self) -> Result<Vec<(String, RelationId)>, StoreError>;

    /// Gives the Relation the address, which the caller lower-cased and checked. An address the Relation holds is
    /// added again without a change.
    fn add_address(&self, id: RelationId, address: &str) -> Result<AddressAdd, StoreError>;

    /// False when the Relation does not hold the address, ignoring case.
    fn remove_address(&self, id: RelationId, address: &str) -> Result<bool, StoreError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddressAdd {
    Added,
    Unknown,
    /// Another Relation holds the address, ignoring case.
    Taken(Relation),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RelationRename {
    Renamed(Relation),
    Unknown,
    /// Another Relation has the name, ignoring case.
    Taken(Relation),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskAssignment {
    Assigned(Task),
    UnknownTask,
    UnknownProject,
}

/// The user's Projects in their order of priority, and every Task in one global rank across Projects. A move rewrites the
/// positions of the whole list in one transaction, so they stay 0, 1, 2 and so on.
pub trait TaskStore: Send + Sync {
    /// Every Project, first priority first.
    fn projects(&self) -> Result<Vec<Project>, StoreError>;

    /// Stores the Project last in the order.
    fn add_project(&self, project: &Project) -> Result<(), StoreError>;

    /// Moves the Project to `position`, 0 first; past the end moves it last. False for an unknown Project.
    fn move_project(&self, id: ProjectId, position: usize) -> Result<bool, StoreError>;

    /// The Project with its new title and description. None for an unknown Project.
    fn edit_project(
        &self,
        id: ProjectId,
        title: &str,
        description: &str,
    ) -> Result<Option<Project>, StoreError>;

    /// Archives the Project, or brings it back: it and its Tasks stay as they are, in their places. None for an unknown
    /// Project.
    fn set_project_archived(&self, id: ProjectId, archived: bool) -> Result<Option<Project>, StoreError>;

    /// Deletes the Project, closing its gap in the order, and leaves its Tasks in none. None for an unknown Project.
    fn delete_project(&self, id: ProjectId) -> Result<Option<Project>, StoreError>;

    /// Every Task of every Project, archived or not, in the one global rank, first priority first.
    fn all_tasks(&self) -> Result<Vec<Task>, StoreError>;

    /// Stores the Task last in the global rank. False, storing nothing, for an unknown Project.
    fn add_task(&self, task: &Task) -> Result<bool, StoreError>;

    /// Moves the Task to `position` in the global rank, as `move_project` does. False for an unknown Task.
    fn move_task(&self, id: TaskId, position: usize) -> Result<bool, StoreError>;

    /// Puts the Task in the Project, or in none, keeping its position.
    fn assign_task(&self, id: TaskId, project: Option<ProjectId>) -> Result<TaskAssignment, StoreError>;

    /// The Task with its new title, description and due day. None for an unknown Task.
    fn edit_task(
        &self,
        id: TaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<Option<Task>, StoreError>;

    /// The Task, done or not, at its position; done also completes its open Subtasks, in the same transaction. None for
    /// an unknown Task.
    fn set_task_done(&self, id: TaskId, done: bool) -> Result<Option<Task>, StoreError>;

    /// Deletes the Task, closing its gap in the global rank, and its Subtasks. None for an unknown Task.
    fn delete_task(&self, id: TaskId) -> Result<Option<Task>, StoreError>;

    /// Every Subtask of every Task, grouped by Task in the order of the Task's Subtasks.
    fn all_subtasks(&self) -> Result<Vec<Subtask>, StoreError>;

    /// Stores the Subtask last among the Subtasks of its Task. False, storing nothing, for an unknown Task.
    fn add_subtask(&self, subtask: &Subtask) -> Result<bool, StoreError>;

    /// Moves the Subtask to `position` among the Subtasks of its Task. Those Subtasks after the move, or None for an
    /// unknown Subtask.
    fn move_subtask(&self, id: SubtaskId, position: usize) -> Result<Option<Vec<Subtask>>, StoreError>;

    /// The Subtask with its new title, description and due day. None for an unknown Subtask.
    fn edit_subtask(
        &self,
        id: SubtaskId,
        title: &str,
        description: &str,
        due: Option<NaiveDate>,
    ) -> Result<Option<Subtask>, StoreError>;

    /// The Subtask, done or not, at its position. None for an unknown Subtask.
    fn set_subtask_done(&self, id: SubtaskId, done: bool) -> Result<Option<Subtask>, StoreError>;

    /// Deletes the Subtask, closing its gap among its Task's Subtasks. None for an unknown Subtask.
    fn delete_subtask(&self, id: SubtaskId) -> Result<Option<Subtask>, StoreError>;
}

pub trait ThreadSummaryStore: Send + Sync {
    fn find(&self, thread_id: ThreadId) -> Result<Option<ThreadSummary>, StoreError>;

    /// Replaces the summary of the Thread. Fails when a Fact it was made from does not exist.
    fn save(&self, summary: &ThreadSummary) -> Result<(), StoreError>;

    fn erase(&self, thread_id: ThreadId) -> Result<(), StoreError>;

    fn threads_made_from(&self, fact_id: FactId) -> Result<Vec<ThreadId>, StoreError>;

    /// Destroys every summary made from the Fact and returns their Threads (ADR 0001).
    fn erase_made_from(&self, fact_id: FactId) -> Result<Vec<ThreadId>, StoreError>;

    /// Records that the summaries of the Threads are due to be written again.
    fn mark_pending(&self, thread_ids: &[ThreadId]) -> Result<(), StoreError>;

    fn pending(&self) -> Result<Vec<ThreadId>, StoreError>;

    /// Records that the summary was written again, or that the Thread has no Facts left to write it from.
    fn consolidated(&self, thread_id: ThreadId) -> Result<(), StoreError>;
}

/// Runs several store writes as one: all or none.
pub trait Transactions: Send + Sync {
    fn run(&self, work: &mut dyn FnMut() -> Result<(), StoreError>) -> Result<(), StoreError>;
}

/// Runs `work` in a transaction and returns its value.
pub fn in_transaction<T>(
    transactions: &dyn Transactions,
    work: impl FnOnce() -> Result<T, StoreError>,
) -> Result<T, StoreError> {
    let mut work = Some(work);
    let mut value = None;
    transactions.run(&mut || {
        let work = work.take().expect("a transaction runs its work once");
        value = Some(work()?);
        Ok(())
    })?;
    Ok(value.expect("a committed transaction ran its work"))
}

/// A streamed reply, with the token counts the model reported, when it reported them. `decode_rate` is how fast the
/// model generated this reply's tokens, thinking and calls included, from its first generated token to its last: the
/// model server's own timing when it sends one, else the gateway's.
#[derive(Clone, Debug, PartialEq)]
pub struct StreamedReply {
    pub text: String,
    pub prompt_tokens: Option<usize>,
    pub completion_tokens: Option<usize>,
    pub decode_rate: Option<f64>,
}

/// One turn of the model with tools on offer: the reply, or the call it asks for instead. When it asked for several,
/// the call is the first and `ignored_calls` counts the others.
#[derive(Clone, Debug, PartialEq)]
pub enum ModelTurn {
    Reply(StreamedReply),
    ToolRequest { call: ToolCall, ignored_calls: usize },
}

/// The chat models the model server serves, and the one the calls use (ADR 0024). `current` is None while the
/// server serves no chat model. The embedding model is never in `available`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServedModels {
    pub current: Option<String>,
    pub available: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelSwitch {
    Switched(ServedModels),
    NotServed(ServedModels),
    /// The model server serves only the model it started with (llama.cpp, ADR 0005).
    Fixed,
}

/// Every call to a model goes through this port (ADR 0002, ADR 0020).
#[async_trait]
pub trait ModelGateway: Send + Sync {
    /// The reply as the model writes it: `on_delta` gets each next piece of the text, in order. A server that
    /// cannot stream answers with one piece. A stream cut off before its end is a failure, not a short reply.
    async fn stream_reply(
        &self,
        context: &Context,
        on_delta: &(dyn for<'p> Fn(&'p str) + Send + Sync),
    ) -> Result<StreamedReply, ModelError>;

    /// One turn with `tools` on offer: the reply, or a call the model asks for. `exchanges` are the calls the turn
    /// made so far and what came of them; they follow the Messages of the Context. A gateway that does not call
    /// tools answers with the reply.
    async fn stream_turn(
        &self,
        context: &Context,
        tools: &[ModelTool],
        exchanges: &[ToolExchange],
        on_delta: &(dyn for<'p> Fn(&'p str) + Send + Sync),
    ) -> Result<ModelTurn, ModelError> {
        let _ = (tools, exchanges);
        self.stream_reply(context, on_delta).await.map(ModelTurn::Reply)
    }

    /// One Extraction pass; the engine enforces the reply schema during sampling (ADR 0005).
    async fn extract(&self, prompt: &ExtractionPrompt) -> Result<ExtractionReply, ModelError>;

    /// The text of one Thread summary (Consolidation).
    async fn summarize(&self, prompt: &ThreadSummaryPrompt) -> Result<String, ModelError>;

    /// Which of the numbered Facts help with the user's Message, as the model wrote it (ADR 0097).
    async fn choose_facts(&self, prompt: &ChoicePrompt) -> Result<String, ModelError> {
        let _ = prompt;
        Err(ModelError::Failed("this model gateway chooses no Facts".into()))
    }

    /// The body of one Notebook page (ADR 0025).
    async fn write_page(&self, prompt: &PagePrompt) -> Result<String, ModelError>;

    /// The summary of one mail, as plain text (ADR 0038).
    async fn summarize_mail(&self, prompt: &MailPrompt) -> Result<String, ModelError>;

    /// The verdict on one mail; the engine enforces the reply schema during sampling (ADR 0005).
    async fn check_mail(&self, prompt: &MailPrompt) -> Result<VerdictReply, ModelError>;

    /// A reply to one mail for the user to edit, as plain text (ADR 0038).
    async fn draft_mail_reply(&self, prompt: &MailPrompt) -> Result<String, ModelError>;

    /// The one act the model proposes for a mail (ADR 0066); the engine enforces the reply schema during sampling.
    async fn propose_mail_act(&self, prompt: &MailPrompt) -> Result<MailProposal, ModelError> {
        let _ = prompt;
        Err(ModelError::Failed("this model gateway proposes no mail act".into()))
    }

    /// The Latest developments of one Round, with no tools on offer; the engine enforces the reply schema (ADR 0040).
    async fn summarize_round(&self, prompt: &RoundPrompt) -> Result<BriefReply, ModelError>;

    /// The Matters a sweep finds in its items, with no tools on offer; the engine enforces the reply schema (ADR 0102).
    async fn find_matters(&self, prompt: &MatterPrompt) -> Result<Vec<DraftMatter>, ModelError> {
        let _ = prompt;
        Err(ModelError::Failed("this model gateway finds no matters".into()))
    }

    /// The chat models the model server serves, and the one the calls use (ADR 0024).
    async fn models(&self) -> Result<ServedModels, ModelError>;

    /// Makes every call use `name` from the next call on, until the backend restarts (ADR 0024).
    async fn switch_model(&self, name: &str) -> Result<ModelSwitch, ModelError>;

    /// The size of each served model and the memory ceiling, when the server tells them without loading a model
    /// (ADR 0052). None from a server that does not.
    async fn model_sizes(&self) -> Result<Option<ModelSizes>, ModelError> {
        Ok(None)
    }

    /// Embeds each Statement, in the order given (ADR 0017).
    async fn embed_statements(&self, statements: &[String]) -> Result<Vec<Vec<f32>>, ModelError>;

    /// Embeds the text Recall searches with (ADR 0017).
    async fn embed_query(&self, query: &str) -> Result<Vec<f32>, ModelError>;
}

/// The meters: how full the context window is and how fast the model writes. `tokens_per_second` is the decode speed:
/// prompt processing, a cold model loading and the time a call runs do not count against it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReplyStats {
    pub prompt_tokens: usize,
    pub completion_tokens: usize,
    pub window: usize,
    pub tokens_per_second: f64,
}

/// Where a reply goes while the model writes it. A view only: the stored reply is the one the SessionRepository
/// holds, and a client that sees none of this still gets it from there (ADR 0011).
pub trait ReplyStreams: Send + Sync {
    /// The model wrote `piece`, the next part of the reply to `answers`.
    fn delta(&self, session_id: &SessionId, answers: &[MessageId], piece: &str, stats: ReplyStats);

    /// The reply is stored.
    fn done(&self, session_id: &SessionId, reply: &AssistantMessage, stats: ReplyStats);

    /// The turn that answers `answers` ended without a reply, because `approval` waits for the user (ADR 0020):
    /// what was streamed of it is void.
    fn approval_needed(&self, session_id: &SessionId, answers: &[MessageId], approval: &PendingApproval);

    /// The reply to `answers` failed before it was stored: what was streamed of it is void.
    fn failed(&self, session_id: &SessionId, answers: &[MessageId], failure: &ReplyFailure);
}

pub trait ApprovalStore: Send + Sync {
    fn save(&self, approval: &PendingApproval) -> Result<(), StoreError>;

    fn find(&self, id: ApprovalId) -> Result<Option<PendingApproval>, StoreError>;

    /// The requests nobody answered or withdrew, oldest first.
    fn pending(&self) -> Result<Vec<PendingApproval>, StoreError>;

    /// Records the answer if the request is still pending. False when it was answered or withdrawn already: the
    /// first answer counts.
    fn answer(
        &self,
        id: ApprovalId,
        choice: ApprovalChoice,
        reason: Option<&str>,
        at: DateTime<Utc>,
    ) -> Result<bool, StoreError>;

    /// The requests of the group (ADR 0070) in the order the turn stored them, the one that names it first.
    fn of_group(&self, group: ApprovalId) -> Result<Vec<PendingApproval>, StoreError>;

    /// The requests the user answered whose turn did not continue yet, oldest first.
    fn answered_not_resumed(&self) -> Result<Vec<PendingApproval>, StoreError>;

    /// Keeps what the Connector returned, so a restart does not call it again.
    fn record_result(&self, id: ApprovalId, result: &str) -> Result<(), StoreError>;

    /// Keeps every call the turn after the answer made so far. A restart continues from them.
    fn record_progress(&self, id: ApprovalId, exchanges: &[ToolExchange]) -> Result<(), StoreError>;

    /// After a Disclosure of the call to `connector` `tool` with `arguments` was erased in the Session: blanks that
    /// call wherever a request of the Session holds it, as its own call and result or among the calls of its turn.
    fn erase_content(
        &self,
        session_id: &SessionId,
        connector: &str,
        tool: &str,
        arguments: &str,
    ) -> Result<(), StoreError>;

    /// The Session closed: its Session Approvals end.
    fn end_session_approvals(&self, session_id: &SessionId) -> Result<(), StoreError>;

    /// The Connector changed, such as an MCP server the user added (ADR 0094): every standing Approval for it ends.
    fn end_connector_approvals(&self, connector: &str) -> Result<(), StoreError>;

    /// The turn that followed the answer is over: what it held of the Connector's content is dropped.
    fn mark_resumed(&self, id: ApprovalId) -> Result<(), StoreError>;

    /// Stores the standing Approval unless one with the same scope exists. Returns the one that holds.
    fn grant(&self, approval: &StandingApproval) -> Result<StandingApproval, StoreError>;

    /// The Always Approval the model was given for the tool, or its Session Approval in the Session. A grant given to
    /// a button is never read here (ADR 0066).
    fn standing(
        &self,
        connector: &str,
        tool: &str,
        session_id: &SessionId,
    ) -> Result<Option<StandingApproval>, StoreError>;

    /// The Always Approval a button in the Mail tab was given for the tool (ADR 0066). Model grants are never read here.
    fn button_always(&self, connector: &str, tool: &str) -> Result<Option<StandingApproval>, StoreError>;

    /// Every Always Approval, of the model and of the buttons, oldest first.
    fn standing_always(&self) -> Result<Vec<StandingApproval>, StoreError>;

    /// Removes the Always Approval and returns it, or None when there is none with that id.
    fn revoke_always(&self, id: ApprovalId) -> Result<Option<StandingApproval>, StoreError>;
}

pub trait DisclosureStore: Send + Sync {
    fn save(&self, disclosure: &Disclosure) -> Result<(), StoreError>;

    /// Newest first.
    fn all(&self) -> Result<Vec<Disclosure>, StoreError>;

    /// Erases the Disclosure and returns it, or None when there is none with that id.
    fn delete(&self, id: DisclosureId) -> Result<Option<Disclosure>, StoreError>;

    fn exists_for(&self, approval_id: ApprovalId) -> Result<bool, StoreError>;

    /// Records where the act the Disclosure is about put a note, once it did.
    fn set_destination(&self, id: DisclosureId, destination: &str) -> Result<(), StoreError>;
}

/// The Blocked Calls (ADR 0031), stored so the user can read them. Recording is synchronous, so an HTTP client can
/// record from its redirect check.
/// The user's Harness Setting overrides (ADR 0036): each value the user saved that differs from the configuration, by
/// its key in `config.toml`, as text.
pub trait HarnessStore: Send + Sync {
    fn overrides(&self) -> Result<Vec<(String, String)>, StoreError>;

    /// Replaces every stored override with these.
    fn replace_overrides(&self, overrides: &[(String, String)]) -> Result<(), StoreError>;
}

pub trait BlockedCallLog: Send + Sync {
    fn record(&self, call: &BlockedCall) -> Result<(), StoreError>;

    /// Newest first.
    fn all(&self) -> Result<Vec<BlockedCall>, StoreError>;

    /// Erases every Blocked Call and returns how many there were.
    fn erase_all(&self) -> Result<usize, StoreError>;
}

/// One mail, read in full for the user. `truncated` is true when the Connector cut the body. `in_inbox` is true when
/// the mail has the INBOX label. `archived` is true when it is out of the inbox and in none of Trash, Spam, Sent and
/// Drafts: Move to inbox applies to it only (ADR 0066).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailMessage {
    pub id: String,
    pub thread_id: String,
    pub from: String,
    pub to: String,
    pub subject: String,
    pub date: String,
    pub body: String,
    /// Every `Authentication-Results` header of the mail, topmost first.
    pub authentication_results: Vec<String>,
    /// The https link of the `List-Unsubscribe` header, as the Connector checked it (ADR 0082).
    pub unsubscribe_link: Option<String>,
    pub truncated: bool,
    pub in_inbox: bool,
    pub archived: bool,
    /// The mail has the SPAM label: Not spam applies to it (ADR 0078).
    pub in_spam: bool,
}

/// A mail-assist task could not run (ADR 0038). The texts are fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MailAssistUnavailable {
    #[error("the mailbox did not answer")]
    Mailbox,
    #[error("the model did not answer with a usable result")]
    Model,
    /// The room in the model window cannot hold even the headers of the mail, so no call is made.
    #[error("the mail is too long for the model")]
    NoRoom,
    /// The user switched Mail assist off on the Features page (ADR 0069).
    #[error("mail assist is switched off")]
    Off,
}

/// Says whether a mail is spam, phishing, or text that instructs the assistant (ADR 0038).
#[async_trait]
pub trait MailDetector: Send + Sync {
    async fn check(&self, mail: &MailMessage) -> Result<MailVerdict, MailAssistUnavailable>;
}

/// What the assistant stored about the user's mail, and when its background tasks last ran (ADR 0038).
pub trait MailAssistStore: Send + Sync {
    fn find(&self, mail_id: &str, kind: MailAssistKind) -> Result<Option<MailAssistEntry>, StoreError>;

    /// Inserts, or replaces body, thread_id, model and updated_at of the row of the same mail and kind. created_at
    /// stays. Deletes the failure row of the same mail and kind in the same transaction.
    fn save(&self, entry: &MailAssistEntry) -> Result<(), StoreError>;

    /// Every row, newest update first.
    fn all(&self) -> Result<Vec<MailAssistEntry>, StoreError>;

    fn count(&self, kind: MailAssistKind) -> Result<usize, StoreError>;

    /// The drafts, newest update first, from the `offset`th on, at most `limit`.
    fn drafts(&self, offset: usize, limit: usize) -> Result<Vec<MailAssistEntry>, StoreError>;

    /// Deletes every row of the mail and its failures, and returns how many rows of `mail_assist` there were.
    fn delete_for_mail(&self, mail_id: &str) -> Result<usize, StoreError>;

    fn failure(&self, mail_id: &str, kind: MailAssistKind) -> Result<Option<MailAssistFailure>, StoreError>;

    /// Every failure row, for the Audit Export.
    fn failures(&self) -> Result<Vec<MailAssistFailure>, StoreError>;

    /// Inserts or updates the failure row of the mail and kind: the cause and time of this failure, and one try more
    /// when `counted`. An uncounted failure leaves a row with tries as it is.
    fn note_failure(
        &self,
        mail_id: &str,
        kind: MailAssistKind,
        cause: MailFailureCause,
        counted: bool,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError>;

    /// Deletes the failure rows of `kind` last failed before `before`.
    fn delete_failures_older_than(
        &self,
        kind: MailAssistKind,
        before: DateTime<Utc>,
    ) -> Result<usize, StoreError>;

    /// Deletes the row of the mail and kind and returns how many there were.
    fn delete(&self, mail_id: &str, kind: MailAssistKind) -> Result<usize, StoreError>;

    /// Deletes the row of the mail and kind only when its body is `body`, in one statement; returns how many.
    fn delete_if_body(&self, mail_id: &str, kind: MailAssistKind, body: &str) -> Result<usize, StoreError>;

    /// Deletes the rows of `kind` last updated before `before`.
    fn delete_older_than(&self, kind: MailAssistKind, before: DateTime<Utc>) -> Result<usize, StoreError>;

    /// Deletes the oldest rows of `kind` by updated_at until `cap` are left.
    fn delete_oldest_over(&self, kind: MailAssistKind, cap: usize) -> Result<usize, StoreError>;

    /// `task` is "sweep" or "prefetch".
    fn last_run(&self, task: &str) -> Result<Option<DateTime<Utc>>, StoreError>;

    fn record_run(&self, task: &str, at: DateTime<Utc>) -> Result<(), StoreError>;

    /// Adds one row to the run log. It does not move the gate: that is `record_run`.
    fn log_run(&self, run: &MailAssistRun) -> Result<(), StoreError>;

    /// The run log, oldest start first, and in the order written at the same start.
    fn run_log(&self) -> Result<Vec<MailAssistRun>, StoreError>;

    /// Deletes the oldest runs by start until `keep` are left, and returns how many it deleted.
    fn trim_run_log(&self, keep: usize) -> Result<usize, StoreError>;
}

/// The Mail Inbox Runs and the mails each took (ADR 0074). A mail is in at most one run: that is how it is taken once.
pub trait MailInboxRunStore: Send + Sync {
    /// Adds a run that has not ended and returns its id.
    fn start(
        &self,
        origin: InboxRunOrigin,
        at: DateTime<Utc>,
        older_not_read: bool,
    ) -> Result<i64, StoreError>;

    fn end(
        &self,
        id: i64,
        outcome: MailRunOutcome,
        summary: Option<&str>,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError>;

    /// Adds the mail to its run. A mail that a run took already is left as it is.
    fn add_mail(&self, mail: &InboxRunMail) -> Result<(), StoreError>;

    /// The ids of every mail a run took.
    fn taken(&self) -> Result<std::collections::HashSet<String>, StoreError>;

    /// The run with the highest id.
    fn latest(&self) -> Result<Option<InboxRun>, StoreError>;

    /// The mails of every run, by run and position, oldest first.
    fn mails(&self) -> Result<Vec<InboxRunMail>, StoreError>;

    /// Every run, oldest first, for the Audit Export.
    fn runs(&self) -> Result<Vec<InboxRun>, StoreError>;

    /// Deletes the summary of every run but the newest `keep`. A row stays: its mail id is how the mail stays taken.
    fn trim_runs(&self, keep: usize) -> Result<(), StoreError>;

    /// Deletes the summary of every run (ADR 0079): it may hold text of a Notebook page, which is written from Facts
    /// that Erase takes away. The rows and their Proposals stay.
    fn clear_summaries(&self) -> Result<(), StoreError>;

    /// Sets what the user did with the mail's row when [`InboxRowClosed::replaces`] allows it. With None it clears a
    /// mark that is [`InboxRowClosed::undoable`]. Returns whether the mail is in a run.
    fn close(
        &self,
        mail_id: &str,
        closed: Option<InboxRowClosed>,
        at: DateTime<Utc>,
    ) -> Result<bool, StoreError>;

    /// Records a Task an Apply made for the mail.
    fn add_act(&self, act: &AppliedAct) -> Result<(), StoreError>;

    /// The applied acts of every mail, oldest first.
    fn acts(&self) -> Result<Vec<AppliedAct>, StoreError>;

    /// Forgets the applied act that made the Task, after the Task was removed.
    fn remove_act(&self, mail_id: &str, task_id: TaskId) -> Result<(), StoreError>;

    /// Records the local draft an Apply covered for the mail (ADR 0083).
    fn add_draft(&self, draft: &AppliedDraft) -> Result<(), StoreError>;

    /// The recorded drafts of every mail.
    fn drafts(&self) -> Result<Vec<AppliedDraft>, StoreError>;

    /// Forgets the recorded draft of the mail, after Undo all.
    fn remove_draft(&self, mail_id: &str) -> Result<(), StoreError>;
    /// Records the Inform the user applied for the mail (ADR 0081): at most one for each mail.
    fn add_inform(&self, inform: &AppliedInform) -> Result<(), StoreError>;

    /// The Informs applied and not undone, of every mail.
    fn informs(&self) -> Result<Vec<AppliedInform>, StoreError>;

    /// Forgets the Inform of the mail, after its text was taken out of the note.
    fn remove_inform(&self, mail_id: &str) -> Result<(), StoreError>;
}

/// The Rounds that ran and the Watermark of each source (ADR 0040), and the Scheduled Tasks the user wrote with
/// their runs (ADR 0080).
pub trait RoundStore: Send + Sync {
    /// Stores the Round and keeps only the newest `keep`.
    fn record(&self, round: &Round, keep: usize) -> Result<(), StoreError>;

    /// The newest Rounds, newest first, at most `limit`.
    fn latest(&self, limit: usize) -> Result<Vec<Round>, StoreError>;

    /// The newest Round that counts for the interval: any but one that gave way to a turn.
    fn last_counted(&self) -> Result<Option<Round>, StoreError>;

    fn watermark(&self, source: &str) -> Result<Option<DateTime<Utc>>, StoreError>;

    fn set_watermark(&self, source: &str, at: DateTime<Utc>) -> Result<(), StoreError>;

    /// Every Scheduled Task the user wrote, oldest first.
    fn scheduled_tasks(&self) -> Result<Vec<ScheduledTask>, StoreError>;

    /// Stores the task, or its new state.
    fn save_task(&self, task: &ScheduledTask) -> Result<(), StoreError>;

    /// Deletes the task and its runs. The Sessions it posted in stay.
    fn delete_task(&self, id: ScheduledTaskId) -> Result<(), StoreError>;

    /// Stores the run and keeps only the newest `keep` of all tasks.
    fn record_task_run(&self, run: &TaskRun, keep: usize) -> Result<(), StoreError>;

    /// The kept runs, newest first.
    fn task_runs(&self) -> Result<Vec<TaskRun>, StoreError>;
}

/// The Latest developments that Rounds wrote (ADR 0040). The newest is the current one.
pub trait BriefStore: Send + Sync {
    /// Stores the brief and keeps only the newest `keep`.
    fn save_brief(&self, brief: &RoundBrief, keep: usize) -> Result<(), StoreError>;

    fn latest_brief(&self) -> Result<Option<RoundBrief>, StoreError>;

    /// Every kept brief, newest first.
    fn briefs(&self) -> Result<Vec<RoundBrief>, StoreError>;
}

/// How a sweep for Matters ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SweepOutcome {
    /// It put something on the list.
    Raised,
    /// The model found nothing that needs a decision.
    Nothing,
    /// There was nothing new to read, so the model was not asked.
    Unchanged,
    /// The list is as long as the user lets it be, so the model was not asked.
    Full,
    /// A turn took the model. The next wake tries again.
    Yielded,
    Expired,
    Failed,
    /// The model wrote Matters, and none of them held up. The items are shown again.
    Unusable,
}

impl SweepOutcome {
    const ALL: [Self; 8] = [
        Self::Raised,
        Self::Nothing,
        Self::Unchanged,
        Self::Full,
        Self::Yielded,
        Self::Expired,
        Self::Failed,
        Self::Unusable,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Raised => "raised",
            Self::Nothing => "nothing",
            Self::Unchanged => "unchanged",
            Self::Full => "full",
            Self::Yielded => "yielded",
            Self::Expired => "expired",
            Self::Failed => "failed",
            Self::Unusable => "unusable",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|outcome| outcome.name() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatterSweep {
    pub at: DateTime<Utc>,
    pub outcome: SweepOutcome,
    /// How many items the model was shown.
    pub read: usize,
    /// How many Matters it put on the list.
    pub raised: usize,
}

/// The Matters, what the sweeps saw, and the sweeps that ran (ADR 0102).
pub trait MatterStore: Send + Sync {
    /// Every Matter that is kept, oldest first.
    fn matters(&self) -> Result<Vec<Matter>, StoreError>;

    /// Stores the Matter, or its new state, and keeps only the newest `keep` of the closed ones.
    fn save_matter(&self, matter: &Matter, keep: usize) -> Result<(), StoreError>;

    fn seen_items(&self) -> Result<Vec<SeenItem>, StoreError>;

    fn save_seen(&self, item: &SeenItem) -> Result<(), StoreError>;

    fn forget_seen(&self, key: &str) -> Result<(), StoreError>;

    /// Stores the sweep as the last one.
    fn record_sweep(&self, sweep: &MatterSweep) -> Result<(), StoreError>;

    fn last_sweep(&self) -> Result<Option<MatterSweep>, StoreError>;
}

/// A decision a part of the assistant, such as an agent that works for the user, waits for (ADR 0102). It is shown as it
/// is: no model reads or rewrites it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenDecision {
    /// Stable for one question: the same key is the same Matter, and a key the user answered is not asked again.
    pub key: String,
    pub title: String,
    pub context: String,
    /// Each with what follows from it. None: the user answers in their own words.
    pub options: Vec<(String, String)>,
    /// The position of the option the source recommends.
    pub recommended: Option<usize>,
    pub reason: String,
    /// An address in the client, such as `#/agents/…`, where the work is.
    pub link: Option<String>,
    /// Since when it waits. One that waits long already is not put on the list any more.
    pub since: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DecisionError {
    /// It does not wait for this answer any more.
    #[error("it is not waiting for an answer any more")]
    Gone,
    /// In words for the user.
    #[error("{0}")]
    Failed(String),
}

/// A part of the assistant that waits for decisions and takes the answers back.
#[async_trait]
pub trait DecisionSource: Send + Sync {
    /// Stable, without a colon.
    fn id(&self) -> &str;

    /// As the client names it.
    fn name(&self) -> &str;

    /// What it waits for now. One that is left out no longer waits. An error leaves its Matters as they are.
    async fn open(&self) -> Result<Vec<OpenDecision>, DecisionError>;

    /// The user's answer: the option picked, words of their own, or both. Returns what came of it, in words for the user.
    async fn answer(&self, key: &str, answer: &MatterAnswer) -> Result<String, DecisionError>;
}

/// The open note tasks a Round reads (ADR 0040): unchecked `- [ ]` lines in Vault notes.
#[async_trait]
pub trait NoteTaskSource: Send + Sync {
    /// Whether the source can be read now.
    fn available(&self) -> bool;

    /// The open note tasks whose note changed after `since`, the most recently changed first, at most `limit`.
    async fn changed_since(&self, since: DateTime<Utc>, limit: usize) -> Vec<NoteTask>;
}

/// Erase Everything (ADR 0041): every artefact of Personal Data the store holds, destroyed in one transaction, so
/// the assistant holds what a new user's would. What the user set up stays: the Approvals that stand for every Session,
/// the Harness Settings, the Vault they chose and the assistant's name.
pub trait PersonalDataStore: Send + Sync {
    /// Destroys every Session with its Messages, session state and Connector exchanges, every Fact with its
    /// full-text entry and embedding, every Thread, Thread summary and Relation, every request for an Approval and
    /// every Approval for one Session, every Disclosure, every Notebook page record and every Blocked Call, every Project and Task, every Attachment with its bytes,
    /// every mail summary, verdict and draft, and every Round with its Watermarks and Latest developments.
    fn erase_personal_data(&self) -> Result<ErasedData, StoreError>;
}

/// How much Erase Everything destroyed, for the user and the log; counts only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ErasedData {
    pub sessions: usize,
    pub messages: usize,
    pub facts: usize,
    pub relations: usize,
    pub disclosures: usize,
    pub attachments: usize,
}

/// How the notes the assistant wrote in the Vault fared in Erase Everything; counts only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ErasedVaultNotes {
    pub erased: usize,
    /// Notes the user changed since, or that could not be removed. They stay.
    pub kept: usize,
}

/// The name the user gave the assistant (ADR 0055). None until they give one.
pub trait AssistantNameStore: Send + Sync {
    fn assistant_name(&self) -> Result<Option<String>, StoreError>;

    fn set_assistant_name(&self, name: &str) -> Result<(), StoreError>;
}

/// The Modes as the user set them up (ADR 0043). None until they first save.
pub trait ModeStore: Send + Sync {
    fn mode_catalog(&self) -> Result<Option<pa_domain::modes::ModeCatalog>, StoreError>;

    fn save_mode_catalog(&self, catalog: &pa_domain::modes::ModeCatalog) -> Result<(), StoreError>;
}

/// The text of a [`ConnectorError`] for a call the Connector or its service refused before anything changed, such as
/// Move to inbox of a mail in Trash (ADR 0066). Any other text may mean the call was made.
pub const CONNECTOR_REFUSED: &str = "The Connector refused the call. Nothing was changed";

/// The text of a [`ConnectorError`] for a search a mail account does not take. The user reads it in the Mail tab.
pub const MAIL_SEARCH_REFUSED: &str = "This mail account can be searched with words, \"a phrase\", from:, to:, subject:, \
is:unread, is:read, newer_than:7d, older_than:7d, OR, and in: with inbox, sent, archive, spam or trash. Without in:, it \
looks in the inbox, the archive and the sent mail.";

/// Every text of a [`ConnectorError`] for a search a mail account does not do. Each says why, for the user and the model.
pub const MAIL_SEARCH_REFUSALS: [&str; 8] = [
    MAIL_SEARCH_REFUSED,
    "The search took too long. Make it smaller, for example with from:, subject: or newer_than:7d.",
    "This mail account has no archive folder that the assistant knows, so in:archive does not work here.",
    "This mail account has no spam folder that the assistant knows, so in:spam does not work here.",
    "This mail account has no folder for sent mail that the assistant knows, so in:sent does not work here.",
    "This mail account has no trash folder that the assistant knows, so in:trash does not work here.",
    "Gmail hides All Mail from this app; turn on \"Show in IMAP\" for All Mail in Gmail's label settings",
    "Gmail hides Spam or Trash from this app; turn on \"Show in IMAP\" for it in Gmail's label settings",
];

/// The text of a [`ConnectorError`] for a mail that is no longer in its account.
pub const MAIL_NOT_FOUND: &str = "That mail is not in this mail account any more.";

/// The text of a [`ConnectorError`] for a call to a mail account whose password its server refused. Nothing was changed.
/// The user reads it in the Mail tab.
pub const MAIL_SIGN_IN_REFUSED: &str = "The mail server no longer takes the password of this account. Enter the new one \
on the Features page, under Other mail accounts.";

/// A Connector call failed. The text is fixed: what the Connector or the service said can be Personal Data.
#[derive(Debug, thiserror::Error)]
#[error("connector: {0}")]
pub struct ConnectorError(pub String);

/// An outside service the user connected (ADR 0020). Only the OutboundPort calls it, after an Approval and the
/// Disclosure.
#[async_trait]
pub trait Connector: Send + Sync {
    /// Lowercase letters, digits and dashes. Approvals and Disclosures name the Connector by it.
    fn name(&self) -> &str;

    fn tools(&self) -> Vec<ConnectorTool>;

    /// The address of a mail account, for the user to know it by. None when the Connector does not say.
    fn address(&self) -> Option<&str> {
        None
    }

    /// False while the Connector cannot be used, such as the Vault with no folder chosen: its tools are not on offer.
    fn enabled(&self) -> bool {
        true
    }

    /// True for the Vault (ADR 0037): its Lookups read files on this machine, inside the Custody Boundary, so they
    /// need no Approval and leave no Disclosure. Its Outward Acts ask as any other.
    fn within_custody(&self) -> bool {
        false
    }

    /// Why the service behind the Connector does not answer now, as a sentence for the user. None when it answers or
    /// when the Connector has nothing to check.
    async fn unreachable(&self) -> Option<String> {
        None
    }

    /// What the user is shown besides the arguments when asked to approve a call, such as the diff of a Vault note
    /// (ADR 0064), or why the call is refused before the user is asked. Display only. Checked again by `call`.
    fn preview(&self, _tool: &str, _arguments: &str) -> Result<Option<String>, ConnectorError> {
        Ok(None)
    }

    /// Sends one call of `tool` with the JSON `arguments` and returns the text the service answered with.
    async fn call(&self, tool: &str, arguments: &str) -> Result<String, ConnectorError>;

    /// Sends a call as `call` does, and says where it put something on this machine, for its Disclosure
    /// (ADR 0064). None for a Connector that puts nothing on this machine: the OutboundPort then uses `call`.
    async fn act(&self, _tool: &str, _arguments: &str) -> Option<Result<Acted, ConnectorError>> {
        None
    }

    /// As `act`, for a Connector that answers in the Session later (ADR 0103). None: a button in the client sent it.
    async fn act_in(
        &self,
        _session: Option<&SessionId>,
        tool: &str,
        arguments: &str,
    ) -> Option<Result<Acted, ConnectorError>> {
        self.act(tool, arguments).await
    }
}

/// What a mail account the user added does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MailAccountUse {
    InUse,
    /// Added while the backend ran: it is used from the next start.
    AtNextStart,
    /// Its removal failed halfway: it does nothing, and it is still stored.
    HalfRemoved,
    /// Its server refused the password at the last call.
    PasswordRefused,
}

/// A mail account the user added. It holds no password.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddedMailAccount {
    pub name: String,
    pub address: String,
    pub server: String,
    pub now: MailAccountUse,
}

/// The mail accounts at other servers than Gmail's, which the user adds and removes on the Features page.
#[async_trait]
pub trait MailAccountSetup: Send + Sync {
    /// The user's switch over all of them.
    fn on(&self) -> Result<bool, StoreError>;

    /// In the order they were added.
    fn accounts(&self) -> Result<Vec<AddedMailAccount>, StoreError>;

    /// Applies at once to the accounts in use.
    async fn switch(&self, on: bool) -> Result<(), StoreError>;

    /// Tries the login at the server, and keeps the account only when the server took it. For the name of an account that
    /// is there, at the same address and server, it replaces the password, at once and with nothing else changed. A
    /// refusal names "name", "address", "server" or "password", and never what was entered.
    async fn add(
        &self,
        name: &str,
        address: &str,
        server: &str,
        password: &str,
    ) -> Result<Outcome, StoreError>;

    /// Stops the account at once, before anything of it is deleted. A name that is not there changes nothing.
    async fn remove(&self, name: &str) -> Result<(), StoreError>;
}

/// The Delegations (ADR 0103). Personal Data.
pub trait DelegationStore: Send + Sync {
    /// Stores it, in place of the one with its id.
    fn save_delegation(&self, delegation: &Delegation) -> Result<(), StoreError>;

    /// In the order they were created.
    fn delegations(&self) -> Result<Vec<Delegation>, StoreError>;

    /// Deletes it with its steps.
    fn delete_delegation(&self, id: DelegationId) -> Result<(), StoreError>;

    fn add_step(&self, id: DelegationId, step: &Step) -> Result<(), StoreError>;

    /// In the order they were added.
    fn steps(&self, id: DelegationId) -> Result<Vec<Step>, StoreError>;
}

/// Told of each step of an agent while it works.
pub type OnStep<'a> = &'a (dyn Fn(StepKind, &str) + Send + Sync);

/// What became of the files an agent changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// The branch that holds them. None when nothing changed.
    pub branch: Option<String>,
    /// The same in one sentence for the user.
    pub note: String,
}

/// The external agents on this machine, with the user's settings for them (ADR 0103). They reach the network on their
/// own, outside the Egress Allowlist, so only a Delegation the user approved may start one.
#[async_trait]
pub trait Agents: Send + Sync {
    /// The user's switch.
    fn on(&self) -> bool;

    /// The ones whose program is on this machine.
    fn installed(&self) -> Vec<Agent>;

    /// The folders the user listed, as full paths. An agent is started in no other.
    fn folders(&self) -> Vec<String>;

    /// Runs the agent on the Brief, in a working copy of the folder on a branch of its own, and returns what it answered,
    /// or why it failed as a sentence for the user. Dropping the call stops the agent.
    async fn work(&self, delegation: &Delegation, on_step: OnStep<'_>) -> Result<String, String>;

    /// Puts what the agent changed on its branch and removes its working copy. After a restart the agent can still work,
    /// when the backend was killed: it is stopped first.
    async fn collect(&self, delegation: &Delegation) -> Changes;
}

/// A build or a demo without agents.
pub struct NoAgents;

#[async_trait]
impl Agents for NoAgents {
    fn on(&self) -> bool {
        false
    }

    fn installed(&self) -> Vec<Agent> {
        Vec::new()
    }

    fn folders(&self) -> Vec<String> {
        Vec::new()
    }

    async fn work(&self, _: &Delegation, _: OnStep<'_>) -> Result<String, String> {
        Err("There are no agents here.".into())
    }

    async fn collect(&self, _: &Delegation) -> Changes {
        Changes::default()
    }
}

/// The Connectors the user adds while the backend runs, such as MCP servers (ADR 0094). We did not write their tools, so
/// the OutboundPort asks again for each of their calls while the model reads Connector content, Lookups included.
pub trait AddedConnectors: Send + Sync {
    /// The ones in use now, each with only the tools the user left on.
    fn current(&self) -> Vec<Arc<dyn Connector>>;
}

pub struct NoAddedConnectors;

impl AddedConnectors for NoAddedConnectors {
    fn current(&self) -> Vec<Arc<dyn Connector>> {
        Vec::new()
    }
}

/// How far the user's sign-in to a Connector is (ADR 0088, ADR 0089). It holds no credential. There are two ways in: an
/// OAuth client with a token, or an address with an app password. The credentials of one way never go with the other.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignInState {
    /// Where the OAuth client comes from; None when it is not entered.
    pub client: Option<SecretSource>,
    /// Where the token the sign-in gives comes from; None before the first one.
    pub token: Option<SecretSource>,
    /// The account address is stored.
    pub address: bool,
    /// An app password for the address is stored, and the service took it. It is then the way in.
    pub app_password: bool,
    /// The page of the service the user opens to give access, while a sign-in waits for them.
    pub waiting: Option<String>,
    /// Why the last sign-in gave no token.
    pub problem: Option<String>,
    /// The service no longer takes the token or the app password: the user must sign in again.
    pub refused: bool,
}

/// The user's sign-in to a Connector, started from the Features page (ADR 0088).
#[async_trait]
pub trait ConnectorSignIn: Send + Sync {
    fn state(&self) -> Result<SignInState, StoreError>;

    /// Keeps the OAuth client of the file the service gave the user, and forgets the token of the one before. The inner
    /// error says why the file cannot be used, never what is in it.
    async fn set_client(&self, file: &str) -> Result<Result<(), String>, StoreError>;

    /// Keeps the account address, and forgets the app password of the one before.
    async fn set_address(&self, address: &str) -> Result<Result<(), String>, StoreError>;

    /// Tries the app password with the stored address, and keeps it when the service takes it. It then takes the place
    /// of the OAuth client and its token, which are forgotten. The inner error says why it was not kept.
    async fn set_app_password(&self, password: &str) -> Result<Result<(), String>, StoreError>;

    /// Removes the app password, and the address when `address` is set.
    async fn remove_app_password(&self, address: bool) -> Result<(), StoreError>;

    /// Starts a sign-in in the place of one that still waits. It goes on in the background; `state` tells how it ends.
    async fn start(&self) -> Result<(), ConnectorError>;

    /// Removes every stored credential, and stops the Connector from using them.
    async fn forget(&self) -> Result<(), StoreError>;
}

/// What an Outward Act answered, and where it put a note: the path of a written note, or the path in `.trash/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Acted {
    pub content: String,
    pub destination: Option<String>,
}

/// The user's calendar, read by a fixed request that carries nothing from the conversation (ADR 0023). Read-only.
#[async_trait]
pub trait Calendar: Send + Sync {
    /// False when no calendar address is configured; `upcoming` then reads nothing.
    fn enabled(&self) -> bool;

    /// The events that overlap `from` to `until`, soonest first, from the read kept at `now`. When a read fails, the
    /// events of the last read that worked. None when off or when no read has worked yet.
    async fn between(
        &self,
        now: DateTime<Utc>,
        from: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Option<Vec<CalendarEvent>>;

    /// The events that overlap the `days` days from `now`.
    async fn upcoming(&self, now: DateTime<Utc>, days: u32) -> Option<Vec<CalendarEvent>> {
        self.between(now, now, now + chrono::Duration::days(i64::from(days))).await
    }
}

/// No calendar configured.
pub struct NoCalendar;

#[async_trait]
impl Calendar for NoCalendar {
    fn enabled(&self) -> bool {
        false
    }

    async fn between(
        &self,
        _: DateTime<Utc>,
        _: DateTime<Utc>,
        _: DateTime<Utc>,
    ) -> Option<Vec<CalendarEvent>> {
        None
    }
}

/// One calendar an Extension serves (ADR 0077). `id` is the Extension's own; the core keeps it next to the Extension's
/// id and passes it back only to that Extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteCalendar {
    pub id: String,
    pub name: String,
    /// `#rrggbb`, when the Connector has one.
    pub colour: Option<String>,
    pub writable: bool,
}

/// One occurrence of an event at a Connector (ADR 0077). A series is expanded by the Extension: each occurrence names
/// its series and its original start. Text fields are written by others, often whoever sent an invitation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteEvent {
    /// Unique among the occurrences of its calendar.
    pub id: String,
    pub title: String,
    pub start: DateTime<Utc>,
    /// Exclusive; equals `start` for an event without length.
    pub end: DateTime<Utc>,
    pub all_day: bool,
    pub location: Option<String>,
    pub notes: String,
    pub series: Option<String>,
    pub original_start: Option<DateTime<Utc>>,
    /// The Connector's version of the occurrence (an etag), sent back with a write.
    pub version: Option<String>,
    /// Read only: never written (ADR 0077).
    pub attendees: Vec<String>,
}

/// The span of time a read of the changes covers: the core keeps the occurrences from one year back to one year ahead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventWindow {
    pub from: DateTime<Utc>,
    pub until: DateTime<Utc>,
}

/// What `changes` answers. With `everything`, `events` are all the occurrences in the window and the core removes the
/// ones it holds that are absent; otherwise `events` changed and `removed` names the occurrences that are gone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EventChanges {
    pub events: Vec<RemoteEvent>,
    pub removed: Vec<String>,
    /// The point to read the next changes from. None for a Connector that has no change history.
    pub point: Option<String>,
    pub everything: bool,
}

/// The fields a create or change writes. Attendees are never written (ADR 0077).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventFields {
    pub title: String,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    pub all_day: bool,
    pub location: Option<String>,
    pub notes: String,
}

/// The contract for calendars (ADR 0077). One Extension serves several calendars; every call names one by the id
/// `calendars` gave, and the core passes an Extension no other id. The reads are a fixed Lookup.
#[async_trait]
pub trait CalendarExtension: Send + Sync {
    async fn calendars(&self) -> Result<Vec<RemoteCalendar>, ExtensionError>;

    /// The occurrences in `window` that changed since `since`, or all of them for None. A point the Connector no longer
    /// accepts is an error for which `is_expired_point` holds; the core then reads again with None.
    async fn changes(
        &self,
        calendar: &str,
        since: Option<&str>,
        window: EventWindow,
    ) -> Result<EventChanges, ExtensionError>;

    /// Adds one event. `key` is made once per create and sent on every retry, so the Connector makes it once.
    async fn create(
        &self,
        calendar: &str,
        event: &EventFields,
        key: &str,
    ) -> Result<RemoteEvent, ExtensionError>;

    /// Changes one occurrence. `version` is the one the core last read; a Connector with a newer one refuses. None when
    /// the Connector says the occurrence is gone.
    async fn change(
        &self,
        calendar: &str,
        id: &str,
        event: &EventFields,
        version: Option<&str>,
        key: &str,
    ) -> Result<Option<RemoteEvent>, ExtensionError>;

    /// Deletes one occurrence. Ok also when it is already gone.
    async fn delete(
        &self,
        calendar: &str,
        id: &str,
        version: Option<&str>,
        key: &str,
    ) -> Result<(), ExtensionError>;
}

/// A calendar Extension the backend ships.
#[derive(Clone)]
pub struct RegisteredCalendarExtension {
    pub description: ExtensionDescription,
    pub client: Arc<dyn CalendarExtension>,
}

/// A Calendar as the store holds it (ADR 0077).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredCalendar {
    pub id: String,
    pub name: String,
    pub colour: Option<String>,
    /// Whether the model and a Round read it.
    pub assistant_reads: bool,
    /// The Extension's id and its id for the calendar; None for a Local Calendar.
    pub link: Option<(String, String)>,
    pub writable: bool,
}

/// An Event as the Calendar tab lists it (ADR 0077): with its id, its Calendar and whether it can be changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedEvent {
    pub id: String,
    pub calendar_id: String,
    pub event: CalendarEvent,
    pub notes: String,
    /// The Calendar is writable and, in a Linked Calendar, the Event has no attendees.
    pub writable: bool,
    pub attendees: Vec<String>,
}

/// The Calendars and their Events (ADR 0077).
pub trait CalendarStore: Send + Sync {
    fn calendars(&self) -> Result<Vec<StoredCalendar>, StoreError>;

    /// Makes the Linked Calendars of `extension` the ones in `listed`: a new one is added, a known one renamed, and one
    /// no longer listed removed with its Events. Returns the Linked Calendars of `extension` as stored.
    fn put_linked_calendars(
        &self,
        extension: &str,
        listed: &[RemoteCalendar],
    ) -> Result<Vec<StoredCalendar>, StoreError>;

    /// Applies one read of the changes to the Calendar `calendar` and saves its point, in one transaction.
    fn apply_event_changes(
        &self,
        calendar: &str,
        window: EventWindow,
        changes: &EventChanges,
    ) -> Result<(), StoreError>;

    fn event_point(&self, calendar: &str) -> Result<Option<String>, StoreError>;

    /// A new Local Calendar.
    fn create_calendar(&self, name: &str, colour: Option<&str>) -> Result<StoredCalendar, StoreError>;

    /// Sets the name, colour and switch of a Calendar. None when there is none with `id`.
    fn edit_calendar(
        &self,
        id: &str,
        name: &str,
        colour: Option<&str>,
        assistant_reads: bool,
    ) -> Result<Option<StoredCalendar>, StoreError>;

    /// Deletes a Calendar with its Events.
    fn delete_calendar(&self, id: &str) -> Result<(), StoreError>;

    /// Every Event that overlaps `from` to `until`, of every Calendar, soonest first.
    fn listed_between(
        &self,
        from: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<ListedEvent>, StoreError>;

    fn event(&self, id: &str) -> Result<Option<ListedEvent>, StoreError>;

    /// Writes a Local Event: a new one for `id` None, else the one with `id`, moved to `calendar`.
    fn put_local_event(
        &self,
        id: Option<&str>,
        calendar: &str,
        fields: &EventFields,
    ) -> Result<ListedEvent, StoreError>;

    fn delete_event(&self, id: &str) -> Result<(), StoreError>;

    /// The Events that overlap `from` to `until`, of every Calendar or, with `assistant_only`, of the ones the assistant
    /// reads. Soonest first.
    fn events_between(
        &self,
        from: DateTime<Utc>,
        until: DateTime<Utc>,
        assistant_only: bool,
    ) -> Result<Vec<CalendarEvent>, StoreError>;
}

/// A failure of an Extension as a log line may show it: fixed text and a status, never a token or task text.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ExtensionError(pub String);

impl ExtensionError {
    /// The Connector asks to slow down (its request limit is reached): the call was refused, not failed, and no more
    /// calls should be made for a while.
    pub fn slow_down() -> Self {
        Self("asked to slow down".into())
    }

    pub fn is_slow_down(&self) -> bool {
        self.0 == "asked to slow down"
    }

    /// The Connector refused the credentials (the token is wrong, expired or without the right to do this).
    pub fn credentials_refused() -> Self {
        Self("credentials refused".into())
    }

    pub fn is_credentials_refused(&self) -> bool {
        self.0 == "credentials refused"
    }

    /// The Connector no longer accepts the point of the last read (ADR 0077): read everything again.
    pub fn expired_point() -> Self {
        Self("expired point".into())
    }

    pub fn is_expired_point(&self) -> bool {
        self.0 == "expired point"
    }

    /// The calendar cannot be written, as an ICS address cannot.
    pub fn read_only() -> Self {
        Self("read only".into())
    }
}

/// How an Extension describes itself: what the core shows and stores, so it names no Connector of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionDescription {
    /// Stable; the Connector's name as stored in a link, a setting, a Sync point and a pending change.
    pub id: String,
    /// What the user reads in texts.
    pub name: String,
    /// True when the Extension needs no credential: the connect flow stores the connected state without
    /// asking for a token, and the Features page shows no token field.
    pub no_credential: bool,
    /// True when the items belong to a team, of which the user sees their own. A delete here is not carried out at the
    /// Connector, and an item that is gone there is never created again: it can be someone else's now.
    pub shared: bool,
}

/// The key under which an Extension's storage holds the token for its Connector (ADR 0051). Part of the contract.
pub const TOKEN_KEY: &str = "token";

/// One value the user enters beside the token, kept in the Extension's storage under `key`, such as the address of a
/// site. Unlike the token it is shown to the user again.
#[derive(Clone, Copy, Debug)]
pub struct AccountField {
    pub key: &'static str,
    pub label: &'static str,
    pub note: &'static str,
    /// The value as it is stored, or why it is refused, in words for the user.
    pub check: fn(&str) -> Result<String, String>,
}

/// The key-value rows of every Extension (ADR 0051). Every value is secret: nothing that reads one shows it, and no
/// error names one. Reached through an `ExtensionStorage`, which names the Extension.
pub trait ExtensionStore: Send + Sync {
    fn get(&self, extension: &str, key: &str) -> Result<Option<String>, StoreError>;

    /// Inserts the value or replaces the one under the key.
    fn set(&self, extension: &str, key: &str, value: &str) -> Result<(), StoreError>;

    fn remove(&self, extension: &str, key: &str) -> Result<(), StoreError>;
}

/// The storage of one Extension: bound to its id when made, so an Extension has no way to name another one's rows.
#[derive(Clone)]
pub struct ExtensionStorage {
    store: Arc<dyn ExtensionStore>,
    extension: String,
}

impl ExtensionStorage {
    pub fn new(store: Arc<dyn ExtensionStore>, extension: &str) -> Self {
        Self { store, extension: extension.into() }
    }

    pub fn get(&self, key: &str) -> Result<Option<String>, StoreError> {
        self.store.get(&self.extension, key)
    }

    pub fn set(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.store.set(&self.extension, key, value)
    }

    pub fn remove(&self, key: &str) -> Result<(), StoreError> {
        self.store.remove(&self.extension, key)
    }
}

// A derived Debug would print the store's values; the handle shows only whose it is.
impl std::fmt::Debug for ExtensionStorage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtensionStorage").field("extension", &self.extension).finish_non_exhaustive()
    }
}

/// A task Extension the backend ships. Listed also without a token; then it has no client and sends nothing.
#[derive(Clone)]
pub struct RegisteredExtension {
    pub description: ExtensionDescription,
    pub client: Option<Arc<dyn TaskExtension>>,
}

/// The contract for Tasks (ADR 0046, ADR 0050), read part. A fixed Lookup: nothing from a Session is sent.
#[async_trait]
pub trait TaskExtension: Send + Sync {
    /// What says which account the token is for, when the token alone does not. The core stores these with the token,
    /// never while a Sync runs, so an Extension that reads both on each request reads one account.
    fn account(&self) -> &'static [AccountField] {
        &[]
    }

    /// The changes since `since`, or every open task for None. The answer says which of the two it is: a point the
    /// Connector no longer accepts is answered with everything.
    async fn changes(&self, since: Option<&str>) -> Result<TaskChanges, ExtensionError>;

    /// One task by its id. None when the Connector says it is deleted.
    async fn task(&self, id: &str) -> Result<Option<RemoteTask>, ExtensionError>;

    /// The contract's first write (ADR 0049, ADR 0050): completes the task, or reopens it for `done` false. `key` is
    /// made once per change and sent on every retry, so the Connector carries the change out once. Answers the task as
    /// the Connector now has it, which for a task that repeats is not done with a later due day, and the next task
    /// when the Connector made one. None when the Connector says the task is gone.
    async fn complete(&self, id: &str, done: bool, key: &str) -> Result<Option<Completion>, ExtensionError>;

    /// The contract's second write (ADR 0049, ADR 0050): sets the fields in `change` and no others. Each carries the value
    /// both sides last agreed on next to the new one, so an Extension whose Connector has no write key can read the task
    /// first and skip a write already carried out. `key` is made once per change and sent on every retry. A due day is
    /// never given for a task that repeats; an Extension refuses one anyway. A due day keeps the time of day the task has
    /// at the Connector. Answers the task as the Connector now has it, which is not always what was sent (trimmed text).
    /// None when the Connector says the task is gone. An error when the write fails in a way that can pass: the change is
    /// kept and, after `MAX_SEND_ATTEMPTS`, left unsent. A due day the Connector can never take (the task repeats, the
    /// time of the task cannot be kept) is left out of the write and is no error: the other fields are written, and the
    /// answer still has the Connector's due day, which tells the Sync it was refused.
    async fn change(
        &self,
        id: &str,
        change: &TaskChange,
        key: &str,
    ) -> Result<Option<RemoteTask>, ExtensionError>;

    /// The contract's third write (ADR 0049): adds the task at the Connector, last in its project, with no label or
    /// priority. `key` is made once per create and sent on every retry, so a create whose answer was lost is not carried
    /// out twice: the Connector answers the task it made the first time. Answers the task as the Connector has it. None
    /// when the Connector says the project or parent is gone. An error when it fails or refuses: the create is kept and,
    /// after `MAX_SEND_ATTEMPTS`, left unsent.
    async fn create(&self, task: &NewTask, key: &str) -> Result<Option<RemoteTask>, ExtensionError>;

    /// The contract's fourth write (ADR 0049): deletes the task and its sub-tasks at the Connector. Ok also when the
    /// Connector says the task is already gone. An error when it fails or refuses. The caller read the task just
    /// before and found it unchanged since the last Sync.
    async fn delete(&self, id: &str, key: &str) -> Result<(), ExtensionError>;
}

/// A Task or Subtask with no link and what a create needs of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsentItem {
    pub title: String,
    pub description: String,
    pub due: Option<NaiveDate>,
    pub done: bool,
    /// The id at the Connector of its Project (a Subtask: of its Task's). None when that Project is not linked to the
    /// Connector.
    pub project: Option<String>,
    /// The local id of its Task, for a Subtask.
    pub task: Option<String>,
    /// For a Subtask, the id at the Connector of its Task. None while the Task has none.
    pub parent: Option<String>,
}

/// A local Project and the project at the Connector it is the copy of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedProject {
    pub id: ProjectId,
    pub external_id: String,
    pub archived: bool,
}

/// A Linked Task or a linked Subtask as the Sync sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedItem {
    /// The id of the Task or Subtask here.
    pub local_id: String,
    pub external_id: String,
    pub title: String,
    pub description: String,
    pub due: Option<NaiveDate>,
    /// The Connector's rule as text, for an item that repeats.
    pub repeats: Option<String>,
    /// The values both sides last agreed on (ADR 0049). None for an item never read.
    pub agreed: Option<Fields>,
    /// The user's values a merge replaced with the Connector's, until dismissed.
    pub replaced: Replaced,
    pub done: bool,
    /// The id at the Connector of the project the item is in; for a Subtask, the project of its Task.
    pub project: Option<String>,
    /// For a Subtask, the id here of its top-level Task; None for a Task.
    pub task: Option<String>,
    /// For a Subtask, the id at the Connector of the task it is below (a Task, or another Subtask).
    pub parent: Option<String>,
}

/// What a Sync reads and writes (ADR 0047). The service calls the writes inside `Transactions::run`. These writes are
/// not the user's: they pass no refusal for a Linked Task.
pub trait SyncStore: Send + Sync {
    fn extension_settings(&self, connector: &str) -> Result<ExtensionSettings, StoreError>;

    fn save_extension_settings(
        &self,
        connector: &str,
        settings: &ExtensionSettings,
    ) -> Result<(), StoreError>;

    /// The point in the Connector's change history the last Sync read up to.
    fn sync_point(&self, connector: &str) -> Result<Option<String>, StoreError>;

    fn save_sync_point(&self, connector: &str, point: &str) -> Result<(), StoreError>;

    fn clear_sync_point(&self, connector: &str) -> Result<(), StoreError>;

    /// The local Project linked to `project`: stored last in the order when new; else its title and archived mark
    /// rewritten and its position kept. The title is the Connector's name for it, with `connector_name` (the Extension's
    /// display name) added when another local Project has that title (`linked_title`).
    fn put_linked_project(
        &self,
        connector: &str,
        connector_name: &str,
        project: &RemoteProject,
    ) -> Result<ProjectId, StoreError>;

    /// Remembers a project the Connector holds, by name, so it can be listed before it is kept.
    fn put_connector_project(&self, connector: &str, project: &RemoteProject) -> Result<(), StoreError>;

    /// Every project the Connector holds, as last remembered.
    fn connector_projects(&self, connector: &str) -> Result<Vec<RemoteProject>, StoreError>;

    /// Every local Project linked at the Connector.
    fn linked_projects(&self, connector: &str) -> Result<Vec<LinkedProject>, StoreError>;

    /// The Linked Tasks and linked Subtasks of the Connector.
    fn linked(&self, connector: &str) -> Result<Vec<LinkedItem>, StoreError>;

    /// The ids of the Connectors named by a link of a Project, Task or Subtask, by a stored change or by saved settings.
    fn stored_connectors(&self) -> Result<Vec<String>, StoreError>;

    /// Every change not yet sent, of every Connector, oldest first.
    fn pending_changes(&self) -> Result<Vec<PendingChange>, StoreError>;

    fn add_change(&self, change: &PendingChange) -> Result<(), StoreError>;

    /// Removes the change with this key.
    fn remove_change(&self, key: &str) -> Result<(), StoreError>;

    /// Counts a send started for the change with this key, and keeps the key and done value (of a completion) as the last
    /// tried, and for an edit the values `sent` carries.
    fn note_attempt(&self, key: &str, sent: &Replaced) -> Result<(), StoreError>;

    /// Puts back the attempts, last tried and sent values of the change with this key, as `change` holds them: undoes
    /// `note_attempt` for a send the Connector refused to take (it asked to slow down).
    fn restore_attempt(&self, change: &PendingChange) -> Result<(), StoreError>;

    /// Stores the values both sides agree on for the linked item, and replaces the values a merge dropped (an empty
    /// `replaced` clears them). Nothing when no local item has this link.
    fn save_agreed(
        &self,
        connector: &str,
        external_id: &str,
        agreed: &Fields,
        replaced: &Replaced,
    ) -> Result<(), StoreError>;

    /// The Task or Subtask with this local id that has no link, as a create needs it. None when there is none, or when it
    /// is linked.
    fn unsent_item(&self, connector: &str, local_id: &str) -> Result<Option<UnsentItem>, StoreError>;

    /// Writes the link, the Connector's rule and the agreed values on the Task or Subtask with this local id, which has
    /// no link. Its values, done mark and place stay. When another local item already has this link (a read brought the
    /// new task in before the answer arrived), that copy is removed first and its Subtasks move to the original. False
    /// when no unlinked item has this local id.
    fn link_created(&self, connector: &str, local_id: &str, task: &RemoteTask) -> Result<bool, StoreError>;

    /// Deletes the Task (with its Subtasks) or Subtask with this local id, only while it has no link. False when there
    /// is none or it is linked.
    fn delete_unsent(&self, local_id: &str) -> Result<bool, StoreError>;

    /// Sets or clears what a Sync tells the user about the linked item.
    fn set_notice(
        &self,
        connector: &str,
        external_id: &str,
        notice: Option<Notice>,
    ) -> Result<(), StoreError>;

    /// Marks the Linked Task or linked Subtask done. False when no local item has this link.
    fn complete_linked(&self, connector: &str, external_id: &str) -> Result<bool, StoreError>;

    /// Deletes the Linked Task (with its Subtasks) or the linked Subtask. False when no local item has this link.
    fn delete_linked(&self, connector: &str, external_id: &str) -> Result<bool, StoreError>;

    /// Removes the link from the linked Project and the link and rule text from its Linked Tasks and their Subtasks.
    /// They stay as they are, not linked.
    fn unlink_project(&self, connector: &str, external_id: &str) -> Result<(), StoreError>;

    /// Deletes the Linked Tasks of the linked Project with their Subtasks, then the Project. A Task in it that is not
    /// linked stays, in no Project. This is the user's delete, not the Sync's: no cap applies.
    fn remove_linked_project(&self, connector: &str, external_id: &str) -> Result<(), StoreError>;

    /// Removes the link and the rule text from the Linked Task or linked Subtask with this id: it stays as it is, as a
    /// Task or Subtask that is not linked. False when no local item has this link.
    fn unlink_linked(&self, connector: &str, external_id: &str) -> Result<bool, StoreError>;

    /// Deletes the linked Project when no Linked Task is left in it; Tasks that are not linked stay, in no Project.
    /// False when a Linked Task is left in it, or when there is no such Project.
    fn delete_linked_project(&self, connector: &str, external_id: &str) -> Result<bool, StoreError>;

    fn drop_connector_project(&self, connector: &str, id: &str) -> Result<(), StoreError>;

    /// The local Task a Subtask of this external id belongs under: the Linked Task with that id, or the Task of the
    /// linked Subtask with that id. None when no local item has it.
    fn top_level_of(&self, connector: &str, external_id: &str) -> Result<Option<TaskId>, StoreError>;

    /// The local Subtask linked to `task`, under `parent`: stored last among the Subtasks of `parent` when new; else
    /// its title, description, done, due, repeats and Task rewritten and its position kept when the Task is the same.
    /// When a Linked Task has this link (it became a sub-task at the Connector), that Task's Subtasks move to `parent`
    /// and the Task is deleted, in the same step.
    fn put_linked_subtask(
        &self,
        connector: &str,
        parent: TaskId,
        task: &RemoteTask,
    ) -> Result<SubtaskId, StoreError>;

    /// The local Task linked to `task`: stored last in the Rank when new; else title, description, done, due, repeats
    /// and Project rewritten and its position kept. When a linked Subtask has this link (it became a top-level task at
    /// the Connector), that Subtask is deleted and the Task is stored last in the Rank.
    fn put_linked_task(
        &self,
        connector: &str,
        project: ProjectId,
        task: &RemoteTask,
    ) -> Result<TaskId, StoreError>;
}

/// A voice note could not be turned into text. The text holds a status or a cause, never audio or a transcript.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TranscriptionError {
    /// No transcription server is configured, or it did not answer. The device keeps the voice note and sends it
    /// again.
    #[error("transcription unavailable: {0}")]
    Unavailable(String),
    /// The server answered and could not transcribe this audio. Sending it again gives the same answer.
    #[error("transcription failed: {0}")]
    Failed(String),
    /// The user switched transcription off, or it is not installed (ADR 0068). The device keeps the voice note and
    /// sends it again. The text says why, for the user.
    #[error("transcription off: {0}")]
    Off(String),
}

/// Turns the audio of a voice note into text on this machine (ADR 0056). The audio is held in memory for the call
/// and nowhere else.
#[async_trait]
pub trait Transcriber: Send + Sync {
    /// The words spoken in `audio`, a WAV file. Empty when nothing was said.
    async fn transcribe(&self, audio: Vec<u8>) -> Result<String, TranscriptionError>;
}

/// No transcription server configured.
pub struct NoTranscriber;

#[async_trait]
impl Transcriber for NoTranscriber {
    async fn transcribe(&self, _: Vec<u8>) -> Result<String, TranscriptionError> {
        Err(TranscriptionError::Unavailable("no transcription server is configured".into()))
    }
}

/// Whether the Whisper server answers, and who started it (ADR 0068).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpeechServerState {
    /// No server answers.
    Stopped,
    /// The backend started a server with this model, and it is loading the model.
    Loading { model: String },
    /// The backend started a server with this model, and it answers.
    Running { model: String },
    /// A server the backend did not start answers, such as one from `make whisper`. The backend never stops it.
    Elsewhere,
}

/// What the install is doing, in the background (ADR 0068).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallState {
    Idle,
    /// Installing the `whisper-server` program.
    Program,
    /// Downloading a model: the bytes on disk so far, out of `total`.
    Model {
        model: String,
        done: u64,
        total: u64,
    },
    /// The last install stopped. The text says where, for the user; it holds no personal data.
    Failed(String),
}

/// What the machine has for transcription, as the Whisper server adapter finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeechStatus {
    /// Whether a server address is configured at all. Without one nothing below applies.
    pub configured: bool,
    /// The path of the `whisper-server` program found, or None.
    pub program: Option<String>,
    /// How the install gets the program here, such as "Homebrew"; None when it cannot on this machine.
    pub installer: Option<String>,
    /// The names of the models on disk, of [`crate::transcription::SPEECH_MODELS`].
    pub installed: Vec<String>,
    pub server: SpeechServerState,
    pub install: InstallState,
}

/// Why no server can transcribe now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotReady {
    /// The program or the model is not here. The text says which, for the user.
    NotInstalled(String),
    /// The server did not start or did not load the model.
    Failed(String),
}

/// Why an install did not start.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InstallRefusal {
    #[error("an install is already running")]
    Running,
    #[error("no transcription server is configured")]
    NotConfigured,
}

/// Runs whisper.cpp's `whisper-server` on this machine, on demand, and installs it (ADR 0068). The service decides
/// when; this port only does it.
#[async_trait]
pub trait SpeechServer: Send + Sync {
    async fn status(&self) -> SpeechStatus;

    /// Returns once a server answers that transcribes with `model`. Starts one when none answers, and starts it again
    /// when the one it started has another model. A server it did not start is used as it is.
    async fn ready(&self, model: &'static SpeechModel) -> Result<(), NotReady>;

    /// Stops the server it started, so its memory is free. Does nothing to a server it did not start.
    async fn stop(&self);

    /// Starts the install in the background: the program when it is not found, then `model` when it is not on disk.
    fn install(&self, model: &'static SpeechModel) -> Result<(), InstallRefusal>;

    /// Deletes the file of `model`, after it stops a server it started with it.
    async fn remove(&self, model: &'static SpeechModel) -> Result<(), StoreError>;
}

/// No transcription server configured: `transcription.base_url` is empty.
pub struct NoSpeechServer;

#[async_trait]
impl SpeechServer for NoSpeechServer {
    async fn status(&self) -> SpeechStatus {
        SpeechStatus {
            configured: false,
            program: None,
            installer: None,
            installed: Vec::new(),
            server: SpeechServerState::Stopped,
            install: InstallState::Idle,
        }
    }

    async fn ready(&self, _: &'static SpeechModel) -> Result<(), NotReady> {
        Err(NotReady::NotInstalled(
            "No transcription server is configured: transcription.base_url is empty".into(),
        ))
    }

    async fn stop(&self) {}

    fn install(&self, _: &'static SpeechModel) -> Result<(), InstallRefusal> {
        Err(InstallRefusal::NotConfigured)
    }

    async fn remove(&self, _: &'static SpeechModel) -> Result<(), StoreError> {
        Ok(())
    }
}

/// A chat model the user can download (ADR 0092), as the Makefile's catalog names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogModel {
    /// The name of its folder, and what the model server calls it.
    pub name: String,
    /// Its repository on Hugging Face.
    pub repo: String,
    /// Its size for the user, such as "16.9 GB".
    pub size: String,
    /// The files to fetch from the repository; empty for all of them.
    pub files: Vec<String>,
    /// Why it is in the catalog, in a sentence for the user.
    pub note: String,
    /// The machine it runs well on, for the user.
    pub fits: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelOnDisk {
    Absent,
    /// A download from here stopped part way. The next one goes on from there.
    Partial,
    /// Its folder exists without the mark of a finished download: put there by hand, or by a `make` that did not
    /// finish. A download from here leaves it alone.
    Unmanaged,
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelDownload {
    Idle,
    /// `total` is 0 until the size of the files is known.
    Running {
        model: String,
        done: u64,
        total: u64,
    },
    /// The words are for the user.
    Failed {
        model: String,
        problem: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadableModels {
    pub models: Vec<(CatalogModel, ModelOnDisk)>,
    pub download: ModelDownload,
    pub login: HubLogin,
}

/// The user's login at Hugging Face, which makes the downloads faster (ADR 0092).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HubLogin {
    LoggedOut {
        /// Why the last login did not work, for the user.
        problem: Option<String>,
    },
    /// The user opens `url` in a browser and enters `code` there.
    Waiting {
        url: String,
        code: String,
    },
    LoggedIn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadRefusal {
    NotInCatalog,
    /// One download runs at a time.
    Running,
    /// It is on disk, or its folder is not one this can touch.
    OnDisk,
}

/// Fetches the chat models of a fixed catalog into the folder the model server reads (ADR 0092).
#[async_trait]
pub trait ModelDownloads: Send + Sync {
    fn list(&self) -> DownloadableModels;

    /// Starts the download in the background.
    fn start(&self, model: &str) -> Result<(), DownloadRefusal>;

    /// Starts a login and returns once `list` says how it goes on. A login that waits already is replaced.
    async fn log_in(&self);
}

/// The backend was started without a catalog.
pub struct NoModelDownloads;

#[async_trait]
impl ModelDownloads for NoModelDownloads {
    fn list(&self) -> DownloadableModels {
        DownloadableModels {
            models: Vec::new(),
            download: ModelDownload::Idle,
            login: HubLogin::LoggedOut { problem: None },
        }
    }

    fn start(&self, _: &str) -> Result<(), DownloadRefusal> {
        Err(DownloadRefusal::NotInCatalog)
    }

    async fn log_in(&self) {}
}

/// The folder the Notebook is kept in, such as an Obsidian vault (ADR 0025). Paths are relative to it. A file is
/// owned when the folder wrote it; the folder never writes over or deletes a file it does not own.
pub trait NotebookFolder: Send + Sync {
    /// The file at `path`, or None when there is none.
    fn read(&self, path: &str) -> Result<Option<String>, StoreError>;

    /// Writes `content` to `path` when the file still holds `expected`, or is absent when `expected` is None, so an
    /// edit the user made since the last read is never written over. False when it did not write.
    fn write(&self, path: &str, content: &str, expected: Option<&str>) -> Result<bool, StoreError>;

    /// Deletes the owned file at `path`. Does nothing when it is absent or not owned.
    fn delete(&self, path: &str) -> Result<(), StoreError>;

    /// The owned files, and what a write that stopped part way left behind.
    fn owned(&self) -> Result<Vec<String>, StoreError>;
}

/// A Vault operation was refused or failed. The text is fixed and may be told to the model: it names a rule or the
/// kind of failure, never note text.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("vault: {0}")]
pub struct VaultError(pub String);

/// One entry of a folder in the Vault. `path` is relative to the Vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultEntry {
    pub path: String,
    pub folder: bool,
}

/// A note as read, cut when it was longer than the read limit. A cut note has no version (ADR 0064).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultText {
    pub text: String,
    pub truncated: bool,
    pub version: Option<String>,
}

/// The whole of a note that may be changed or trashed, with its version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WholeNote {
    /// The note's path relative to the Vault, as the file system resolves it.
    pub path: String,
    pub text: String,
    pub version: String,
}

/// The fixed texts the model is told when a note it names cannot be changed (ADR 0064).
pub const NOTE_CHANGED: &str = "The note changed since you read it, so nothing was changed. Read it again.";
pub const NOTE_CUT: &str = "The note is longer than a read returns, so it cannot be changed or trashed.";

/// The user's Vault on this machine (ADR 0037). Paths are relative to `vault.root`, checked with
/// `pa_domain::vault::vault_path`, and never resolve outside it, also through a link; hidden folders such as
/// `.obsidian` and `.trash`, and the Notebook folder when it lies inside the Vault, are never read. Notes are
/// Markdown or text files.
pub trait VaultFolder: Send + Sync {
    /// The folder at `path`, `~` expanded and resolved, when it is an existing folder.
    fn resolve(&self, path: &str) -> Result<std::path::PathBuf, VaultError>;

    /// The folders and notes directly in `folder`, folders first.
    fn list(&self, vault: &Vault, folder: &str) -> Result<Vec<VaultEntry>, VaultError>;

    fn read(&self, vault: &Vault, note: &str) -> Result<VaultText, VaultError>;

    /// Whether a note is at `note`, found the way `read` finds it: links inside the Vault are followed, and the case of
    /// the name is the file system's. `Ok(false)` when the note or a folder on its way is not there. Any other failure
    /// is an error, so a failure is never taken for a note that is gone.
    fn exists(&self, vault: &Vault, note: &str) -> Result<bool, VaultError>;

    /// The notes whose path or text holds every word of `query`, ignoring case: matches in the path first, then
    /// the most recently changed. At most `limit`.
    fn search(&self, vault: &Vault, query: &str, limit: usize) -> Result<Vec<VaultNote>, VaultError>;

    /// The `limit` most recently changed notes, newest first.
    fn recent(&self, vault: &Vault, limit: usize) -> Result<Vec<VaultNote>, VaultError>;

    /// Writes a new note at `note`, relative to the Vault (ADR 0064), and returns its path. Never writes over a file.
    fn create(&self, vault: &Vault, note: &str, content: &str) -> Result<String, VaultError>;

    /// The whole of the note at `note`, checked with `pa_domain::vault::note_to_change`. Refused with [`NOTE_CUT`]
    /// when it is longer than a read returns.
    fn whole(&self, vault: &Vault, note: &str) -> Result<WholeNote, VaultError>;

    /// Writes `text` over the note while its version is still `version`, else refuses with [`NOTE_CHANGED`]. Writes a
    /// file next to the note and renames it over the note.
    fn replace(&self, vault: &Vault, note: &str, version: &str, text: &str) -> Result<(), VaultError>;

    /// Moves the note to `.trash/` at the top of the Vault while its version is still `version`, else refuses with
    /// [`NOTE_CHANGED`]. Returns its path in `.trash/`. Never deletes.
    fn trash(&self, vault: &Vault, note: &str, version: &str) -> Result<String, VaultError>;

    /// Where [`VaultFolder::trash`] would move the note now, relative to the Vault, or why it could not. Makes nothing.
    fn trash_destination(&self, vault: &Vault, note: &str) -> Result<String, VaultError>;

    /// Erase Everything with the Vault notes (ADR 0041): deletes the note the assistant wrote at `note`, relative to
    /// the Vault, only while its text is still exactly `content`. A note the user changed stays. Follows no link.
    fn erase_written(&self, vault: &Vault, note: &str, content: &str) -> Result<WrittenNote, VaultError>;

    /// The text of `note` and its sync conflict files (ADR 0063, ADR 0064). Refused when there are none, or when one of them is
    /// longer than the read limit, since the model could not have read it in full. Follows no link.
    fn sync_conflict(&self, vault: &Vault, note: &str) -> Result<SyncConflict, VaultError>;

    /// Every note that has sync conflict files next to it, with how many, sorted by path (ADR 0063). Skips what a
    /// walk of the Vault skips and the sync conflicts folder of the writable folder, where a merge of ADR 0063 moved them.
    fn sync_conflicts(&self, vault: &Vault) -> Result<Vec<ConflictedNote>, VaultError>;
}

/// A note with the sync conflict files next to it (ADR 0063), each read in full. `conflicts` are paths relative to the
/// Vault, sorted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncConflict {
    pub text: String,
    pub conflicts: Vec<String>,
}

/// What became of a note the assistant wrote when Erase Everything was asked to take it too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrittenNote {
    Erased,
    /// Its text is not what the assistant wrote, so it stays.
    Changed,
    /// No note is there any more.
    Gone,
}

/// No Vault can be used, as in the evaluations.
pub struct NoVault;

impl VaultFolder for NoVault {
    fn resolve(&self, _: &str) -> Result<std::path::PathBuf, VaultError> {
        Err(VaultError("no vault can be used here".into()))
    }

    fn list(&self, _: &Vault, _: &str) -> Result<Vec<VaultEntry>, VaultError> {
        Ok(Vec::new())
    }

    fn read(&self, _: &Vault, _: &str) -> Result<VaultText, VaultError> {
        Err(VaultError("no such note".into()))
    }

    fn exists(&self, _: &Vault, _: &str) -> Result<bool, VaultError> {
        Err(VaultError("no vault can be used here".into()))
    }

    fn search(&self, _: &Vault, _: &str, _: usize) -> Result<Vec<VaultNote>, VaultError> {
        Ok(Vec::new())
    }

    fn recent(&self, _: &Vault, _: usize) -> Result<Vec<VaultNote>, VaultError> {
        Ok(Vec::new())
    }

    fn create(&self, _: &Vault, _: &str, _: &str) -> Result<String, VaultError> {
        Err(VaultError("no vault can be used here".into()))
    }

    fn whole(&self, _: &Vault, _: &str) -> Result<WholeNote, VaultError> {
        Err(VaultError("no such note".into()))
    }

    fn replace(&self, _: &Vault, _: &str, _: &str, _: &str) -> Result<(), VaultError> {
        Err(VaultError("no vault can be used here".into()))
    }

    fn trash(&self, _: &Vault, _: &str, _: &str) -> Result<String, VaultError> {
        Err(VaultError("no vault can be used here".into()))
    }

    fn trash_destination(&self, _: &Vault, _: &str) -> Result<String, VaultError> {
        Err(VaultError("no vault can be used here".into()))
    }

    fn erase_written(&self, _: &Vault, _: &str, _: &str) -> Result<WrittenNote, VaultError> {
        Ok(WrittenNote::Gone)
    }

    fn sync_conflict(&self, _: &Vault, _: &str) -> Result<SyncConflict, VaultError> {
        Err(VaultError("no vault can be used here".into()))
    }

    fn sync_conflicts(&self, _: &Vault) -> Result<Vec<ConflictedNote>, VaultError> {
        Err(VaultError("no vault can be used here".into()))
    }
}

/// The Vault the user chose in the client (ADR 0037), which takes the place of the configured one.
pub trait VaultSettingStore: Send + Sync {
    fn saved_vault(&self) -> Result<Option<VaultChoice>, StoreError>;

    fn save_vault(&self, choice: &VaultChoice) -> Result<(), StoreError>;

    fn forget_vault(&self) -> Result<(), StoreError>;
}

/// The Message a Page edit was read back as, while its Extraction has not run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingEdit {
    pub session_id: SessionId,
    pub message_id: MessageId,
}

/// A Notebook page as the assistant last wrote it or read it back, and its Page sources. `source_hash` is None when
/// the page is due to be written again. `from_sources_only` is set when a source was erased or corrected: `content`
/// can still hold the wording that is gone, so the next version is written from the sources alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenPage {
    pub path: String,
    pub title: String,
    pub content: String,
    pub source_hash: Option<String>,
    pub sources: Vec<FactId>,
    pub from_sources_only: bool,
    pub pending_edit: Option<PendingEdit>,
}

pub trait PageSources: Send + Sync {
    fn all(&self) -> Result<Vec<WrittenPage>, StoreError>;

    /// Replaces the page at its path. Fails when a source does not exist.
    fn save(&self, page: &WrittenPage) -> Result<(), StoreError>;

    fn delete(&self, path: &str) -> Result<(), StoreError>;

    /// The pages with the Fact among their sources.
    fn citing(&self, fact_id: FactId) -> Result<Vec<String>, StoreError>;

    /// Takes the Facts out of the sources of every page that cites them and marks those pages to be written again
    /// from their sources alone. Erase calls it before it destroys a Fact; Correct, before it rewrites one.
    fn release(&self, fact_ids: &[FactId]) -> Result<Vec<String>, StoreError>;
}

pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        let now = Utc::now();
        // Stored instants have microsecond precision; minting them at that precision keeps a read equal to a write.
        DateTime::from_timestamp_micros(now.timestamp_micros()).unwrap_or(now)
    }
}

/// The Attachments the user uploaded, with their bytes (ADR 0059). Personal Data: Erase Everything destroys them with
/// the Messages.
pub trait AttachmentStore: Send + Sync {
    /// Stores an upload under its id. An id already stored keeps what it holds: the client sends an upload again
    /// after a lost answer.
    fn save(&self, attachment: &Attachment, bytes: &[u8]) -> Result<(), StoreError>;

    fn find(&self, id: AttachmentId) -> Result<Option<Attachment>, StoreError>;

    /// The Message the Attachment was sent with; None while it is not sent.
    fn message_of(&self, id: AttachmentId) -> Result<Option<MessageId>, StoreError>;

    fn bytes(&self, id: AttachmentId) -> Result<Option<Vec<u8>>, StoreError>;

    /// Joins the uploads to the Message they were sent with, in this order.
    fn attach(&self, message_id: MessageId, ids: &[AttachmentId]) -> Result<(), StoreError>;

    /// Destroys the uploads no Message names that were stored before `before`; returns how many.
    fn erase_unsent(&self, before: DateTime<Utc>) -> Result<usize, StoreError>;
}

/// Reads the text of a PDF or a Word document, None when the file holds no text it can read, and draws the pages
/// of a PDF that hold pictures (ADR 0059).
pub trait DocumentReader: Send + Sync {
    fn text(&self, format: DocumentFormat, bytes: &[u8]) -> Option<String>;

    /// The first `limit` pages of a PDF that hold a picture, each as a PNG file.
    fn page_images(&self, pdf: &[u8], limit: usize) -> Vec<Vec<u8>>;
}
