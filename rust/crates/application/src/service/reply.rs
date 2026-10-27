use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use pa_domain::context::{
    Context, ContextAssembler, MatchingThreads, SessionState, TokenCounter, Turn, system_framing, time_line,
};
use pa_domain::extraction::{ChunkPosition, ExtractionInput, ExtractionPlan, extraction_prompt};
use pa_domain::model::{
    AssistantMessage, Fact, FactId, Message, MessageId, ModelPart, Provenance, Session, SessionId, Subject,
    Thread, ThreadId, UserMessage,
};
use pa_domain::recall::{fuse, recall_queries};
use tokio::sync::{mpsc, oneshot};

use super::{ConsolidationService, Ports, kind};
use crate::port::outbound::{ModelError, PendingExtraction, ReplyStats, StoreError, in_transaction};
use crate::settings::Settings;

/// Recall, the reply and Extraction of each batch (ADR 0015). The batches of one Session run one at a time, in the
/// order they were queued; batches of different Sessions run in parallel.
pub struct ReplyService {
    core: Arc<Core>,
    queues: Mutex<HashMap<SessionId, mpsc::UnboundedSender<Job>>>,
}

enum Job {
    Reply(Vec<UserMessage>),
    PendingExtraction(PendingExtraction),
    Barrier(oneshot::Sender<()>),
}

struct Core {
    ports: Ports,
    settings: Settings,
    tokens: Arc<dyn TokenCounter>,
    consolidation: ConsolidationService,
}

