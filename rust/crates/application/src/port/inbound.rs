//! The use cases the inbound adapters drive: the HTTP API, the reply stream and the server-rendered pages.

use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use pa_domain::audit::AuditPage;
use pa_domain::model::{ClientGroupRef, Fact, FactId, MessageId, Session, SessionId, UserMessage};

use crate::port::outbound::StoreError;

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

/// A Session as the user sees it: its Messages, the name of its Thread, and the Facts its replies were given.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionView {
    pub session: Session,
    pub thread: Option<String>,
    /// The Facts the replies recalled. An erased Fact is absent.
    pub recalled: HashMap<FactId, Fact>,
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

    async fn get(&self, id: &SessionId) -> Result<Option<SessionView>, StoreError>;

    /// Every Session with a Message from the user, newest first.
    async fn list(&self) -> Result<Vec<SessionListItem>, StoreError>;

    /// Only the user closes a Session (ADR 0011). Closing twice keeps the first close time and consolidates once.
    async fn close(&self, id: &SessionId) -> Result<Option<SessionView>, StoreError>;

    /// The Notebook's Session log page, as Markdown.
    async fn notebook(&self) -> Result<String, StoreError>;

    /// The Audit Export: every Session, Thread and Subject as linked pages.
    async fn audit(&self) -> Result<Vec<AuditPage>, StoreError>;
}

#[async_trait]
pub trait Erase: Send + Sync {
    /// Destroys the Fact and every Thread summary made from it, then writes those summaries again (ADR 0001).
    async fn erase(&self, id: FactId) -> Result<(), StoreError>;
}

#[async_trait]
pub trait Consolidation: Send + Sync {
    /// Records the Threads of the closed Session as pending, then writes their summaries in the background.
    async fn consolidate(&self, session: &Session) -> Result<(), StoreError>;

    /// Writes the pending summaries and returns when they are written.
    async fn write_pending_summaries(&self);
}
