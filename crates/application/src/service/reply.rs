use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use pa_domain::attachment::{AttachmentKind, Media, PDF, noted, shown};
use pa_domain::calendar::calendar_block;
use pa_domain::connector::{
    ApprovalStatus, PendingApproval, ToolExchange, capped_connector_content, connector_text,
};
use pa_domain::context::{
    Budget, Context, ContextAssembler, MatchingThreads, SessionState, TokenCounter, Turn,
    contains_connector_content, developments_lines, focus_line, system_framing, time_line, todays_focus,
    with_connector_exchanges,
};
use pa_domain::extraction::{ChunkPosition, ExtractionInput, ExtractionPlan, extraction_prompt};
use pa_domain::model::{
    ApprovalId, AssistantMessage, AttachmentId, Fact, FactId, Message, MessageId, ModelPart, Provenance,
    RelationId, Session, SessionId, Subject, Thread, ThreadId, UserMessage, linked_relations,
};
use pa_domain::recall::{ChoicePrompt, choice_prompt, chosen, fuse, recall_queries};
use pa_domain::round::RoundBrief;
use pa_domain::vault::{RECENT_IN_CONTEXT, vault_block};
use tokio::sync::{mpsc, oneshot};

use super::assistant::RENAME_TOOL;
use super::calendar_tools::{CALENDAR_APPROVAL, CalendarTools};
use super::matter_tools::decisions_block;
use super::outbound::{Assessment, NOT_ON_OFFER, OutboundPort, TurnInProgress};
use super::page_images::{PDFS_KEPT, PageImages, Pages};
use super::tasks::TASKS_APPROVAL;
use super::tool_choice::ToolChoice;
use super::{
    AssistantService, ConsolidationService, MemoryWatch, ModeService, Ports, TaskService, VaultService, kind,
};
use crate::port::outbound::{
    ModelError, ModelTurn, PendingExtraction, ReplyFailure, ReplyStats, StoreError, StreamedReply,
    in_transaction,
};
use crate::settings::{LiveSettings, Settings};

/// Recall, the reply and Extraction of each batch (ADR 0015). The batches of one Session run one at a time, in the
/// order they were queued; batches of different Sessions run in parallel.
pub struct ReplyService {
    core: Arc<Core>,
    /// Each piece of queued work holds it to read while it runs; Erase Everything holds it to write (ADR 0041).
    gate: Arc<tokio::sync::RwLock<()>>,
    queues: Mutex<HashMap<SessionId, mpsc::UnboundedSender<Queued>>>,
    owed: Arc<Owed>,
}

/// How many replies each Session still has queued or running, so a Message no one works on can be told from one that waits.
type Owed = Mutex<HashMap<SessionId, usize>>;

/// Counts one queued or running reply for as long as it lives, also when its turn panics or its queue is dropped.
struct OwedReply(Arc<Owed>, SessionId);

impl OwedReply {
    fn start(owed: &Arc<Owed>, session_id: &SessionId) -> Self {
        *owed.lock().expect("owed lock").entry(session_id.clone()).or_default() += 1;
        Self(owed.clone(), session_id.clone())
    }
}

impl Drop for OwedReply {
    fn drop(&mut self) {
        let mut owed = self.0.lock().expect("owed lock");
        if let Some(count) = owed.get_mut(&self.1) {
            *count -= 1;
            if *count == 0 {
                owed.remove(&self.1);
            }
        }
    }
}

type Queued = (Job, Option<OwedReply>);

/// The cap of the decisions that come with a Message.
const DECISION_TOKENS: usize = 300;
/// After this many calls in one turn a further call is not run: the model is told [`CALL_LIMIT`] instead. The tools
/// stay on offer, because without them llama-server does not parse a call the model writes anyway and it reaches the
/// user as text.
const MAX_CALLS_PER_TURN: usize = 4;
/// A model that asks for this many calls past [`MAX_CALLS_PER_TURN`] fails the turn.
const MAX_CALLS_PAST_LIMIT: usize = 2;
/// The Task and Event writes one turn runs or asks the user for, besides [`MAX_CALLS_PER_TURN`] (ADR 0070). They stay on the
/// machine, so one request can make a whole plan.
const MAX_LOCAL_WRITES_PER_TURN: usize = 20;
/// What the model is told of a Task or Event write that waits for the user's answer with the others of its turn (ADR 0070).
const WAITS_WITH_THE_OTHERS: &str = "Not made yet: this change waits for the user's approval, together with the other changes to tasks and events you ask for in this turn. Ask for those now. Once the user has answered, you are told what came of each.";
/// What the model is told in a later turn of a request that still waits for the user's answer (ADR 0085).
const STILL_WAITS: &str = "Not made yet: you asked for this earlier, and it still waits for the user's approval. Do not ask for it again. The user answers it on its card.";
/// Ends a user Message in the history whose reply the user stopped (PER-192), so the model does not answer it as if
/// nothing happened.
const INTERRUPTED_NOTE: &str = "[The user stopped your reply to this message before it finished.]";
const CALL_LIMIT: &str = "That is more calls than one turn allows. Nothing was run. Reply now with what you have, without calling a tool.";

/// How long one call to the chat model may run. Its read timeout only ends a server that is silent, so without this a
/// model that never stops writing, or a server that only keeps the connection open, holds the Session for good.
const MODEL_CALL_TIMEOUT: Duration = Duration::from_secs(600);
/// The reply of a turn that made calls and then wrote nothing. Failing it would offer a Retry that makes the calls again.
const WROTE_NOTHING: &str = "(The model wrote no reply after its tool calls.)";

/// How long the reply waits for the model to choose Facts, before it takes every match (ADR 0097).
const CHOICE_TIMEOUT: Duration = Duration::from_secs(5);
/// The most Facts the model chooses from, best first. It reads 60 in about 1.4 seconds on the Mac, and 120 in 2.7.
const MOST_OFFERED: usize = 60;
/// Cosine distance runs from 0 to 2, so this leaves no Fact out.
const ANY_DISTANCE: f64 = 2.0;

/// What Recall found for one turn.
#[derive(Default)]
struct Recalled {
    /// Every match within the Recall settings, with the linked Facts. They name the matching Threads (part 3), and
    /// Extraction lists them as known Facts, because it can supersede only a Fact it sees.
    matched: Vec<Fact>,
    /// The Facts the reply sees: those the model chose, or `matched` when it did not choose (ADR 0097).
    chosen: Vec<Fact>,
}

/// A change of the model that stays on this machine: to a Task, a Project or a Local Event.
fn writes_here(tool: &str) -> bool {
    TaskService::writes(tool) || CalendarTools::writes(tool)
}

enum Job {
    /// The batch, and the Session's count of cancels when it was queued.
    Reply(Vec<UserMessage>, u64),
    Resume(ApprovalId),
    PendingExtraction(PendingExtraction),
    Barrier(oneshot::Sender<()>),
}

type Hook = Arc<dyn Fn() + Send + Sync>;

struct Core {
    ports: Ports,
    settings: LiveSettings,
    tokens: Arc<dyn TokenCounter>,
    consolidation: ConsolidationService,
    tool_choice: ToolChoice,
    outbound: Arc<OutboundPort>,
    memory: Arc<MemoryWatch>,
    assistant: Arc<AssistantService>,
    tasks: Arc<TaskService>,
    calendars: Arc<CalendarTools>,
    vault: Arc<VaultService>,
    modes: Arc<ModeService>,
    pages: PageImages,
    facts_changed: OnceLock<Hook>,
    /// How many turns run now: replies, resumed turns and left-over Extractions (ADR 0038 lets background work yield).
    turns: tokio::sync::watch::Sender<usize>,
    /// How often the user stopped a reply in each Session: a running turn stops when it changes, and a batch queued
    /// before it is not answered.
    cancels: Mutex<HashMap<SessionId, tokio::sync::watch::Sender<u64>>>,
}

