//! In-memory fakes of the outbound ports. They keep the contracts the ports document, so the services can be
//! tested through their own interfaces without SQLite or a model server.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use pa_domain::consolidation::ThreadSummaryPrompt;
use pa_domain::context::{Context, SessionState};
use pa_domain::extraction::{ExtractionPrompt, ExtractionReply};
use pa_domain::model::{
    AssistantMessage, Fact, FactId, Message, MessageId, ModelPart, Provenance, Session, SessionId, Subject,
    Thread, ThreadId, ThreadSummary,
};

use crate::port::outbound::{
    Clock, FactStore, ListedSession, ModelError, ModelGateway, PendingExtraction, ReplyStats, ReplyStreams,
    SessionRepository, SessionStateStore, StoreError, StreamedReply, ThreadStore, ThreadSummaryStore,
    Transactions,
};
use crate::service::Ports;

#[derive(Default)]
struct State {
    facts: Vec<Fact>,
    sessions: Vec<Session>,
    pending_extractions: Vec<(MessageId, usize)>,
    states: HashMap<SessionId, SessionState>,
    threads: Vec<Thread>,
    summaries: HashMap<ThreadId, ThreadSummary>,
    pending_consolidations: Vec<ThreadId>,
}

/// Every store port over one in-memory state. Transactions run their work without isolation or rollback.
#[derive(Default)]
pub struct InMemoryStore {
    state: Mutex<State>,
}

impl InMemoryStore {
    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.state.lock().expect("store lock"))
    }

    pub fn facts(&self) -> Vec<Fact> {
        self.with(|s| s.facts.clone())
    }
}

fn words(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 2)
        .map(str::to_lowercase)
        .collect()
}

fn cosine_distance(a: &[f32], b: &[f32]) -> f64 {
    let dot: f64 = a.iter().zip(b).map(|(x, y)| f64::from(*x) * f64::from(*y)).sum();
    let norm = |v: &[f32]| v.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>().sqrt();
    1.0 - dot / (norm(a) * norm(b))
}

fn newest_first(mut facts: Vec<Fact>) -> Vec<Fact> {
    facts.sort_by_key(|f| std::cmp::Reverse(f.valid_from));
    facts
}

impl FactStore for InMemoryStore {
    fn save(&self, fact: &Fact) -> Result<(), StoreError> {
        if fact.provenance == Provenance::Inferred && fact.subject != Subject::User {
            return Err(StoreError("no inferred Fact about a Relation".into()));
        }
        self.with(|s| {
            if s.facts.iter().any(|f| f.id == fact.id) {
                return Err(StoreError("duplicate fact id".into()));
            }
            s.facts.push(fact.clone());
            Ok(())
        })
    }

    fn find_by_id(&self, id: FactId) -> Result<Option<Fact>, StoreError> {
        Ok(self.with(|s| s.facts.iter().find(|f| f.id == id).cloned()))
    }

    fn search_by_keyword(&self, query: &str, limit: usize, min_score: f64) -> Result<Vec<Fact>, StoreError> {
        let query = words(query);
        let mut scored: Vec<(usize, Fact)> = self.with(|s| {
            s.facts
                .iter()
                .filter(|f| f.is_current())
                .map(|f| (words(&f.statement).intersection(&query).count(), f.clone()))
                .filter(|(score, _)| *score > 0 && *score as f64 >= min_score)
                .collect()
        });
        scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        Ok(scored.into_iter().take(limit).map(|(_, f)| f).collect())
    }

    fn search_by_embedding(
        &self,
        embedding: &[f32],
        limit: usize,
        max_distance: f64,
    ) -> Result<Vec<Fact>, StoreError> {
        let mut near: Vec<(f64, Fact)> = self.with(|s| {
            s.facts
                .iter()
                .filter(|f| f.is_current())
                .filter_map(|f| f.embedding.as_ref().map(|e| (cosine_distance(e, embedding), f.clone())))
                .filter(|(distance, _)| *distance <= max_distance)
                .collect()
        });
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ok(near.into_iter().take(limit).map(|(_, f)| f).collect())
    }

    fn find_current_without_embedding(&self, limit: usize) -> Result<Vec<Fact>, StoreError> {
        Ok(self.with(|s| {
            s.facts.iter().filter(|f| f.is_current() && f.embedding.is_none()).take(limit).cloned().collect()
        }))
    }