#[derive(Debug, thiserror::Error)]
enum Failure {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Model(#[from] ModelError),
    #[error("{0}")]
    Invariant(&'static str),
}

impl ReplyService {
    pub fn new(
        ports: Ports,
        settings: Settings,
        tokens: Arc<dyn TokenCounter>,
        consolidation: ConsolidationService,
    ) -> Self {
        Self {
            core: Arc::new(Core { ports, settings, tokens, consolidation }),
            queues: Mutex::new(HashMap::new()),
        }
    }

    /// Queues the Recall, reply and Extraction of the batch and returns at once.
    pub fn reply_to(&self, session_id: &SessionId, batch: Vec<UserMessage>) {
        self.enqueue(session_id, Job::Reply(batch));
    }

    /// ADR 0015, Restart: queues the Extraction of each reply that has none, in the order of the replies. Called
    /// before the server takes batches, so a batch of the Session runs after them.
    pub fn resume_pending_extractions(&self) -> Result<usize, StoreError> {
        let pending = self.core.ports.sessions.pending_extractions()?;
        tracing::debug!(pending = pending.len(), "pending extractions");
        let count = pending.len();
        for extraction in pending {
            let session_id = extraction.session_id.clone();
            self.enqueue(&session_id, Job::PendingExtraction(extraction));
        }
        Ok(count)
    }

    /// Returns when the work queued for the Session before this call is done.
    pub async fn idle(&self, session_id: &SessionId) {
        let (done, wait) = oneshot::channel();
        self.enqueue(session_id, Job::Barrier(done));
        let _ = wait.await;
    }

    /// Returns when the work queued for every Session before this call is done.
    pub async fn all_idle(&self) {
        let sessions: Vec<SessionId> = self.queues.lock().expect("queues lock").keys().cloned().collect();
        for session_id in sessions {
            self.idle(&session_id).await;
        }
    }

    /// Runs the Recall, reply and Extraction of the batch now, outside the Session's queue.
    pub async fn reply_now(&self, session_id: &SessionId, batch: &[UserMessage]) {
        self.core.run(session_id, &Job::Reply(batch.to_vec())).await;
    }

    fn enqueue(&self, session_id: &SessionId, job: Job) {
        let mut queues = self.queues.lock().expect("queues lock");
        let sender =
            queues.entry(session_id.clone()).or_insert_with(|| self.spawn_worker(session_id.clone()));
        if let Err(mpsc::error::SendError(job)) = sender.send(job) {
            let sender = self.spawn_worker(session_id.clone());
            let _ = sender.send(job);
            queues.insert(session_id.clone(), sender);
        }
    }

    // A failure is logged and the next work of the Session still runs.
    fn spawn_worker(&self, session_id: SessionId) -> mpsc::UnboundedSender<Job> {
        let (sender, mut receiver) = mpsc::unbounded_channel::<Job>();
        let core = self.core.clone();
        tokio::spawn(async move {
            while let Some(job) = receiver.recv().await {
                core.run(&session_id, &job).await;
                if let Job::Barrier(done) = job {
                    let _ = done.send(());
                }
            }
        });
        sender
    }
}

impl Core {
    async fn run(&self, session_id: &SessionId, job: &Job) {
        let result = match job {
            Job::Reply(batch) => self.reply(session_id, batch).await,
            Job::PendingExtraction(pending) => self.pending_extraction(pending).await,
            Job::Barrier(_) => Ok(()),
        };
        if let Err(failure) = result {
            tracing::warn!(session = %session_id, error = kind(&failure), cause = failure_kind(&failure), "queued work failed");
        }
    }

    fn assembler(&self) -> ContextAssembler<'_> {
        ContextAssembler::new(self.settings.budget, self.tokens.as_ref())
    }

    async fn reply(&self, session_id: &SessionId, batch: &[UserMessage]) -> Result<(), Failure> {
        let ports = &self.ports;
        let Some(session) = ports.sessions.find(session_id)? else { return Ok(()) };
        let in_batch: HashSet<MessageId> = batch.iter().map(|m| m.id).collect();
        let history: Vec<Message> =
            session.messages.iter().filter(|m| !in_batch.contains(&m.id())).cloned().collect();
        let state = self.session_state(session_id)?;
        let read_back = self.read_back(&session, &history)?;
        let verbatim_turns = self.assembler().verbatim_turns(&history, state.as_ref(), batch, &read_back);
        let dropped_turns = history.len().saturating_sub(verbatim_turns.len());
        let known = self.durable_parts(session.thread_id)?;
        let recalled = if self.settings.parts.recalled {
            self.recall(&verbatim_turns, batch, &known.shown).await?
        } else {
            Vec::new()
        };
        let now = ports.clock.now();
        let context =
            self.assemble(&session, &history, state.as_ref(), &read_back, batch, &known, &recalled, now)?;
        tracing::debug!(
            session = %session_id,
            turns = context.messages.len(),
            recalled = recalled.len(),
            system_tokens = self.tokens.count(&context.system),
            dropped_turns,
            "contacting model"
        );

        let answers: Vec<MessageId> = batch.iter().map(|m| m.id).collect();
        let estimated_prompt = self.tokens.count(&context.system)
            + context.messages.iter().map(|m| self.tokens.count(m.text())).sum::<usize>();
        let meter = Mutex::new(ReplyMeter::new(estimated_prompt, self.settings.budget.window));
        let streams = ports.streams.clone();
        let on_delta = |piece: &str| {
            let stats = meter.lock().expect("meter lock").on_piece();
            streams.delta(session_id, &answers, piece, stats);
        };
        // Until the reply is stored, a failure voids what was streamed of it.
        let stored = async {
            let streamed = ports.model.stream_reply(&context, &on_delta).await?;
            let reply = AssistantMessage {
                id: MessageId::mint(),
                authored_at: ports.clock.now(),
                text: streamed.text.clone(),
                answers: answers.clone(),
                recalled: recalled.iter().map(|f| f.id).collect(),
            };
            ports.sessions.append_reply(session_id, &reply)?;
            let stats =
                meter.lock().expect("meter lock").done(streamed.prompt_tokens, streamed.completion_tokens);
            Ok::<_, Failure>((reply, stats))
        }
        .await;
        let (reply, stats) = match stored {
            Ok(stored) => stored,
            Err(failure) => {
                ports.streams.failed(session_id, &answers);
                return Err(failure);
            }
        };
        ports.streams.done(session_id, &reply, stats);
        tracing::debug!(
            session = %session_id,
            reply = %reply.id,
            reply_tokens = stats.completion_tokens,
            prompt_tokens = stats.prompt_tokens,
            tokens_per_second = format!("{:.1}", stats.tokens_per_second),
            "model replied"
        );
        self.extract(&session, &reply, &context, &verbatim_turns, &known.shown, &recalled, batch, 0).await
    }

    /// Runs the Extraction of a stored reply on the conversation the reply had. Context Assembly is pure (ADR 0012),
    /// so the stored Messages and the Facts the reply recalled give the same prompt, apart from Facts erased or
    /// changed since. A long input continues after the chunks whose Extraction ran.
    async fn pending_extraction(&self, pending: &PendingExtraction) -> Result<(), Failure> {
        let ports = &self.ports;
        let session = ports
            .sessions
            .find(&pending.session_id)?
            .ok_or(Failure::Invariant("no Session for a pending reply"))?;
        let index = session
            .messages
            .iter()
            .position(|m| m.id() == pending.reply_id)
            .ok_or(Failure::Invariant("no reply for a pending Extraction"))?;
        let Message::Assistant(reply) = session.messages[index].clone() else {
            return Err(Failure::Invariant("a pending Extraction names a user Message"));
        };
        let as_of_reply = Session { messages: session.messages[..index].to_vec(), ..session };
        let batch: Vec<UserMessage> =
            as_of_reply.user_messages().filter(|m| reply.answers.contains(&m.id)).cloned().collect();
        let in_batch: HashSet<MessageId> = batch.iter().map(|m| m.id).collect();
        let history: Vec<Message> =
            as_of_reply.messages.iter().filter(|m| !in_batch.contains(&m.id())).cloned().collect();
        let state = self.session_state(&as_of_reply.id)?;
        let read_back = self.read_back(&as_of_reply, &history)?;
        let verbatim_turns = self.assembler().verbatim_turns(&history, state.as_ref(), &batch, &read_back);
        let known = self.durable_parts(as_of_reply.thread_id)?;
        let mut recalled = Vec::new();
        for id in &reply.recalled {
            recalled.extend(ports.facts.find_by_id(*id)?);
        }
        let context = self.assemble(
            &as_of_reply,
            &history,
            state.as_ref(),
            &read_back,
            &batch,
            &known,
            &recalled,
            reply.authored_at,
        )?;
        self.extract(
            &as_of_reply,
            &reply,
            &context,
            &verbatim_turns,
            &known.shown,
            &recalled,
            &batch,
            pending.chunks_done,
        )
        .await
    }

    fn session_state(&self, session_id: &SessionId) -> Result<Option<SessionState>, StoreError> {
        if !self.settings.parts.session_state {
            return Ok(None);
        }
        self.ports.session_states.find(session_id)
    }

    fn durable_parts(&self, thread_id: Option<ThreadId>) -> Result<DurableParts, StoreError> {
        let facts = &self.ports.facts;
        let preferences = facts.find_current_preferences()?;
        let backstory =
            if self.settings.parts.backstory { facts.find_current_backstory()? } else { Vec::new() };
        let lexicon = match thread_id {
            Some(thread_id) => facts.find_current_terms(thread_id)?,
            None => Vec::new(),
        };
        let mut shown = self.assembler().shown_in_part2(&preferences, &backstory);
        shown.extend(lexicon.iter().cloned());
        Ok(DurableParts { preferences, backstory, lexicon, shown })
    }

    #[allow(clippy::too_many_arguments)]
    fn assemble(
        &self,
        session: &Session,
        history: &[Message],
        state: Option<&SessionState>,
        read_back: &[String],
        batch: &[UserMessage],
        known: &DurableParts,
        recalled: &[Fact],
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<Context, Failure> {
        let threads = self.matching_threads(session.thread_id, &known.lexicon, recalled)?;
        let framing = system_framing(session, &self.settings.place, self.settings.onboarding);
        let time = time_line(now, &self.settings.place);
        let turn = Turn {
            framing: &framing,
            preferences: &known.preferences,
            backstory: &known.backstory,
            threads: &threads,
            recalled,
            history,
            session_state: state,
            current: batch,
            time: Some(&time),
            read_back,
        };
        let assembler = self.assembler();
        let cuts = assembler.cap_cuts(&turn);
        if cuts.any() {
            // A count and a part name only, never the Fact or line a cap drops.
            tracing::debug!(
                session = %session.id,
                preferences = cuts.preferences,
                backstory = cuts.backstory,
                thread = cuts.thread,
                recalled = cuts.recalled,
                session_state = cuts.session_state,
                "context cap cut"
            );
        }
        assembler.assemble(&turn).map_err(|_| Failure::Invariant("System Framing is over its cap"))
    }

    /// The Extraction turns after the reply (ADR 0015): one for the batch, or one for each chunk of a long input, in
    /// order, starting after the chunks a run before a restart completed. A run that fails leaves the rest pending.
    #[allow(clippy::too_many_arguments)]
    async fn extract(
        &self,
        session: &Session,
        reply: &AssistantMessage,
        context: &Context,
        verbatim_turns: &[Message],
        shown: &[Fact],
        recalled: &[Fact],
        batch: &[UserMessage],
        chunks_done: usize,
    ) -> Result<(), Failure> {
        let inputs = self.assembler().extraction_inputs(batch);
        for (index, input) in inputs.iter().enumerate().skip(chunks_done) {
            let chunk = (inputs.len() > 1).then_some(ChunkPosition { number: index + 1, of: inputs.len() });
            let run =
                ExtractionRun { session, reply, context, verbatim_turns, shown, recalled, input, chunk };
            if !self.extract_once(&run, index == inputs.len() - 1).await? {
                return Ok(());
            }
        }
        Ok(())
    }

    /// One Extraction turn: writes the Facts the input states, supersedes and corrects the known Facts the prompt
    /// listed, and updates the Thread and session state. The writes and the end of the pending Extraction, or of its
    /// chunk, are one transaction, so a restart never runs an Extraction whose Facts are stored. Output that does not
    /// parse ends the Extraction and writes nothing; any other model failure leaves it pending and returns false.
    async fn extract_once(&self, run: &ExtractionRun<'_>, last: bool) -> Result<bool, Failure> {
        let ports = &self.ports;
        let session_id = &run.session.id;
        let done = || {
            if last {
                ports.sessions.extraction_done(run.reply.id)
            } else {
                ports.sessions.chunk_extracted(run.reply.id)
            }
        };

        // Earlier chunks of this Extraction changed the Thread, the state and the Facts of the input's Messages.
        let thread_id = ports.sessions.find(session_id)?.and_then(|s| s.thread_id);
        let state = ports.session_states.find(session_id)?.unwrap_or_default();
        let mut turns_and_input: Vec<Message> = run.verbatim_turns.to_vec();
        turns_and_input.extend(run.input.iter().cloned().map(Message::User));
        let mut known_facts: Vec<Fact> = Vec::new();
        let mut seen = HashSet::new();
        for fact in
            run.recalled.iter().chain(run.shown).cloned().chain(self.current_facts_of(&turns_and_input)?)
        {
            if seen.insert(fact.id) {
                known_facts.push(fact);
            }
        }
        let threads = ports.threads.all()?;
        let active_thread = match thread_id {
            Some(id) => ports.threads.find(id)?,
            None => None,
        };
        let prompt = extraction_prompt(
            run.context.clone(),
            &run.reply.text,
            &ExtractionInput {
                batch: run.input,
                threads: &threads,
                active_thread: active_thread.as_ref(),
                known_facts: &known_facts,
                state: &state,
                chunk: run.chunk,
            },
        );
        let chunk_number = run.chunk.map_or(1, |c| c.number);
        tracing::debug!(
            session = %session_id,
            reply = %run.reply.id,
            chunk = chunk_number,
            known_facts = known_facts.len(),
            recalled = run.recalled.len(),
            instruction_tokens = self.tokens.count(&prompt.instruction),
            "extraction turn"
        );
        let started = Instant::now();
        let answer = match ports.model.extract(&prompt).await {
            Ok(answer) => answer,
            Err(ModelError::UnparseableExtraction) => {
                tracing::warn!(session = %session_id, reply = %run.reply.id, chunk = chunk_number, "Extraction output did not parse; marked done, nothing written");
                done()?;
                return Ok(true);
            }
            Err(e) => {
                tracing::warn!(
                    session = %session_id,
                    reply = %run.reply.id,
                    chunk = chunk_number,
                    took_ms = started.elapsed().as_millis() as u64,
                    error = kind(&e),
                    "Extraction failed; it runs again at the next start"
                );
                return Ok(false);
            }
        };

        let plan = answer.plan(run.input, &prompt.known_facts);
        let carried: &[String] =
            if run.chunk.is_some_and(|c| c.number > 1) { &state.removed_constraints } else { &[] };
        let next_state = answer.next_session_state(&state, run.input, carried);
        // A model call stays outside the transaction. When it fails, the Facts have no embedding (ADR 0017).
        let texts: Vec<String> = plan
            .save
            .iter()
            .map(|(_, statement)| statement.text.clone())
            .chain(plan.correct.iter().map(|(_, statement)| statement.clone()))
            .collect();
        let mut embeddings = self.embed_statements(session_id, &texts).await.into_iter();
        let save_embeddings: Vec<Option<Vec<f32>>> = embeddings.by_ref().take(plan.save.len()).collect();
        let correct_embeddings: Vec<Option<Vec<f32>>> = embeddings.collect();

        let saved = in_transaction(ports.transactions.as_ref(), || {
            let thread = match self.thread_named(&answer.thread, &threads)? {
                Some(thread) => Some(thread),
                None => match thread_id {
                    Some(id) => ports.threads.find(id)?,
                    None => None,
                },
            };
            let saved =
                self.apply(&plan, run.input, thread.as_ref(), &save_embeddings, &correct_embeddings)?;
            ports.sessions.update(session_id, &mut |session| {
                session.thread_id = thread.as_ref().map(|t| t.id);
                session.title = answer.next_title(session.title.as_deref());
            })?;
            ports.session_states.save(session_id, &next_state)?;
            done()?;
            Ok(saved)
        })?;
        if !plan.correct.is_empty() {
            self.consolidation.write_pending_in_background();
        }
        tracing::debug!(
            session = %session_id,
            saved = saved,
            superseded = plan.supersede.len(),
            corrected = plan.correct.len(),
            constraints = next_state.constraints.len(),
            removed_constraints = next_state.removed_constraints.len(),
            took_ms = started.elapsed().as_millis() as u64,
            "extracted"
        );
        Ok(true)
    }

    /// The Extraction's writes. Returns how many Facts it saved.
    fn apply(
        &self,
        plan: &ExtractionPlan,
        input: &[UserMessage],
        thread: Option<&Thread>,
        save_embeddings: &[Option<Vec<f32>>],
        correct_embeddings: &[Option<Vec<f32>>],
    ) -> Result<usize, StoreError> {
        let ports = &self.ports;
        // One close time for the batch: the Supersede does not name the Message that caused it.
        if let Some(closed_at) = input.iter().map(|m| m.authored_at).max() {
            for fact in &plan.supersede {
                ports.facts.supersede(fact.id, closed_at)?;
            }
        }
        let mut corrected_threads = Vec::new();
        for ((fact, statement), embedding) in plan.correct.iter().zip(correct_embeddings) {
            ports.facts.correct(fact.id, statement, embedding.as_deref())?;
            // A summary made from a corrected Fact holds the old wording until it is written again (ADR 0014).
            for thread_id in ports.summaries.threads_made_from(fact.id)? {
                if !corrected_threads.contains(&thread_id) {
                    corrected_threads.push(thread_id);
                }
            }
        }
        ports.summaries.mark_pending(&corrected_threads)?;
        for ((message, statement), embedding) in plan.save.iter().zip(save_embeddings) {
            let part = if statement.preference {
                Some(ModelPart::Preference)
            } else if statement.backstory {
                Some(ModelPart::Backstory)
            } else if statement.term && thread.is_some() {
                // A Term binds to a Thread; without one it is an ordinary Fact.
                Some(ModelPart::Term)
            } else {
                None
            };
            ports.facts.save(&Fact {
                id: FactId::mint(),
                statement: statement.text.clone(),
                subject: Subject::User,
                provenance: Provenance::Asserted,
                valid_from: message.authored_at,
                valid_to: None,
                // A Preference and Backstory are durable and hold outside any Thread.
                thread_id: if statement.preference || statement.backstory {
                    None
                } else {
                    thread.map(|t| t.id)
                },
                message_id: message.id,
                embedding: embedding.clone(),
                part,
            })?;
        }
        Ok(plan.save.len())
    }

    /// In Onboarding, part 6 carries the current Statements from the history's Messages, without Inferences, for the
    /// Read-back.
    fn read_back(&self, session: &Session, history: &[Message]) -> Result<Vec<String>, StoreError> {
        if !session.is_onboarding() {
            return Ok(Vec::new());
        }
        Ok(self
            .current_facts_of(history)?
            .into_iter()
            .filter(|fact| fact.provenance != Provenance::Inferred)
            .map(|fact| fact.statement)
            .collect())
    }

    /// The current Facts from the user's Messages: those in part 5, which Recall leaves out, and the input, whose
    /// earlier chunks an earlier Extraction run read. Extraction may supersede or correct them.
    fn current_facts_of(&self, messages: &[Message]) -> Result<Vec<Fact>, StoreError> {
        let mut ids: Vec<MessageId> = Vec::new();
        for id in messages.iter().filter_map(Message::as_user).map(|m| m.id) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        Ok(self.ports.facts.find_by_messages(&ids)?.into_iter().filter(Fact::is_current).collect())
    }

    /// Part 3: the Thread of the Session's last Extraction with its Lexicon, then the Threads of the recalled Facts,
    /// best match first, each with its Thread summary.
    fn matching_threads(
        &self,
        current: Option<ThreadId>,
        lexicon: &[Fact],
        recalled: &[Fact],
    ) -> Result<MatchingThreads, StoreError> {
        let by_id: HashMap<ThreadId, Thread> =
            self.ports.threads.all()?.into_iter().map(|t| (t.id, t)).collect();
        let mut other_ids: Vec<ThreadId> = Vec::new();
        for id in recalled.iter().filter_map(|f| f.thread_id) {
            if Some(id) != current && !other_ids.contains(&id) {
                other_ids.push(id);
            }
        }
        let others: Vec<Thread> = other_ids.iter().filter_map(|id| by_id.get(id).cloned()).collect();
        let mut summaries = HashMap::new();
        if self.settings.parts.thread_summaries {
            for id in current.iter().chain(others.iter().map(|t| &t.id)) {
                if let Some(summary) = self.ports.summaries.find(*id)? {
                    summaries.insert(summary.thread_id, summary.text);
                }
            }
        }
        Ok(MatchingThreads {
            current: current.and_then(|id| by_id.get(&id).cloned()),
            lexicon: lexicon.to_vec(),
            others,
            summaries,
        })
    }

    fn thread_named(&self, name: &str, known: &[Thread]) -> Result<Option<Thread>, StoreError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let named = |thread: &&Thread| thread.name.to_lowercase() == trimmed.to_lowercase();
        if let Some(thread) = known.iter().find(named) {
            return Ok(Some(thread.clone()));
        }
        self.ports.threads.save(&Thread { id: ThreadId::mint(), name: trimmed.to_string() })?;
        Ok(self.ports.threads.all()?.iter().find(named).cloned())
    }

    /// Current Facts of any Thread that match the user's words, best match first: the batch and the window each
    /// searched by keyword and by vector, the four ranked lists merged by rank, batch first (ADR 0015, ADR 0017).
    /// Without the embedding model, the keyword searches alone. Facts from the batch and from part 5 are left out,
    /// because the model reads their Messages verbatim, and so are the Facts parts 2 and 3 already show.
    async fn recall(
        &self,
        verbatim_turns: &[Message],
        batch: &[UserMessage],
        shown: &[Fact],
    ) -> Result<Vec<Fact>, StoreError> {
        let settings = self.settings.recall;
        let (batch_query, window_query) = recall_queries(verbatim_turns, batch, settings.window_turns);
        let read_verbatim: HashSet<MessageId> = verbatim_turns
            .iter()
            .filter_map(Message::as_user)
            .map(|m| m.id)
            .chain(batch.iter().map(|m| m.id))
            .collect();
        let shown_ids: HashSet<FactId> = shown.iter().map(|f| f.id).collect();
        let earlier = |facts: Vec<Fact>| -> Vec<Fact> {
            facts
                .into_iter()
                .filter(|f| !read_verbatim.contains(&f.message_id) && !shown_ids.contains(&f.id))
                .collect()
        };
        let mut rankings = Vec::new();
        for query in [&batch_query, &window_query] {
            rankings.push(earlier(self.ports.facts.search_by_keyword(
                query,
                settings.limit,
                settings.min_score,
            )?));
            let vector = match self.embed_query(query).await {
                Some(embedding) => {
                    self.ports.facts.search_by_embedding(&embedding, settings.limit, settings.max_distance)?
                }
                None => Vec::new(),
            };
            rankings.push(earlier(vector));
        }
        let ranked_ids: Vec<Vec<FactId>> =
            rankings.iter().map(|r| r.iter().map(|f| f.id).collect()).collect();
        let by_id: HashMap<FactId, Fact> = rankings.into_iter().flatten().map(|f| (f.id, f)).collect();
        Ok(fuse(&ranked_ids, settings.limit).into_iter().filter_map(|id| by_id.get(&id).cloned()).collect())
    }

    async fn embed_query(&self, query: &str) -> Option<Vec<f32>> {
        if query.trim().is_empty() {
            return None;
        }
        match self.ports.model.embed_query(query).await {
            Ok(embedding) => Some(embedding),
            Err(e) => {
                tracing::warn!(
                    error = kind(&e),
                    "embedding the Recall query failed; Recall uses the keyword search only"
                );
                None
            }
        }
    }

    /// The embedding of each Statement, in order, or None for each when the embedding model does not answer.
    async fn embed_statements(&self, session_id: &SessionId, statements: &[String]) -> Vec<Option<Vec<f32>>> {
        if statements.is_empty() {
            return Vec::new();
        }
        match self.ports.model.embed_statements(statements).await {
            Ok(embeddings) if embeddings.len() == statements.len() => {
                embeddings.into_iter().map(Some).collect()
            }
            Ok(_) | Err(_) => {
                tracing::warn!(session = %session_id, statements = statements.len(), "embedding Statements failed; they are embedded at the next start");
                vec![None; statements.len()]
            }
        }
    }
}

struct DurableParts {
    preferences: Vec<Fact>,
    backstory: Vec<Fact>,
    lexicon: Vec<Fact>,
    /// What parts 2 and 3 show, which Recall leaves out.
    shown: Vec<Fact>,
}

struct ExtractionRun<'a> {
    session: &'a Session,
    reply: &'a AssistantMessage,
    context: &'a Context,
    verbatim_turns: &'a [Message],
    shown: &'a [Fact],
    recalled: &'a [Fact],
    input: &'a [UserMessage],
    chunk: Option<ChunkPosition>,
}