/// Counts one running turn for as long as it lives, also when the turn fails or panics.
struct TurnGuard<'a>(&'a tokio::sync::watch::Sender<usize>);

impl<'a> TurnGuard<'a> {
    fn start(turns: &'a tokio::sync::watch::Sender<usize>) -> Self {
        turns.send_modify(|n| *n += 1);
        Self(turns)
    }
}

impl Drop for TurnGuard<'_> {
    fn drop(&mut self) {
        self.0.send_modify(|n| *n -= 1);
    }
}

enum Conversation {
    Replied(StreamedReply, Vec<ToolExchange>),
    /// One request, or the group of Task and Event writes the turn asked for (ADR 0070), in the order asked.
    NeedsApproval(Vec<PendingApproval>),
}

enum Ending {
    Reply(AssistantMessage, ReplyStats),
    Approval(Vec<PendingApproval>),
}

#[derive(Debug, thiserror::Error)]
enum Failure {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Model(#[from] ModelError),
    #[error("{0}")]
    Invariant(&'static str),
    #[error("cancelled")]
    Cancelled,
}

impl ReplyService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        ports: Ports,
        settings: LiveSettings,
        tokens: Arc<dyn TokenCounter>,
        consolidation: ConsolidationService,
        outbound: Arc<OutboundPort>,
        memory: Arc<MemoryWatch>,
        assistant: Arc<AssistantService>,
        tasks: Arc<TaskService>,
        calendars: Arc<CalendarTools>,
        vault: Arc<VaultService>,
        modes: Arc<ModeService>,
    ) -> Self {
        Self {
            core: Arc::new(Core {
                pages: PageImages::new(ports.attachments.clone(), ports.documents.clone()),
                tool_choice: ToolChoice::new(ports.model.clone()),
                ports,
                settings,
                tokens,
                consolidation,
                outbound,
                memory,
                assistant,
                tasks,
                calendars,
                vault,
                modes,
                facts_changed: OnceLock::new(),
                turns: tokio::sync::watch::channel(0).0,
                cancels: Mutex::new(HashMap::new()),
            }),
            queues: Mutex::new(HashMap::new()),
            owed: Arc::default(),
            gate: Arc::new(tokio::sync::RwLock::new(())),
        }
    }

    /// The number of turns running now, as a value that changes when one starts or ends.
    pub fn turns(&self) -> tokio::sync::watch::Receiver<usize> {
        self.core.turns.subscribe()
    }

    /// The ports the model of a Scheduled Task that may ask works through (ADR 0104).
    pub(super) fn acts(&self) -> (Arc<OutboundPort>, Arc<TaskService>) {
        (self.core.outbound.clone(), self.core.tasks.clone())
    }

    /// Drops the drawn pages of the user's PDFs. The caller holds the replies, so no turn draws them again meanwhile.
    pub fn forget_pages(&self) {
        self.core.pages.forget();
    }

    /// Called after each Extraction that ran, so the Notebook follows the Facts.
    pub fn on_facts_changed(&self, hook: Hook) {
        let _ = self.core.facts_changed.set(hook);
    }

    /// Queues the rest of the turn that ended in the request the user answered (ADR 0020), in the Session's order.
    /// Context Assembly runs again from the stored state, which it reads the same way (ADR 0012).
    pub fn resume(&self, session_id: &SessionId, approval: ApprovalId) {
        self.enqueue(session_id, Job::Resume(approval));
    }

    /// Queues the Recall, reply and Extraction of the batch and returns at once.
    pub fn reply_to(&self, session_id: &SessionId, batch: Vec<UserMessage>) {
        self.enqueue(session_id, Job::Reply(batch, *self.core.cancels(session_id).borrow()));
    }

    /// Stops the turn running in the Session before it stores a reply, and the batches queued behind it. The stream
    /// says the reply failed, cancelled. Extractions and turns queued after this call run as usual.
    pub fn cancel(&self, session_id: &SessionId) {
        if let Some(cancels) = self.core.cancels.lock().expect("cancels lock").get(session_id) {
            cancels.send_modify(|n| *n += 1);
        }
    }

    /// ADR 0015, Restart: queues the Extraction of each reply that has none, in the order of the replies. Called
    /// before the server takes batches, so a batch of the Session runs after them.
    pub fn resume_pending_extractions(&self) -> Result<usize, StoreError> {
        let pending = self.core.ports.sessions.pending_extractions()?;
        tracing::debug!(pending = pending.len(), "pending extractions");
        let mut count = pending.len();
        for extraction in pending {
            let session_id = extraction.session_id.clone();
            self.enqueue(&session_id, Job::PendingExtraction(extraction));
        }
        // ADR 0020, Waiting: a request the user answered before the restart continues its turn. One nobody answered
        // stays pending.
        for approval in self.core.ports.approvals.answered_not_resumed()? {
            count += 1;
            self.enqueue(&approval.session_id, Job::Resume(approval.id));
        }
        Ok(count)
    }

    /// The user Messages of the Session that get no reply unless the user asks again: their reply failed, or the
    /// backend stopped before it was stored. Empty while a reply is queued or runs. A Message the user stopped, one
    /// that waits on an Approval, and one from before the last answered Message are left out.
    pub fn lost(&self, session_id: &SessionId) -> Result<Vec<MessageId>, StoreError> {
        let owed = || self.owed.lock().expect("owed lock").contains_key(session_id);
        if owed() {
            return Ok(Vec::new());
        }
        let ports = &self.core.ports;
        let Some(session) = ports.sessions.find(session_id)? else { return Ok(Vec::new()) };
        let mut settled: HashSet<MessageId> = session.interrupted.iter().copied().collect();
        for approval in ports.approvals.pending()?.into_iter().filter(|a| &a.session_id == session_id) {
            settled.extend(approval.answers);
        }
        let answered: HashSet<MessageId> = session
            .messages
            .iter()
            .filter_map(|m| match m {
                Message::Assistant(reply) => Some(&reply.answers),
                _ => None,
            })
            .flatten()
            .copied()
            .collect();
        let last = session.user_messages().filter(|m| answered.contains(&m.id)).map(|m| m.authored_at).max();
        let lost = session
            .user_messages()
            .filter(|m| !settled.contains(&m.id) && last.is_none_or(|last| m.authored_at > last))
            .map(|m| m.id)
            .collect();
        // A Message stored since the first look has its reply queued by now.
        Ok(if owed() { Vec::new() } else { lost })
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

    /// Waits for the work under way in every Session and keeps the next from starting while the guard lives: no
    /// reply, Extraction or resumed turn holds what Erase Everything destroys (ADR 0041). Work queued meanwhile runs
    /// after, against the store as it is then.
    pub async fn hold(&self) -> tokio::sync::RwLockWriteGuard<'_, ()> {
        self.gate.write().await
    }

    /// Runs the Recall, reply and Extraction of the batch now, outside the Session's queue.
    pub async fn reply_now(&self, session_id: &SessionId, batch: &[UserMessage]) {
        let _owed = OwedReply::start(&self.owed, session_id);
        let _open = self.gate.read().await;
        let cancels = *self.core.cancels(session_id).borrow();
        self.core.run(session_id, &Job::Reply(batch.to_vec(), cancels)).await;
    }