    fn set_embedding(&self, id: FactId, embedding: &[f32]) -> Result<(), StoreError> {
        self.with(|s| {
            s.facts.iter_mut().filter(|f| f.id == id).for_each(|f| f.embedding = Some(embedding.to_vec()))
        });
        Ok(())
    }

    fn find_current_by_thread(&self, thread_id: ThreadId, limit: usize) -> Result<Vec<Fact>, StoreError> {
        let facts = self.with(|s| {
            s.facts.iter().filter(|f| f.is_current() && f.thread_id == Some(thread_id)).cloned().collect()
        });
        Ok(newest_first(facts).into_iter().take(limit).collect())
    }

    fn find_current_preferences(&self) -> Result<Vec<Fact>, StoreError> {
        Ok(newest_first(self.with(|s| {
            s.facts
                .iter()
                .filter(|f| f.is_current() && f.part == Some(ModelPart::Preference))
                .cloned()
                .collect()
        })))
    }

    fn find_current_backstory(&self) -> Result<Vec<Fact>, StoreError> {
        Ok(newest_first(self.with(|s| {
            s.facts
                .iter()
                .filter(|f| {
                    f.is_current()
                        && f.part == Some(ModelPart::Backstory)
                        && f.provenance != Provenance::Inferred
                })
                .cloned()
                .collect()
        })))
    }

    fn find_current_terms(&self, thread_id: ThreadId) -> Result<Vec<Fact>, StoreError> {
        Ok(newest_first(self.with(|s| {
            s.facts
                .iter()
                .filter(|f| {
                    f.is_current() && f.part == Some(ModelPart::Term) && f.thread_id == Some(thread_id)
                })
                .cloned()
                .collect()
        })))
    }

    fn find_by_messages(&self, message_ids: &[MessageId]) -> Result<Vec<Fact>, StoreError> {
        let mut facts: Vec<Fact> =
            self.with(|s| s.facts.iter().filter(|f| message_ids.contains(&f.message_id)).cloned().collect());
        facts.sort_by_key(|f| f.valid_from);
        Ok(facts)
    }

    fn supersede(&self, id: FactId, at: DateTime<Utc>) -> Result<(), StoreError> {
        self.with(|s| {
            s.facts.iter_mut().filter(|f| f.id == id && f.is_current()).for_each(|f| f.valid_to = Some(at))
        });
        Ok(())
    }

    fn correct(&self, id: FactId, statement: &str, embedding: Option<&[f32]>) -> Result<(), StoreError> {
        self.with(|s| {
            s.facts.iter_mut().filter(|f| f.id == id).for_each(|f| {
                f.statement = statement.to_string();
                f.embedding = embedding.map(<[f32]>::to_vec);
            })
        });
        Ok(())
    }

    fn erase(&self, id: FactId) -> Result<(), StoreError> {
        self.with(|s| {
            if s.summaries.values().any(|summary| summary.made_from.contains(&id)) {
                return Err(StoreError("a Thread summary is made from the Fact".into()));
            }
            s.facts.retain(|f| f.id != id);
            Ok(())
        })
    }
}

impl SessionRepository for InMemoryStore {
    fn find(&self, id: &SessionId) -> Result<Option<Session>, StoreError> {
        Ok(self.with(|s| s.sessions.iter().find(|session| &session.id == id).cloned()))
    }

    fn listed(&self) -> Result<Vec<ListedSession>, StoreError> {
        let mut listed: Vec<ListedSession> = self.with(|s| {
            s.sessions
                .iter()
                .filter(|session| session.user_messages().next().is_some())
                .map(|session| ListedSession {
                    id: session.id.clone(),
                    opened_at: session.opened_at,
                    closed_at: session.closed_at,
                    thread_id: session.thread_id,
                    title: session.title.clone(),
                })
                .collect()
        });
        listed.sort_by_key(|l| std::cmp::Reverse(l.opened_at));
        Ok(listed)
    }

    fn all(&self) -> Result<Vec<Session>, StoreError> {
        Ok(self.with(|s| s.sessions.clone()))
    }

