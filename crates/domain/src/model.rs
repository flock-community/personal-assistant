use std::fmt;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::attachment::Attachment;
use crate::connector::ToolExchange;
use crate::context::{check_in_message, is_opening_message};
pub use crate::modes::{Mode, ModeId};

macro_rules! uuid_id {
    ($name:ident) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(pub Uuid);

        impl $name {
            pub fn mint() -> Self {
                Self(Uuid::new_v4())
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

uuid_id!(DelegationId);
uuid_id!(FactId);
uuid_id!(RelationId);
uuid_id!(MessageId);
uuid_id!(ThreadId);
uuid_id!(ApprovalId);
uuid_id!(DisclosureId);
uuid_id!(ProjectId);
uuid_id!(TaskId);
uuid_id!(SubtaskId);
uuid_id!(RoundId);
uuid_id!(ScheduledTaskId);
uuid_id!(MatterId);
uuid_id!(AttachmentId);

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionId(pub String);

impl SessionId {
    pub fn mint() -> Self {
        Self(Uuid::new_v4().to_string())
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ClientGroupRef(pub String);

/// Who a Fact is about: the user, by default, or a Relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Subject {
    User,
    Relation(RelationId),
}

/// Who said so. Not a confidence score.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Provenance {
    Asserted,
    Inferred,
    Confirmed,
}

impl Provenance {
    pub fn name(self) -> &'static str {
        match self {
            Provenance::Asserted => "asserted",
            Provenance::Inferred => "inferred",
            Provenance::Confirmed => "confirmed",
        }
    }
}

/// The durable part of the model of the user that a Fact belongs to, for the parts Context Assembly selects by part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModelPart {
    Preference,
    Backstory,
    Term,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    pub id: FactId,
    pub statement: String,
    pub subject: Subject,
    pub provenance: Provenance,
    pub valid_from: DateTime<Utc>,
    pub valid_to: Option<DateTime<Utc>>,
    pub thread_id: Option<ThreadId>,
    pub message_id: MessageId,
    /// None until the embedding model has embedded the Statement (ADR 0017).
    pub embedding: Option<Vec<f32>>,
    pub part: Option<ModelPart>,
    /// Set on a link Fact only: the user said that the Relation of `subject` and this one are one person (ADR 0007).
    pub linked_to: Option<RelationId>,
}

impl Fact {
    pub fn is_current(&self) -> bool {
        self.valid_to.is_none()
    }

    /// The Relations the Fact is about: its Subject, and the Relation a link Fact joins it to.
    pub fn relations(&self) -> Vec<RelationId> {
        let subject = match self.subject {
            Subject::Relation(id) => Some(id),
            Subject::User => None,
        };
        subject.into_iter().chain(self.linked_to).collect()
    }
}

/// A person in the user's life, created the first time the user names them plainly. Two spellings are two
/// Relations (ADR 0007).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relation {
    pub id: RelationId,
    pub name: String,
}