    pub fn todays_focus(&self) -> Result<Option<String>, StoreError> {
        self.core.todays_focus(self.core.ports.clock.now())
    }

    /// Where the user is, as the settings say now.
    pub fn place(&self) -> pa_domain::context::Place {
        self.core.settings().place
    }

    fn enqueue(&self, session_id: &SessionId, job: Job) {
        let owed =
            matches!(job, Job::Reply(..) | Job::Resume(_)).then(|| OwedReply::start(&self.owed, session_id));
        let mut queues = self.queues.lock().expect("queues lock");
        let sender =
            queues.entry(session_id.clone()).or_insert_with(|| self.spawn_worker(session_id.clone()));
        if let Err(mpsc::error::SendError(queued)) = sender.send((job, owed)) {
            let sender = self.spawn_worker(session_id.clone());
            let _ = sender.send(queued);
            queues.insert(session_id.clone(), sender);
        }
    }

    // A failure is logged and the next work of the Session still runs.
    fn spawn_worker(&self, session_id: SessionId) -> mpsc::UnboundedSender<Queued> {
        let (sender, mut receiver) = mpsc::unbounded_channel::<Queued>();
        let core = self.core.clone();
        let gate = self.gate.clone();
        tokio::spawn(async move {
            while let Some((job, _owed)) = receiver.recv().await {
                {
                    let _open = gate.read().await;
                    core.run(&session_id, &job).await;
                }
                if let Job::Barrier(done) = job {
                    let _ = done.send(());
                }
            }
        });
        sender
    }
}

impl Core {
    fn settings(&self) -> Settings {
        self.settings.get()
    }

    fn cancels(&self, session_id: &SessionId) -> tokio::sync::watch::Receiver<u64> {
        self.cancels.lock().expect("cancels lock").entry(session_id.clone()).or_default().subscribe()
    }

    fn budget(&self) -> Budget {
        let mut budget = self.settings().budget;
        // An unconfigured calendar leaves its cap to part 5.
        if !self.ports.calendar.enabled() {
            budget.calendar = 0;
        }
        // The Vault can be chosen while the backend runs, so its cap is left to part 5 whenever none is in use.
        if self.vault.in_use().is_none() {
            budget.vault = 0;
        }
        // The decisions go in front of the notes.
        if self.settings().chief_of_staff.enabled {
            budget.vault += DECISION_TOKENS;
        }
        budget
    }

    /// The Latest developments a Round wrote (ADR 0040), while they are current and switched on, outside Onboarding.
    /// Switched off, Rounds may still run for the user's task on new Latest developments, which reads the brief itself.
    fn developments(&self, session: &Session, now: DateTime<Utc>) -> Result<Option<RoundBrief>, StoreError> {
        if session.is_onboarding() || !self.settings().rounds.developments {
            return Ok(None);
        }
        Ok(self.ports.briefs.latest_brief()?.filter(|brief| brief.is_current(now, &self.settings().place)))
    }

    fn todays_focus(&self, now: DateTime<Utc>) -> Result<Option<String>, StoreError> {
        let zone = self.settings().place.zone;
        let today = now.with_timezone(&zone).date_naive();
        let mut sessions = Vec::new();
        for listed in self.ports.sessions.listed()? {
            if listed.opened_at.with_timezone(&zone).date_naive() < today {
                break;
            }
            sessions.extend(self.ports.sessions.find(&listed.id)?);
        }
        Ok(todays_focus(&sessions, now, &self.settings().place).map(str::to_string))
    }

    async fn run(&self, session_id: &SessionId, job: &Job) {
        let _turn = (!matches!(job, Job::Barrier(_))).then(|| TurnGuard::start(&self.turns));
        let result = match job {
            Job::Reply(batch, cancels) => self.reply(session_id, batch, *cancels).await,
            Job::Resume(approval) => self.resume(*approval).await,
            Job::PendingExtraction(pending) => self.pending_extraction(pending).await,
            Job::Barrier(_) => Ok(()),
        };
        if let Err(failure) = result {
            tracing::warn!(session = %session_id, error = kind(&failure), "queued work failed");
        }
    }