    fn open(&self, session: &Session) -> Result<SessionId, StoreError> {
        Ok(self.with(|s| {
            if let Some(existing) = session
                .client_group_ref
                .as_ref()
                .and_then(|r| s.sessions.iter().find(|other| other.client_group_ref.as_ref() == Some(r)))
            {
                return existing.id.clone();
            }
            s.sessions.push(Session { messages: Vec::new(), ..session.clone() });
            session.id.clone()
        }))
    }

    fn update(
        &self,
        id: &SessionId,
        change: &mut dyn FnMut(&mut Session),
    ) -> Result<Option<Session>, StoreError> {
        Ok(self.with(|s| {
            let session = s.sessions.iter_mut().find(|session| &session.id == id)?;
            let messages = session.messages.clone();
            change(session);
            session.messages = messages;
            Some(session.clone())
        }))
    }

    fn append(&self, id: &SessionId, messages: &[Message]) -> Result<Vec<Message>, StoreError> {
        Ok(self.with(|s| {
            let known: HashSet<MessageId> =
                s.sessions.iter().flat_map(|x| x.messages.iter().map(Message::id)).collect();
            let Some(session) = s.sessions.iter_mut().find(|session| &session.id == id) else {
                return Vec::new();
            };
            let mut appended: Vec<Message> = Vec::new();
            for message in messages {
                if !known.contains(&message.id()) && !appended.iter().any(|m| m.id() == message.id()) {
                    session.messages.push(message.clone());
                    appended.push(message.clone());
                }
            }
            appended
        }))
    }

    fn append_reply(&self, id: &SessionId, reply: &AssistantMessage) -> Result<(), StoreError> {
        if !self.append(id, &[Message::Assistant(reply.clone())])?.is_empty() {
            self.with(|s| s.pending_extractions.push((reply.id, 0)));
        }
        Ok(())
    }

    fn pending_extractions(&self) -> Result<Vec<PendingExtraction>, StoreError> {
        Ok(self.with(|s| {
            s.pending_extractions
                .iter()
                .filter_map(|(reply_id, chunks_done)| {
                    s.sessions
                        .iter()
                        .find(|session| session.messages.iter().any(|m| m.id() == *reply_id))
                        .map(|session| PendingExtraction {
                            session_id: session.id.clone(),
                            reply_id: *reply_id,
                            chunks_done: *chunks_done,
                        })
                })
                .collect()
        }))
    }

    fn chunk_extracted(&self, reply_id: MessageId) -> Result<(), StoreError> {
        self.with(|s| {
            s.pending_extractions.iter_mut().filter(|(id, _)| *id == reply_id).for_each(|(_, n)| *n += 1)
        });
        Ok(())
    }

    fn extraction_done(&self, reply_id: MessageId) -> Result<(), StoreError> {
        self.with(|s| s.pending_extractions.retain(|(id, _)| *id != reply_id));
        Ok(())
    }
}

impl SessionStateStore for InMemoryStore {
    fn find(&self, id: &SessionId) -> Result<Option<SessionState>, StoreError> {
        Ok(self.with(|s| s.states.get(id).cloned()))
    }

    fn save(&self, id: &SessionId, state: &SessionState) -> Result<(), StoreError> {
        self.with(|s| s.states.insert(id.clone(), state.clone()));
        Ok(())
    }
}

impl ThreadStore for InMemoryStore {
    fn all(&self) -> Result<Vec<Thread>, StoreError> {
        let mut threads = self.with(|s| s.threads.clone());
        threads.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(threads)
    }

    fn find(&self, id: ThreadId) -> Result<Option<Thread>, StoreError> {
        Ok(self.with(|s| s.threads.iter().find(|t| t.id == id).cloned()))
    }

    fn save(&self, thread: &Thread) -> Result<(), StoreError> {
        self.with(|s| {
            if !s
                .threads
                .iter()
                .any(|t| t.id == thread.id || t.name.to_lowercase() == thread.name.to_lowercase())
            {
                s.threads.push(thread.clone());
            }
        });
        Ok(())
    }
}

impl ThreadSummaryStore for InMemoryStore {
    fn find(&self, thread_id: ThreadId) -> Result<Option<ThreadSummary>, StoreError> {
        Ok(self.with(|s| s.summaries.get(&thread_id).cloned()))
    }

