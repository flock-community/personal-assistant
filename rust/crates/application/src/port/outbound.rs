//! What the core needs from the world. Storage ports are synchronous: the store is a local SQLite file and one
//! write is short. The model port is async: it is the only one that crosses a network (ADR 0002).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use pa_domain::consolidation::ThreadSummaryPrompt;
use pa_domain::context::{Context, SessionState};
use pa_domain::extraction::{ExtractionPrompt, ExtractionReply};
use pa_domain::model::{
    AssistantMessage, Fact, FactId, Message, MessageId, Session, SessionId, Thread, ThreadId, ThreadSummary,
};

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
}

pub trait FactStore: Send + Sync {
    /// Stores the Fact. Fails when a Fact with the same id exists, or when the Fact is inferred about a Relation.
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
}

pub trait SessionRepository: Send + Sync {
    fn find(&self, id: &SessionId) -> Result<Option<Session>, StoreError>;

    /// The Sessions with a Message from the user, newest first.
    fn listed(&self) -> Result<Vec<ListedSession>, StoreError>;

    fn all(&self) -> Result<Vec<Session>, StoreError>;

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

    /// Appends the reply and records its Extraction as pending, in one write.
    fn append_reply(&self, id: &SessionId, reply: &AssistantMessage) -> Result<(), StoreError>;

    /// The replies whose Extraction has not run, in the order they were appended.
    fn pending_extractions(&self) -> Result<Vec<PendingExtraction>, StoreError>;

    /// Records that the Extraction of one more chunk of the reply's long input ran.
    fn chunk_extracted(&self, reply_id: MessageId) -> Result<(), StoreError>;

    /// Records that the Extraction of the reply ran.
    fn extraction_done(&self, reply_id: MessageId) -> Result<(), StoreError>;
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

/// A streamed reply, with the token counts the model reported, when it reported them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamedReply {
    pub text: String,
    pub prompt_tokens: Option<usize>,
    pub completion_tokens: Option<usize>,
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

    /// One Extraction pass; the engine enforces the reply schema during sampling (ADR 0005).
    async fn extract(&self, prompt: &ExtractionPrompt) -> Result<ExtractionReply, ModelError>;

    /// The text of one Thread summary (Consolidation).
    async fn summarize(&self, prompt: &ThreadSummaryPrompt) -> Result<String, ModelError>;

    /// Embeds each Statement, in the order given (ADR 0017).
    async fn embed_statements(&self, statements: &[String]) -> Result<Vec<Vec<f32>>, ModelError>;

    /// Embeds the text Recall searches with (ADR 0017).
    async fn embed_query(&self, query: &str) -> Result<Vec<f32>, ModelError>;
}

/// The meters: how full the context window is and how fast the model writes. `tokens_per_second` counts from the
/// first token, so a cold model loading before it does not count against the speed.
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

    /// The reply to `answers` failed before it was stored: what was streamed of it is void.
    fn failed(&self, session_id: &SessionId, answers: &[MessageId]);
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