    fn assembler(&self) -> ContextAssembler<'_> {
        ContextAssembler::new(self.budget(), self.tokens.as_ref())
    }

    /// The Message as the model reads it, with the text of its Documents and the images and videos the model takes
    /// (ADR 0059).
    fn shown(&self, message: &UserMessage, pages: &HashMap<AttachmentId, Pages>) -> UserMessage {
        let mut message = message.clone();
        for attachment in &mut message.attachments {
            attachment.page_images = pages.get(&attachment.id).map_or(0, |pages| pages.len());
        }
        let attachments = self.settings().attachments;
        let room = self.budget().part7_limit().max(0) as usize;
        shown(&message, attachments.support(), attachments.document_tokens, room, self.tokens.as_ref())
    }

    /// The pages with pictures of the last [`PDFS_KEPT`] PDFs of the Session. The window seldom holds more, and drawing
    /// them all would hold up the first reply after a restart.
    async fn pages_of(
        &self,
        history: &[Message],
        batch: &[UserMessage],
    ) -> Result<HashMap<AttachmentId, Pages>, StoreError> {
        let messages = history.iter().filter_map(Message::as_user).chain(batch);
        let pdfs: Vec<AttachmentId> = messages
            .flat_map(|message| &message.attachments)
            .filter(|attachment| attachment.media_type == PDF)
            .map(|attachment| attachment.id)
            .collect();
        let mut pages = HashMap::new();
        for id in &pdfs[pdfs.len().saturating_sub(PDFS_KEPT)..] {
            pages.insert(*id, self.pages.of(*id).await?);
        }
        Ok(pages)
    }

    /// The history as the model reads it: each user Message shown, and one whose reply the user stopped ends with
    /// [`INTERRUPTED_NOTE`].
    fn shown_history(
        &self,
        history: &[Message],
        interrupted: &[MessageId],
        pages: &HashMap<AttachmentId, Pages>,
    ) -> Vec<Message> {
        history
            .iter()
            .map(|message| match message {
                Message::User(user) if interrupted.contains(&user.id) => {
                    let shown = self.shown(user, pages);
                    let text = if shown.text.is_empty() {
                        INTERRUPTED_NOTE.to_owned()
                    } else {
                        format!("{}\n\n{INTERRUPTED_NOTE}", shown.text)
                    };
                    Message::User(UserMessage { text, ..shown })
                }
                Message::User(user) => Message::User(self.shown(user, pages)),
                other => other.clone(),
            })
            .collect()
    }

    /// The Context Extraction reads, assembled from the noted Messages: a note per Attachment and never what a file
    /// holds (ADR 0059).
    #[allow(clippy::too_many_arguments)]
    fn extraction_context(
        &self,
        session: &Session,
        history: &[Message],
        state: Option<&SessionState>,
        read_back: &[String],
        batch: &[UserMessage],
        known: &DurableParts,
        recalled: &Recalled,
        now: DateTime<Utc>,
        calendar: Option<&str>,
        vault: Option<&str>,
    ) -> Result<(Context, Vec<Message>), Failure> {
        let history: Vec<Message> = history
            .iter()
            .map(|message| match message {
                Message::User(user) => Message::User(noted(user)),
                other => other.clone(),
            })
            .collect();
        let verbatim_turns = self.assembler().verbatim_turns(&history, state, batch, read_back);
        let context = self.assemble(
            session,
            &history,
            state,
            read_back,
            batch,
            known,
            recalled,
            now,
            calendar,
            vault,
            Reader::Extraction,
        )?;
        Ok((context, verbatim_turns))
    }

    /// The bytes of the images and videos the Context's Messages carry. One that cannot be read leaves the model with
    /// the line that names it.
    fn media_of(&self, context: &Context, pages: &HashMap<AttachmentId, Pages>) -> Result<Media, StoreError> {
        let mut media = Media::new();
        for attachment in context.messages.iter().filter_map(Message::as_user).flat_map(|m| &m.attachments) {
            let files = if attachment.kind == AttachmentKind::Document {
                let Some(pages) = pages.get(&attachment.id) else { continue };
                pages.iter().take(attachment.page_images).cloned().collect()
            } else {
                Vec::from_iter(self.ports.attachments.bytes(attachment.id)?)
            };
            media.insert(attachment.id, Arc::new(files));
        }
        Ok(media)
    }

    /// A new Message leaves the requests waiting in the Session as they are: the user can still answer them (ADR 0085).
    async fn reply(
        &self,
        session_id: &SessionId,
        batch: &[UserMessage],
        cancels: u64,
    ) -> Result<(), Failure> {
        let watch = self.cancels(session_id);
        if *watch.borrow() != cancels {
            let ids: Vec<MessageId> = batch.iter().map(|m| m.id).collect();
            self.ports.sessions.interrupt(session_id, &ids)?;
            self.ports.streams.failed(session_id, &ids, &ReplyFailure::Cancelled);
            return Ok(());
        }
        // A retry the user asked for twice (ADR 0052) finds the Messages answered by the first.
        let answered: HashSet<MessageId> = match self.ports.sessions.find(session_id)? {
            Some(session) => session
                .messages
                .iter()
                .filter_map(|m| match m {
                    Message::Assistant(reply) => Some(reply.answers.clone()),
                    _ => None,
                })
                .flatten()
                .collect(),
            None => return Ok(()),
        };
        let batch: Vec<UserMessage> = batch.iter().filter(|m| !answered.contains(&m.id)).cloned().collect();
        if batch.is_empty() {
            return Ok(());
        }
        self.run_turn(session_id, &batch, MessageId::mint(), Vec::new(), None, watch).await
    }

    async fn resume(&self, approval: ApprovalId) -> Result<(), Failure> {
        let Some(approval) =
            self.ports.approvals.find(approval)?.filter(|a| {
                matches!(a.status, ApprovalStatus::Allowed | ApprovalStatus::Denied) && !a.resumed
            })
        else {
            return Ok(());
        };
        // The turn goes on once the user answered every request of the group, each by itself (ADR 0070).
        let group = self.ports.approvals.of_group(approval.group)?;
        if group
            .iter()
            .any(|a| !matches!(a.status, ApprovalStatus::Allowed | ApprovalStatus::Denied) || a.resumed)
        {
            return Ok(());
        }
        let Some(session) = self.ports.sessions.find(&approval.session_id)? else { return Ok(()) };
        if approval.answers.is_empty() {
            return self.settle(&approval).await;
        }
        let batch: Vec<UserMessage> =
            session.user_messages().filter(|m| approval.answers.contains(&m.id)).cloned().collect();
        self.run_turn(
            &approval.session_id,
            &batch,
            approval.reply_id,
            group[0].exchanges.clone(),
            Some(&group),
            self.cancels(&approval.session_id),
        )
        .await
    }

    /// A request of a Scheduled Task's run, which answers no Message (ADR 0104): the change is made or refused, and a
    /// Message that no model writes says which. No Extraction follows it.
    async fn settle(&self, approval: &PendingApproval) -> Result<(), Failure> {
        let ports = &self.ports;
        let done = if approval.connector == TASKS_APPROVAL && TaskService::offers(&approval.call.name) {
            self.tasks.resolve(approval).await?
        } else {
            self.outbound.resolve(approval).await?
        };
        let text = if approval.status == ApprovalStatus::Denied {
            "Left as it was: you declined this change.".to_string()
        } else {
            connector_text(&done.result)
        };
        let reply = AssistantMessage {
            id: approval.reply_id,
            authored_at: ports.clock.now(),
            text,
            answers: Vec::new(),
            recalled: Vec::new(),
        };
        in_transaction(ports.transactions.as_ref(), || {
            ports.sessions.append(&approval.session_id, &[Message::Assistant(reply.clone())])?;
            ports.approvals.mark_resumed(approval.id)
        })?;
        ports.streams.done(&approval.session_id, &reply, ReplyStats::default());
        Ok(())
    }

    /// One turn: the Recall, then the model, which may ask for Connector calls before it replies. A call that needs
    /// an Approval ends the turn (ADR 0020): the request is stored and no reply or Extraction follows. `resuming` is
    /// the answered request the turn continues, or its group (ADR 0070); the `carried` exchanges come before the
    /// model's own. A note on each request of the Session that still waits comes before both, for this turn only: it
    /// is not a call and is not stored (ADR 0085).
    async fn run_turn(
        &self,
        session_id: &SessionId,
        batch: &[UserMessage],
        reply_id: MessageId,
        carried: Vec<ToolExchange>,
        resuming: Option<&[PendingApproval]>,
        cancels: tokio::sync::watch::Receiver<u64>,
    ) -> Result<(), Failure> {
        let told = AtomicBool::new(false);
        let ran = self.take_turn(session_id, batch, reply_id, carried, resuming, cancels, &told).await;
        // A turn that fails before the model is asked says so too, or the user's Message waits for good.
        if ran.is_err() && !told.load(Ordering::Relaxed) {
            let answers: Vec<MessageId> = batch.iter().map(|m| m.id).collect();
            self.ports.streams.failed(session_id, &answers, &ReplyFailure::Other);
        }
        ran
    }

    /// Sets `told` once the turn itself tells the stream how the reply ended.
    #[allow(clippy::too_many_arguments)]
    async fn take_turn(
        &self,
        session_id: &SessionId,
        batch: &[UserMessage],
        reply_id: MessageId,
        carried: Vec<ToolExchange>,
        resuming: Option<&[PendingApproval]>,
        mut cancels: tokio::sync::watch::Receiver<u64>,
        told: &AtomicBool,
    ) -> Result<(), Failure> {
        let ports = &self.ports;
        let Some(session) = ports.sessions.find(session_id)? else { return Ok(()) };
        let still_waiting: Vec<ToolExchange> = ports
            .approvals
            .pending()?
            .into_iter()
            .filter(|a| &a.session_id == session_id)
            .map(|a| ToolExchange::told(a.call, STILL_WAITS))
            .collect();
        let in_batch: HashSet<MessageId> = batch.iter().map(|m| m.id).collect();
        let history: Vec<Message> =
            with_connector_exchanges(&session.messages, &ports.sessions.exchanges(session_id)?)
                .into_iter()
                .filter(|m| !in_batch.contains(&m.id()))
                .collect();
        let state = self.session_state(session_id)?;
        let read_back = self.read_back(&session, &history)?;
        let stored_history = history;
        let pages = self.pages_of(&stored_history, batch).await?;
        let history = self.shown_history(&stored_history, &session.interrupted, &pages);
        let shown_batch: Vec<UserMessage> = batch.iter().map(|m| self.shown(m, &pages)).collect();
        let noted_batch: Vec<UserMessage> = batch.iter().map(noted).collect();
        let verbatim_turns =
            self.assembler().verbatim_turns(&history, state.as_ref(), &shown_batch, &read_back);
        let dropped_turns = history.len().saturating_sub(verbatim_turns.len());
        let known = self.durable_parts(session.thread_id)?;
        let recalled = if self.settings().parts.recalled {
            self.recall(&verbatim_turns, &noted_batch, &known.shown, Some((&stored_history, cancels.clone())))
                .await?
        } else {
            Recalled::default()
        };
        let now = ports.clock.now();
        let calendar = self.calendar_block(now).await;
        let vault = self.vault_block();
        // Only the model reads these: they can hold what a mail says, and an Extraction would make Facts of it.
        let decisions = self.decisions_block(batch);
        let before_message =
            [decisions.as_deref(), vault.as_deref()].into_iter().flatten().collect::<Vec<_>>();
        let before_message = (!before_message.is_empty()).then(|| before_message.join("\n\n"));
        let developments = self.developments(&session, now)?;
        let mut context = self.assemble(
            &session,
            &history,
            state.as_ref(),
            &read_back,
            &shown_batch,
            &known,
            &recalled,
            now,
            calendar.as_deref(),
            before_message.as_deref(),
            Reader::Model { developments: developments.as_ref().map(|brief| brief.text.as_str()) },
        )?;
        context.media = self.media_of(&context, &pages)?;
        tracing::debug!(
            session = %session_id,
            turns = context.messages.len(),
            matched = recalled.matched.len(),
            recalled = recalled.chosen.len(),
            system_tokens = self.tokens.count(&context.system),
            dropped_turns,
            media = context.media.len(),
            "contacting model"
        );

        let answers: Vec<MessageId> = batch.iter().map(|m| m.id).collect();
        let estimated_prompt = self.tokens.count(&context.system)
            + context.messages.iter().map(|m| self.tokens.count(m.text())).sum::<usize>();
        let meter = Mutex::new(ReplyMeter::new(estimated_prompt, self.settings().budget.window));
        let streams = ports.streams.clone();
        let on_delta = |piece: &str| {
            let stats = meter.lock().expect("meter lock").on_piece();
            streams.delta(session_id, &answers, piece, stats);
        };
        // Latest developments written from mail carry Connector content into the Context (ADR 0040).
        // So can a decision, like what `decisions_search` returns (ADR 0102).
        let tainted = contains_connector_content(&context)
            || decisions.is_some()
            || developments.as_ref().is_some_and(|brief| brief.from_mail);
        // Until the reply is stored, a failure voids what was streamed of it.
        let ended = async {
            // A restart that finds the turn under way continues after the calls it made, and sends none again.
            // The last request of a group keeps the progress of the turn that follows the answers.
            let lead = resuming.and_then(<[PendingApproval]>::last);
            let exchanges = match (resuming, lead) {
                (Some(group), Some(lead)) => match &lead.progress {
                    Some(progress) => progress.clone(),
                    None => {
                        let mut start = carried;
                        for approval in group {
                            start.push(
                                if approval.connector == TASKS_APPROVAL
                                    && TaskService::offers(&approval.call.name)
                                {
                                    self.tasks.resolve(approval).await?
                                } else if approval.connector == CALENDAR_APPROVAL
                                    && CalendarTools::writes(&approval.call.name)
                                {
                                    self.calendars.resolve(approval).await?
                                } else {
                                    self.outbound.resolve(approval).await?
                                },
                            );
                        }
                        ports.approvals.record_progress(lead.id, &start)?;
                        start
                    }
                },
                _ => carried,
            };
            let turn = TurnState {
                session_id,
                answers: &answers,
                reply_id,
                tainted,
                resuming: lead,
                still_waiting: &still_waiting,
            };
            let conversation = self.converse(&turn, &context, exchanges, &on_delta).await?;
            let finish = || {
                for approval in resuming.unwrap_or_default() {
                    ports.approvals.mark_resumed(approval.id)?;
                }
                Ok(())
            };
            match conversation {
                Conversation::NeedsApproval(group) => {
                    in_transaction(ports.transactions.as_ref(), || {
                        for approval in &group {
                            ports.approvals.save(approval)?;
                        }
                        finish()
                    })?;
                    Ok::<_, Failure>(Ending::Approval(group))
                }
                Conversation::Replied(streamed, exchanges) => {
                    let reply = AssistantMessage {
                        id: reply_id,
                        authored_at: ports.clock.now(),
                        text: streamed.text.clone(),
                        answers: answers.clone(),
                        recalled: recalled.chosen.iter().map(|f| f.id).collect(),
                    };
                    let stored: Vec<ToolExchange> = exchanges
                        .into_iter()
                        .map(|e| ToolExchange {
                            result: capped_connector_content(
                                &e.result,
                                self.budget().connector_result,
                                self.tokens.as_ref(),
                            ),
                            ..e
                        })
                        .collect();
                    in_transaction(ports.transactions.as_ref(), || {
                        ports.sessions.append_reply(session_id, &reply, &stored)?;
                        finish()
                    })?;
                    let stats = meter.lock().expect("meter lock").done(&streamed);
                    Ok(Ending::Reply(reply, stats))
                }
            }
        };
        let ended = tokio::select! {
            biased;
            _ = cancels.changed() => Err(Failure::Cancelled),
            ended = ended => ended,
        };
        told.store(true, Ordering::Relaxed);
        let (reply, stats) = match ended {
            Ok(Ending::Reply(reply, stats)) => (reply, stats),
            Ok(Ending::Approval(group)) => {
                for approval in &group {
                    ports.streams.approval_needed(session_id, &answers, approval);
                    tracing::debug!(session = %session_id, approval = %approval.id, group = %approval.group, connector = approval.connector, tool = approval.tool, "approval needed");
                }
                return Ok(());
            }
            Err(Failure::Cancelled) => {
                ports.sessions.interrupt(session_id, &answers)?;
                ports.streams.failed(session_id, &answers, &ReplyFailure::Cancelled);
                tracing::debug!(session = %session_id, "reply cancelled");
                for approval in resuming.unwrap_or_default() {
                    ports.approvals.mark_resumed(approval.id)?;
                }
                return Ok(());
            }
            Err(failure) => {
                let told = match &failure {
                    Failure::Model(e) if e.is_out_of_memory() => {
                        self.memory.shortfall().await.map_or(ReplyFailure::Other, ReplyFailure::OutOfMemory)
                    }
                    _ => ReplyFailure::Other,
                };
                ports.streams.failed(session_id, &answers, &told);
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
        let (context, verbatim_turns) = self.extraction_context(
            &session,
            &stored_history,
            state.as_ref(),
            &read_back,
            &noted_batch,
            &known,
            &recalled,
            now,
            calendar.as_deref(),
            vault.as_deref(),
        )?;
        // A Fact the model chose can lie outside the matches, and the user may correct it.
        let recalled: Vec<Fact> = recalled.matched.into_iter().chain(recalled.chosen).collect();
        self.extract(&session, &reply, &context, &verbatim_turns, &known.shown, &recalled, &noted_batch, 0)
            .await
    }

    /// Asks the model until it replies or asks for a call that needs an Approval. A call a standing Approval covers
    /// is sent at once, and what comes of it goes back to the model. After [`MAX_CALLS_PER_TURN`] calls, or
    /// [`MAX_LOCAL_WRITES_PER_TURN`] Task and Event writes, the model is told [`CALL_LIMIT`] instead. One that asks for
    /// an Approval waits, and the model goes on: the turn ends when it asks for anything else, which is not run, and
    /// every write that waits is one request of a group (ADR 0070). What the model writes meanwhile is not streamed.
    async fn converse(
        &self,
        turn: &TurnState<'_>,
        context: &Context,
        carried: Vec<ToolExchange>,
        on_delta: &(dyn for<'p> Fn(&'p str) + Send + Sync),
    ) -> Result<Conversation, Failure> {
        let mut tools = self.outbound.tools();
        tools.extend(self.tool_choice.choose(self.outbound.added_tools(), &context.messages).await);
        tools.push(AssistantService::tool());
        tools.extend(TaskService::tools());
        tools.extend(self.calendars.tools());
        let mut exchanges = carried;
        let mut waiting: Vec<PendingApproval> = Vec::new();
        let holding = AtomicBool::new(false);
        let streamed = |piece: &str| {
            if !holding.load(Ordering::Relaxed) {
                on_delta(piece);
            }
        };
        loop {
            let told = [turn.still_waiting, &exchanges].concat();
            let asking = self.ports.model.stream_turn(context, &tools, &told, &streamed);
            let asked = tokio::time::timeout(MODEL_CALL_TIMEOUT, asking)
                .await
                .map_err(|_| ModelError::Failed("the model took too long to finish its turn".into()))??;
            let next_waits = matches!(&asked, ModelTurn::ToolRequest { call, .. } if writes_here(&call.name));
            if !waiting.is_empty() && !next_waits {
                return Ok(Conversation::NeedsApproval(waiting));
            }
            match asked {
                // An empty reply on screen looks like an assistant that does nothing.
                ModelTurn::Reply(streamed) if streamed.text.trim().is_empty() => {
                    if exchanges.is_empty() {
                        return Err(ModelError::Failed("the model wrote an empty reply".into()).into());
                    }
                    let said = StreamedReply { text: WROTE_NOTHING.into(), ..streamed };
                    return Ok(Conversation::Replied(said, exchanges));
                }
                ModelTurn::Reply(streamed) => return Ok(Conversation::Replied(streamed, exchanges)),
                ModelTurn::ToolRequest { call, ignored_calls } => {
                    let in_turn = TurnInProgress {
                        session_id: turn.session_id,
                        answers: turn.answers,
                        reply_id: turn.reply_id,
                        exchanges: &exchanges,
                        context_tainted: turn.tainted,
                    };
                    let writes = exchanges.iter().filter(|e| writes_here(&e.call.name)).count();
                    let (made, limit) = if writes_here(&call.name) {
                        (writes, MAX_LOCAL_WRITES_PER_TURN)
                    } else {
                        (exchanges.len() - writes, MAX_CALLS_PER_TURN)
                    };
                    let over = made >= limit;
                    if made >= limit + MAX_CALLS_PAST_LIMIT {
                        return Err(ModelError::Failed(
                            "the model kept asking for calls past the limit".into(),
                        )
                        .into());
                    }
                    let tainted = turn.tainted || exchanges.iter().any(|e| e.connector_content);
                    let note = if ignored_calls == 0 {
                        String::new()
                    } else {
                        format!(
                            "\nYou asked for {ignored_calls} more call(s) in the same message. Only this one was handled. Ask again for the rest."
                        )
                    };
                    let exchange = if over {
                        ToolExchange::told(call, CALL_LIMIT)
                    } else if call.name == RENAME_TOOL {
                        self.assistant.answer(call, tainted)?
                    } else if self.asks_first(&call.name, tainted)? {
                        let group = waiting.first().map(|a| a.id);
                        let request = if CalendarTools::writes(&call.name) {
                            self.calendars.approval(&in_turn, &call, group)
                        } else {
                            self.tasks.approval(&in_turn, &call, group)
                        };
                        match request {
                            Ok(approval) => {
                                holding.store(true, Ordering::Relaxed);
                                exchanges.push(ToolExchange::told(
                                    approval.call.clone(),
                                    format!("{WAITS_WITH_THE_OTHERS}{note}"),
                                ));
                                waiting.push(*approval);
                                continue;
                            }
                            Err(refused) => *refused,
                        }
                    } else if self.calendars.offers(&call.name) {
                        self.calendars.answer(call).await?
                    } else if TaskService::offers(&call.name) {
                        let answered = self.tasks.answer(call).await?;
                        // A listing of Linked Tasks is Connector content and as long as a real account is.
                        let result = if answered.connector_content {
                            capped_connector_content(
                                &answered.result,
                                self.budget().connector_result,
                                self.tokens.as_ref(),
                            )
                        } else {
                            answered.result
                        };
                        ToolExchange { result, ..answered }
                    } else {
                        match self.outbound.assess(&in_turn, &call)? {
                            Assessment::NeedsApproval(approval) => {
                                return Ok(Conversation::NeedsApproval(vec![*approval]));
                            }
                            Assessment::Covered { call, standing, choice } => {
                                self.outbound.send_covered(&in_turn, &call, standing, choice).await?
                            }
                            Assessment::WithinCustody(call) => {
                                self.outbound.read_within_custody(turn.session_id, &call).await
                            }
                            Assessment::Declined(exchange) => exchange,
                            Assessment::Refused => ToolExchange::told(call, NOT_ON_OFFER),
                        }
                    };
                    let exchange = ToolExchange { result: exchange.result + &note, ..exchange };
                    // A write auto mode made while the group waits ran already: the resume starts from the first
                    // request's exchanges, so it must find it there (ADR 0086).
                    if let Some(first) = waiting.first_mut() {
                        first.exchanges.push(exchange.clone());
                    }
                    exchanges.push(exchange);
                    if let Some(approval) = turn.resuming {
                        self.ports.approvals.record_progress(approval.id, &exchanges)?;
                    }
                }
            }
        }
    }

    /// Whether a change on this machine asks for an Approval: a turn that holds Connector content does, unless auto mode
    /// covers it (ADR 0065, ADR 0086). The calendar block does not taint a turn, but an Event write asks after it when
    /// it can hold text of a Linked Calendar (ADR 0095).
    fn asks_first(&self, tool: &str, tainted: bool) -> Result<bool, StoreError> {
        if self.calendars.offers(tool) {
            return Ok(tainted || self.calendars.reads_linked()?);
        }
        Ok(tainted
            && TaskService::writes(tool)
            && !(self.settings().approvals.auto_mode && TaskService::creates(tool)))
    }

    /// The calendar block after the time line (ADR 0023), or None when no calendar is configured.
    async fn calendar_block(&self, now: DateTime<Utc>) -> Option<String> {
        let calendar = &self.ports.calendar;
        if !calendar.enabled() {
            return None;
        }
        let days = self.settings().calendar_days;
        let events = calendar.upcoming(now, days).await;
        Some(calendar_block(
            events.as_deref(),
            days,
            self.settings().place.zone,
            self.budget().calendar,
            self.tokens.as_ref(),
        ))
    }

    /// The notes the user changed most recently, after the calendar block (ADR 0037), or None when no Vault is in
    /// use or it holds no notes.
    fn vault_block(&self) -> Option<String> {
        let notes = self.vault.recent(RECENT_IN_CONTEXT)?;
        let settings = self.settings();
        vault_block(&notes, settings.place.zone, settings.budget.vault, self.tokens.as_ref())
    }

    /// The decisions that may be about `batch` (ADR 0102).
    fn decisions_block(&self, batch: &[UserMessage]) -> Option<String> {
        let asked = batch.iter().map(|m| m.text.as_str()).collect::<Vec<_>>().join(" ");
        // The turn goes on without them.
        decisions_block(&*self.ports.matters, &self.settings, &asked, DECISION_TOKENS, self.tokens.as_ref())
            .unwrap_or_default()
    }

    /// Runs the Extraction of a stored reply on the conversation the reply had. Context Assembly is pure (ADR 0012),
    /// so the stored Messages and the Facts the reply recalled give the same prompt, apart from Facts erased or
    /// changed since. A long input continues after the chunks whose Extraction ran.
    async fn pending_extraction(&self, pending: &PendingExtraction) -> Result<(), Failure> {
        let ports = &self.ports;
        // Queued again after a refusal for memory (ADR 0052), it may have run since: the store says what is left.
        let Some(pending) =
            ports.sessions.pending_extractions()?.into_iter().find(|p| p.reply_id == pending.reply_id)
        else {
            return Ok(());
        };
        let pending = &pending;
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
        let exchanges = ports.sessions.exchanges(&as_of_reply.id)?;
        let history: Vec<Message> = with_connector_exchanges(&as_of_reply.messages, &exchanges)
            .into_iter()
            .filter(|m| !in_batch.contains(&m.id()))
            .collect();
        let state = self.session_state(&as_of_reply.id)?;
        let read_back = self.read_back(&as_of_reply, &history)?;
        let batch: Vec<UserMessage> = batch.iter().map(noted).collect();
        let known = self.durable_parts(as_of_reply.thread_id)?;
        let mut recalled = Vec::new();
        for id in &reply.recalled {
            recalled.extend(ports.facts.find_by_id(*id)?);
        }
        let recalled = Recalled { chosen: recalled.clone(), matched: recalled };
        let (context, verbatim_turns) = self.extraction_context(
            &as_of_reply,
            &history,
            state.as_ref(),
            &read_back,
            &batch,
            &known,
            &recalled,
            reply.authored_at,
            None,
            None,
        )?;
        // The reply keeps the ids of the Facts it got, and the known Facts are every match. A Fact stated after the reply
        // stays out: this Extraction would supersede it with older words.
        let mut listed = recalled.matched;
        if self.settings().parts.recalled {
            let found = self.recall(&verbatim_turns, &batch, &known.shown, None).await?.matched;
            listed.extend(found.into_iter().filter(|fact| fact.valid_from <= reply.authored_at));
        }
        self.extract(
            &as_of_reply,
            &reply,
            &context,
            &verbatim_turns,
            &known.shown,
            &listed,
            &batch,
            pending.chunks_done,
        )
        .await
    }

    fn session_state(&self, session_id: &SessionId) -> Result<Option<SessionState>, StoreError> {
        if !self.settings().parts.session_state {
            return Ok(None);
        }
        self.ports.session_states.find(session_id)
    }

    fn durable_parts(&self, thread_id: Option<ThreadId>) -> Result<DurableParts, StoreError> {
        let facts = &self.ports.facts;
        let preferences = facts.find_current_preferences()?;
        let backstory =
            if self.settings().parts.backstory { facts.find_current_backstory()? } else { Vec::new() };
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
        recalled: &Recalled,
        now: DateTime<Utc>,
        calendar: Option<&str>,
        vault: Option<&str>,
        reader: Reader<'_>,
    ) -> Result<Context, Failure> {
        let threads = self.matching_threads(session.thread_id, &known.lexicon, &recalled.matched)?;
        // The Stance is the one of the Mode the batch was sent in (ADR 0043): that of its last Message.
        let catalog = self.modes.current()?;
        let mode =
            batch.last().map_or_else(|| catalog.of_session(session), |message| catalog.in_use(&message.mode));
        let framing = system_framing(
            session,
            &self.assistant.current()?,
            &self.settings().place,
            self.settings().onboarding,
            &self.modes.stance(session, mode)?,
        );
        let mut time = time_line(now, &self.settings().place);
        if !session.is_onboarding()
            && let Some(focus) = self.todays_focus(now)?
        {
            time = format!("{time}\n{}", focus_line(&focus));
        }
        if let Reader::Model { developments: Some(brief) } = reader {
            time = format!("{time}\n{}", developments_lines(brief));
        }
        let turn = Turn {
            framing: &framing,
            preferences: &known.preferences,
            backstory: &known.backstory,
            threads: &threads,
            recalled: &recalled.chosen,
            history,
            session_state: state,
            current: batch,
            time: Some(&time),
            calendar,
            vault,
            read_back,
        };
        let assembler = self.assembler();
        let cuts = assembler.cap_cuts(&turn);
        if cuts.any() && matches!(reader, Reader::Model { .. }) {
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
        // ADR 0021: Extraction writes no Facts from what a Connector returned, so it does not read it. Nor does it
        // look at images or videos: a file is not something the user said (ADR 0059).
        let context = &Context {
            system: context.system.clone(),
            messages: context.messages.iter().filter(|m| m.as_exchange().is_none()).cloned().collect(),
            media: Media::new(),
        };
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
                self.facts_changed();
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
        self.facts_changed();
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
        // A Notebook page can hold the wrong wording until it is written again from its sources alone (ADR 0025).
        ports.pages.release(&plan.correct.iter().map(|(fact, _)| fact.id).collect::<Vec<_>>())?;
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
            // ADR 0007: the name as the user wrote it. The assistant never decides that two names are one person.
            let relation = statement.relation_name().map(|name| ports.relations.named(name)).transpose()?;
            let linked_to = match (&relation, statement.linked_name()) {
                (Some(_), Some(name)) => Some(ports.relations.named(name)?),
                _ => None,
            }
            .filter(|linked| Some(linked.id) != relation.as_ref().map(|r| r.id));
            // A Preference, Backstory and a Term are parts of the model of the user: a Fact about a Relation is in
            // none of them.
            let part = if relation.is_some() {
                None
            } else if statement.preference {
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
                subject: relation.as_ref().map_or(Subject::User, |r| Subject::Relation(r.id)),
                provenance: Provenance::Asserted,
                valid_from: message.authored_at,
                valid_to: None,
                // A Preference and Backstory are durable and hold outside any Thread.
                thread_id: if matches!(part, Some(ModelPart::Preference | ModelPart::Backstory)) {
                    None
                } else {
                    thread.map(|t| t.id)
                },
                message_id: message.id,
                embedding: embedding.clone(),
                part,
                linked_to: linked_to.map(|r| r.id),
            })?;
        }
        Ok(plan.save.len())
    }

    fn facts_changed(&self) {
        if let Some(hook) = self.facts_changed.get() {
            hook();
        }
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
        if self.settings().parts.thread_summaries {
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
    /// because the model reads their Messages verbatim, and so are the Facts parts 2 and 3 already show. The model then
    /// chooses the Facts the reply needs (ADR 0097), unless `choice` is None. It holds the
    /// Messages as stored, because `verbatim_turns` can hold the text of a Document, and the signal that stops the reply.
    async fn recall(
        &self,
        verbatim_turns: &[Message],
        batch: &[UserMessage],
        shown: &[Fact],
        choice: Option<(&[Message], tokio::sync::watch::Receiver<u64>)>,
    ) -> Result<Recalled, StoreError> {
        let settings = self.settings().recall;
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
        let queries = [
            (&batch_query, self.embed_query(&batch_query).await),
            (&window_query, self.embed_query(&window_query).await),
        ];
        let best = |limit: usize, max_distance: f64| -> Result<Vec<Fact>, StoreError> {
            let mut rankings = Vec::new();
            for (query, embedding) in &queries {
                rankings.push(earlier(self.ports.facts.search_by_keyword(
                    query,
                    limit,
                    settings.min_score,
                )?));
                rankings.push(earlier(match embedding {
                    Some(embedding) => {
                        self.ports.facts.search_by_embedding(embedding, limit, max_distance)?
                    }
                    None => Vec::new(),
                }));
            }
            let ranked_ids: Vec<Vec<FactId>> =
                rankings.iter().map(|r| r.iter().map(|f| f.id).collect()).collect();
            let by_id: HashMap<FactId, Fact> = rankings.into_iter().flatten().map(|f| (f.id, f)).collect();
            Ok(fuse(&ranked_ids, limit).into_iter().filter_map(|id| by_id.get(&id).cloned()).collect())
        };
        let matched = self.gather_linked(best(settings.limit, settings.max_distance)?, earlier)?;
        let Some((stored, cancels)) = choice.filter(|_| settings.choose) else {
            return Ok(Recalled { chosen: matched.clone(), matched });
        };
        // The nearest Facts at any distance, then the matches that are not among them, so that the model sees what the
        // reply would get without it.
        let mut candidates = best(settings.candidates, ANY_DISTANCE)?;
        let nearest: HashSet<FactId> = candidates.iter().map(|f| f.id).collect();
        candidates.extend(matched.iter().filter(|f| !nearest.contains(&f.id)).cloned());
        candidates.truncate(MOST_OFFERED);
        if candidates.is_empty() {
            return Ok(Recalled { chosen: Vec::new(), matched });
        }
        let answered = verbatim_turns.iter().rev().find_map(|turn| match turn {
            Message::Assistant(reply) => Some(reply.text.as_str()),
            _ => None,
        });
        let in_window: HashSet<MessageId> = verbatim_turns.iter().map(Message::id).collect();
        let without_documents: Vec<Message> = stored
            .iter()
            .filter(|turn| in_window.contains(&turn.id()))
            .filter_map(Message::as_user)
            .map(|user| Message::User(noted(user)))
            .collect();
        let (_, window) = recall_queries(&without_documents, batch, settings.window_turns);
        let today = self.ports.clock.now().with_timezone(&self.settings().place.zone).date_naive();
        let prompt = choice_prompt(&candidates, &window, answered.unwrap_or_default(), &batch_query, today);
        let chosen = match self.choose(&candidates, &prompt, cancels).await {
            // The model names one Fact about a guest and can leave out the allergy, so the person's others come along.
            Some(chosen) => self.gather_linked(chosen, earlier)?,
            None => matched.clone(),
        };
        Ok(Recalled { chosen, matched })
    }

    /// The candidates the model says the reply needs, or None when it gives no usable answer in time or the user stops
    /// the reply.
    async fn choose(
        &self,
        candidates: &[Fact],
        prompt: &ChoicePrompt,
        mut cancels: tokio::sync::watch::Receiver<u64>,
    ) -> Option<Vec<Fact>> {
        let answer = tokio::select! {
            biased;
            _ = cancels.changed() => return None,
            answer = tokio::time::timeout(CHOICE_TIMEOUT, self.ports.model.choose_facts(prompt)) => answer,
        };
        match answer {
            Ok(Ok(reply)) => {
                let facts = chosen(&reply, candidates);
                if facts.is_none() {
                    tracing::warn!("the model's choice of Facts does not parse; the reply gets every match");
                }
                facts
            }
            Ok(Err(e)) => {
                tracing::warn!(error = kind(&e), "the model chose no Facts; the reply gets every match");
                None
            }
            Err(_) => {
                tracing::warn!("the model took too long to choose Facts; the reply gets every match");
                None
            }
        }
    }

    /// ADR 0007: a matched Fact about a Relation brings the current Facts of that Relation and of every Relation the
    /// user linked to it, after the matched Facts. They come on top of the Recall limit; the part 4 budget still
    /// applies.
    fn gather_linked(
        &self,
        matched: Vec<Fact>,
        earlier: impl Fn(Vec<Fact>) -> Vec<Fact>,
    ) -> Result<Vec<Fact>, StoreError> {
        let named: Vec<RelationId> = matched.iter().flat_map(Fact::relations).collect();
        if named.is_empty() {
            return Ok(matched);
        }
        let group = linked_relations(&named, &self.ports.facts.find_current_links()?);
        let gathered = earlier(self.ports.facts.find_by_relations(&group)?);
        let mut recalled = matched;
        for fact in gathered.into_iter().filter(Fact::is_current) {
            if !recalled.iter().any(|f| f.id == fact.id) {
                recalled.push(fact);
            }
        }
        Ok(recalled)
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

struct TurnState<'a> {
    session_id: &'a SessionId,
    answers: &'a [MessageId],
    reply_id: MessageId,
    tainted: bool,
    resuming: Option<&'a PendingApproval>,
    still_waiting: &'a [ToolExchange],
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

/// Counts one streamed reply for the meters. Until the model reports its own counts, the prompt is the estimate
/// Context Assembly works with, each streamed piece counts as one token, and the rate is the pieces over the time
/// since the first. At the end the gateway's decode rate replaces it: the pieces leave out thinking and calls, and
/// their clock runs on through every call of a turn.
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
        self.stats(self.estimated_prompt, self.pieces, self.piece_rate(now))
    }

    fn done(&self, streamed: &StreamedReply) -> ReplyStats {
        self.stats(
            streamed.prompt_tokens.unwrap_or(self.estimated_prompt),
            streamed.completion_tokens.unwrap_or(self.pieces),
            streamed.decode_rate.unwrap_or_else(|| self.piece_rate(Instant::now())),
        )
    }

    // One piece has no rate yet: the time between pieces is what the rate measures.
    fn piece_rate(&self, now: Instant) -> f64 {
        let seconds = self.first_token.map_or(0.0, |first| now.duration_since(first).as_secs_f64());
        if self.pieces > 1 && seconds > 0.0 { (self.pieces - 1) as f64 / seconds } else { 0.0 }
    }

    fn stats(&self, prompt: usize, completion: usize, rate: f64) -> ReplyStats {
        ReplyStats {
            prompt_tokens: prompt,
            completion_tokens: completion,
            window: self.window,
            tokens_per_second: rate,
        }
    }
}

/// Who reads an assembled Context: the model, with the Latest developments if any, or Extraction, which writes no
/// Facts from what a Round wrote (ADR 0040).
#[derive(Clone, Copy)]
enum Reader<'a> {
    Model { developments: Option<&'a str> },
    Extraction,
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{ReplyMeter, StreamedReply};

    fn meter_of(pieces: usize, over: Duration) -> ReplyMeter {
        ReplyMeter { estimated_prompt: 100, window: 1000, first_token: Some(Instant::now() - over), pieces }
    }

    fn streamed(completion_tokens: Option<usize>, decode_rate: Option<f64>) -> StreamedReply {
        StreamedReply { text: String::new(), prompt_tokens: Some(80), completion_tokens, decode_rate }
    }

    #[test]
    fn a_finished_reply_shows_the_decode_rate_the_gateway_measured() {
        let stats = meter_of(11, Duration::from_secs(60)).done(&streamed(Some(500), Some(42.0)));
        assert_eq!((stats.prompt_tokens, stats.completion_tokens, stats.tokens_per_second), (80, 500, 42.0));
    }

    #[test]
    fn without_a_measured_rate_the_count_of_thinking_tokens_does_not_raise_the_rate_of_the_pieces() {
        let stats = meter_of(11, Duration::from_secs(1)).done(&streamed(Some(500), None));
        assert_eq!(stats.completion_tokens, 500);
        assert!((9.0..=10.0).contains(&stats.tokens_per_second), "{}", stats.tokens_per_second);
    }
}