    fn save(&self, summary: &ThreadSummary) -> Result<(), StoreError> {
        self.with(|s| {
            if summary.made_from.iter().any(|id| !s.facts.iter().any(|f| f.id == *id)) {
                return Err(StoreError("a summary is made from a Fact that does not exist".into()));
            }
            s.summaries.insert(summary.thread_id, summary.clone());
            Ok(())
        })
    }

    fn erase(&self, thread_id: ThreadId) -> Result<(), StoreError> {
        self.with(|s| s.summaries.remove(&thread_id));
        Ok(())
    }

    fn threads_made_from(&self, fact_id: FactId) -> Result<Vec<ThreadId>, StoreError> {
        Ok(self.with(|s| {
            s.summaries
                .values()
                .filter(|summary| summary.made_from.contains(&fact_id))
                .map(|summary| summary.thread_id)
                .collect()
        }))
    }

    fn erase_made_from(&self, fact_id: FactId) -> Result<Vec<ThreadId>, StoreError> {
        let threads = self.threads_made_from(fact_id)?;
        self.with(|s| threads.iter().for_each(|id| drop(s.summaries.remove(id))));
        Ok(threads)
    }

    fn mark_pending(&self, thread_ids: &[ThreadId]) -> Result<(), StoreError> {
        self.with(|s| {
            for id in thread_ids {
                if !s.pending_consolidations.contains(id) {
                    s.pending_consolidations.push(*id);
                }
            }
        });
        Ok(())
    }

    fn pending(&self) -> Result<Vec<ThreadId>, StoreError> {
        Ok(self.with(|s| s.pending_consolidations.clone()))
    }

    fn consolidated(&self, thread_id: ThreadId) -> Result<(), StoreError> {
        self.with(|s| s.pending_consolidations.retain(|id| *id != thread_id));
        Ok(())
    }
}

impl Transactions for InMemoryStore {
    fn run(&self, work: &mut dyn FnMut() -> Result<(), StoreError>) -> Result<(), StoreError> {
        work()
    }
}

type Embedder = Arc<dyn Fn(&str) -> Vec<f32> + Send + Sync>;

/// A model that answers from scripts and records what it was asked. Without a script, a reply is "ok", an
/// Extraction finds nothing and a summary is "Summary.". Without an embedder, embedding fails, as it does when the
/// embedding model does not answer.
#[derive(Default)]
pub struct ScriptedModel {
    replies: Mutex<VecDeque<Result<String, ModelError>>>,
    extractions: Mutex<VecDeque<Result<ExtractionReply, ModelError>>>,
    summaries: Mutex<VecDeque<Result<String, ModelError>>>,
    embedder: Mutex<Option<Embedder>>,
    pub contexts: Mutex<Vec<Context>>,
    pub extraction_prompts: Mutex<Vec<ExtractionPrompt>>,
    pub summary_prompts: Mutex<Vec<ThreadSummaryPrompt>>,
}

impl ScriptedModel {
    pub fn reply(&self, reply: Result<&str, ModelError>) {
        self.replies.lock().unwrap().push_back(reply.map(str::to_string));
    }

    pub fn extraction(&self, extraction: Result<ExtractionReply, ModelError>) {
        self.extractions.lock().unwrap().push_back(extraction);
    }

    pub fn summary(&self, summary: Result<&str, ModelError>) {
        self.summaries.lock().unwrap().push_back(summary.map(str::to_string));
    }

    pub fn embed_with(&self, embedder: impl Fn(&str) -> Vec<f32> + Send + Sync + 'static) {
        *self.embedder.lock().unwrap() = Some(Arc::new(embedder));
    }

    pub fn last_context(&self) -> Context {
        self.contexts.lock().unwrap().last().cloned().expect("the model was asked for a reply")
    }

    pub fn last_extraction_prompt(&self) -> ExtractionPrompt {
        self.extraction_prompts
            .lock()
            .unwrap()
            .last()
            .cloned()
            .expect("the model was asked for an Extraction")
    }

    fn embed(&self, text: &str) -> Result<Vec<f32>, ModelError> {
        let embedder = self.embedder.lock().unwrap().clone();
        embedder.map(|embed| embed(text)).ok_or_else(|| ModelError::Failed("no embedding model".into()))
    }
}