fn failure_kind(failure: &Failure) -> &'static str {
    match failure {
        Failure::Store(_) => "store",
        Failure::Model(ModelError::UnparseableExtraction) => "unparseable extraction",
        Failure::Model(ModelError::Failed(_)) => "model",
        Failure::Invariant(_) => "invariant",
    }
}

/// Counts one streamed reply for the meters. Until the model reports its own counts, the prompt is the estimate
/// Context Assembly works with and each streamed piece counts as one token.
struct ReplyMeter {
    estimated_prompt: usize,
    window: usize,
    first_token: Option<Instant>,
    pieces: usize,
}

impl ReplyMeter {
    fn new(estimated_prompt: usize, window: usize) -> Self {
        Self { estimated_prompt, window, first_token: None, pieces: 0 }
    }

    fn on_piece(&mut self) -> ReplyStats {
        let now = Instant::now();
        self.first_token.get_or_insert(now);
        self.pieces += 1;
        self.stats(self.estimated_prompt, self.pieces, now)
    }

    fn done(&self, prompt_tokens: Option<usize>, completion_tokens: Option<usize>) -> ReplyStats {
        self.stats(
            prompt_tokens.unwrap_or(self.estimated_prompt),
            completion_tokens.unwrap_or(self.pieces),
            Instant::now(),
        )
    }

    // One token has no rate yet: the time between tokens is what the rate measures.
    fn stats(&self, prompt: usize, completion: usize, now: Instant) -> ReplyStats {
        let seconds = self.first_token.map_or(0.0, |first| now.duration_since(first).as_secs_f64());
        let rate = if completion > 1 && seconds > 0.0 { (completion - 1) as f64 / seconds } else { 0.0 };
        ReplyStats {
            prompt_tokens: prompt,
            completion_tokens: completion,
            window: self.window,
            tokens_per_second: rate,
        }
    }
}