/// `start` and every Relation the current link Facts among `links` join to it, directly or through other Relations.
pub fn linked_relations(start: &[RelationId], links: &[Fact]) -> Vec<RelationId> {
    let pairs: Vec<Vec<RelationId>> = links
        .iter()
        .filter(|fact| fact.is_current() && fact.linked_to.is_some())
        .map(Fact::relations)
        .collect();
    let mut found: Vec<RelationId> = Vec::new();
    for id in start {
        if !found.contains(id) {
            found.push(*id);
        }
    }
    let mut next = 0;
    while next < found.len() {
        let id = found[next];
        for pair in pairs.iter().filter(|pair| pair.contains(&id)) {
            for other in pair {
                if !found.contains(other) {
                    found.push(*other);
                }
            }
        }
        next += 1;
    }
    found
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserMessage {
    pub id: MessageId,
    pub authored_at: DateTime<Utc>,
    pub text: String,
    /// The Mode the user sent this Message in.
    pub mode: ModeId,
    /// The files the user sent with it, in the order they were added (ADR 0059). Never their bytes.
    pub attachments: Vec<Attachment>,
}

impl UserMessage {
    pub fn new(id: MessageId, authored_at: DateTime<Utc>, text: impl Into<String>) -> Self {
        Self { id, authored_at, text: text.into(), mode: Mode::Sparring.id(), attachments: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssistantMessage {
    pub id: MessageId,
    pub authored_at: DateTime<Utc>,
    pub text: String,
    pub answers: Vec<MessageId>,
    /// The earlier Facts that were in the model input for this reply. Ids, not copies, so an erased Fact leaves
    /// nothing behind here (ADR 0001).
    pub recalled: Vec<FactId>,
}

/// A Connector call and its result, stored with the Session and kept in part 5 before the reply it led to (ADR
/// 0021). A Session does not list these: they are read apart and put in front of their reply when the history is
/// assembled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectorExchange {
    pub id: MessageId,
    pub authored_at: DateTime<Utc>,
    pub exchange: ToolExchange,
}

/// One turn in a Session, in either direction, or a Connector exchange in an assembled history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    User(UserMessage),
    Assistant(AssistantMessage),
    Exchange(ConnectorExchange),
}

impl Message {
    pub fn id(&self) -> MessageId {
        match self {
            Message::User(m) => m.id,
            Message::Assistant(m) => m.id,
            Message::Exchange(m) => m.id,
        }
    }

    pub fn authored_at(&self) -> DateTime<Utc> {
        match self {
            Message::User(m) => m.authored_at,
            Message::Assistant(m) => m.authored_at,
            Message::Exchange(m) => m.authored_at,
        }
    }

    pub fn text(&self) -> &str {
        match self {
            Message::User(m) => &m.text,
            Message::Assistant(m) => &m.text,
            Message::Exchange(m) => &m.exchange.result,
        }
    }

    pub fn as_user(&self) -> Option<&UserMessage> {
        match self {
            Message::User(m) => Some(m),
            _ => None,
        }
    }

    pub fn as_exchange(&self) -> Option<&ConnectorExchange> {
        match self {
            Message::Exchange(m) => Some(m),
            _ => None,
        }
    }
}

impl From<UserMessage> for Message {
    fn from(message: UserMessage) -> Self {
        Message::User(message)
    }
}

impl From<AssistantMessage> for Message {
    fn from(message: AssistantMessage) -> Self {
        Message::Assistant(message)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub id: SessionId,
    pub opened_at: DateTime<Utc>,
    pub client_group_ref: Option<ClientGroupRef>,
    pub messages: Vec<Message>,
    pub thread_id: Option<ThreadId>,
    pub closed_at: Option<DateTime<Utc>>,
    /// The name the first Extraction gave the Session.
    pub title: Option<String>,
    /// The user Messages whose reply the user stopped before it was stored. They stay unanswered.
    pub interrupted: Vec<MessageId>,
}

impl Session {
    pub fn new(id: SessionId, opened_at: DateTime<Utc>, client_group_ref: Option<ClientGroupRef>) -> Self {
        Self {
            id,
            opened_at,
            client_group_ref,
            messages: Vec::new(),
            thread_id: None,
            closed_at: None,
            title: None,
            interrupted: Vec::new(),
        }
    }

    pub fn is_closed(&self) -> bool {
        self.closed_at.is_some()
    }

    /// The Onboarding Session is the one the assistant opened with the opening Message. The assistant opens others too:
    /// with the check-in, with what a Scheduled Task wrote (ADR 0080) and with a mail to discuss (ADR 0058).
    pub fn is_onboarding(&self) -> bool {
        matches!(self.messages.first(), Some(Message::Assistant(m)) if is_opening_message(&m.text))
    }

    /// The Session the assistant opened with the check-in, asking for the day's focus.
    pub fn is_check_in(&self) -> bool {
        matches!(self.messages.first(), Some(Message::Assistant(m)) if m.text == check_in_message())
    }

    pub fn user_messages(&self) -> impl Iterator<Item = &UserMessage> {
        self.messages.iter().filter_map(Message::as_user)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thread {
    pub id: ThreadId,
    pub name: String,
}

/// The text Consolidation wrote about one Thread, and the Facts it was written from, so Erase finds it (ADR 0001).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadSummary {
    pub thread_id: ThreadId,
    pub text: String,
    pub made_from: Vec<FactId>,
}