#[async_trait]
impl ModelGateway for ScriptedModel {
    async fn stream_reply(
        &self,
        context: &Context,
        on_delta: &(dyn for<'p> Fn(&'p str) + Send + Sync),
    ) -> Result<StreamedReply, ModelError> {
        self.contexts.lock().unwrap().push(context.clone());
        let text = self.replies.lock().unwrap().pop_front().unwrap_or_else(|| Ok("ok".into()))?;
        for piece in text.split_inclusive(' ') {
            on_delta(piece);
        }
        Ok(StreamedReply { text, prompt_tokens: None, completion_tokens: None })
    }

    async fn extract(&self, prompt: &ExtractionPrompt) -> Result<ExtractionReply, ModelError> {
        self.extraction_prompts.lock().unwrap().push(prompt.clone());
        self.extractions.lock().unwrap().pop_front().unwrap_or_else(|| Ok(ExtractionReply::default()))
    }

    async fn summarize(&self, prompt: &ThreadSummaryPrompt) -> Result<String, ModelError> {
        self.summary_prompts.lock().unwrap().push(prompt.clone());
        self.summaries.lock().unwrap().pop_front().unwrap_or_else(|| Ok("Summary.".into()))
    }

    async fn embed_statements(&self, statements: &[String]) -> Result<Vec<Vec<f32>>, ModelError> {
        statements.iter().map(|s| self.embed(s)).collect()
    }

    async fn embed_query(&self, query: &str) -> Result<Vec<f32>, ModelError> {
        self.embed(query)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum StreamEvent {
    Delta { session_id: SessionId, piece: String },
    Done { session_id: SessionId, reply: AssistantMessage, stats: ReplyStats },
    Failed { session_id: SessionId, answers: Vec<MessageId> },
}

#[derive(Default)]
pub struct RecordingStreams {
    pub events: Mutex<Vec<StreamEvent>>,
}

impl ReplyStreams for RecordingStreams {
    fn delta(&self, session_id: &SessionId, _: &[MessageId], piece: &str, _: ReplyStats) {
        self.events
            .lock()
            .unwrap()
            .push(StreamEvent::Delta { session_id: session_id.clone(), piece: piece.into() });
    }

    fn done(&self, session_id: &SessionId, reply: &AssistantMessage, stats: ReplyStats) {
        self.events.lock().unwrap().push(StreamEvent::Done {
            session_id: session_id.clone(),
            reply: reply.clone(),
            stats,
        });
    }

    fn failed(&self, session_id: &SessionId, answers: &[MessageId]) {
        self.events
            .lock()
            .unwrap()
            .push(StreamEvent::Failed { session_id: session_id.clone(), answers: answers.to_vec() });
    }
}

/// A clock that moves one second each time it is read, so instants order the way calls do.
pub struct SteppingClock {
    now: Mutex<DateTime<Utc>>,
}

impl SteppingClock {
    pub fn starting_at(start: DateTime<Utc>) -> Self {
        Self { now: Mutex::new(start) }
    }
}

impl Clock for SteppingClock {
    fn now(&self) -> DateTime<Utc> {
        let mut now = self.now.lock().unwrap();
        *now += Duration::seconds(1);
        *now
    }
}

/// The fakes, wired as the ports the services take.
pub struct Fakes {
    pub store: Arc<InMemoryStore>,
    pub model: Arc<ScriptedModel>,
    pub streams: Arc<RecordingStreams>,
}

impl Fakes {
    pub fn new() -> Self {
        Self {
            store: Arc::new(InMemoryStore::default()),
            model: Arc::new(ScriptedModel::default()),
            streams: Arc::new(RecordingStreams::default()),
        }
    }

    pub fn ports(&self) -> Ports {
        Ports {
            sessions: self.store.clone(),
            session_states: self.store.clone(),
            facts: self.store.clone(),
            threads: self.store.clone(),
            summaries: self.store.clone(),
            transactions: self.store.clone(),
            model: self.model.clone(),
            streams: self.streams.clone(),
            clock: Arc::new(SteppingClock::starting_at(
                "2026-09-24T10:00:00Z".parse().expect("valid instant"),
            )),
        }
    }
}

impl Default for Fakes {
    fn default() -> Self {
        Self::new()
    }
}
