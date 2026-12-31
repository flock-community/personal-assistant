use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use async_trait::async_trait;
use chrono::{DateTime, Days, FixedOffset, NaiveDate, Utc};
use chrono_tz::Tz;
use pa_domain::connector::{ApprovalChoice, ApprovalOrigin, StandingApproval};
use pa_domain::context::TokenCounter;
use pa_domain::mail::{
    AppliedInform, AuthResult, ContextSource, InboxRowClosed, InboxRowState, InboxRun, InboxRunMail,
    InboxRunOrigin, MailAssistEntry, MailAssistKind, MailProposal, MailRunOutcome, ProposedAct, RunContext,
    add_working_days, mail_run_summary_prompt, sender_name, task_title,
};
use pa_domain::model::ApprovalId;
use pa_domain::round::on_clock;
use pa_domain::vault::note_name;
use serde_json::json;
use tokio::sync::watch;

use super::mail_assist::{parse_proposal, parse_verdict, proposal_body, room};
use crate::port::inbound::{
    InboxReport, InboxRow, Mail, MailAssist, MailAssistError, MailAssistUnavailable, MailInboxRuns,
    MailMessage, Notebook, NotebookReading, RunRefusal,
};
use crate::port::outbound::{
    ApprovalStore, ChoreStore, Clock, MailAssistStore, MailInboxRunStore, ModelGateway, StoreError,
};
use crate::service::background::until_turn;
use crate::service::chore::chore_waits;
use crate::service::outbound::ButtonAct;
use crate::service::{MailService, MemoryWatch, OutboundPort, Ports, VaultService, kind};
use crate::settings::LiveSettings;

/// The runs whose summary is kept (ADR 0074). The rows stay: a mail id is how a mail stays taken.
const KEEP_RUNS: usize = 30;

/// The Gmail tool that applies the label "Assistant" (ADR 0075).
const LABEL_TOOL: &str = "label_assistant";

/// How many pages of the Sent folder a run reads for Waiting-for: the newest 25 mails each.
// shortcut: a reply older than the newest 100 sent mails is not seen; read more pages if that misses replies.
const SENT_PAGES: usize = 4;

/// Working days from the report to the due day of a Waiting-for Task.
const WAITING_DAYS: u32 = 3;

/// The inbox ids, newest first; whether the inbox holds more mails than the listing reaches; the date of the newest
/// inbox mail of each thread.
type Inbox = (Vec<String>, bool, HashMap<String, DateTime<FixedOffset>>);

/// Most pages, and most notes, the summary of one run reads (ADR 0079).
const MAX_CONTEXT: usize = 5;

/// The pages and notes the run has read for its summary, and the Notebook as the run read it, once.
#[derive(Default)]
struct RunReading {
    blocks: Vec<RunContext>,
    notebook: Option<Option<NotebookReading>>,
    /// The note path read for a page title, so a later mail that matches the page marks the note too.
    notes: Vec<(String, String)>,
}

impl RunReading {
    fn count(&self, source: ContextSource) -> usize {
        self.blocks.iter().filter(|b| b.source == source).count()
    }

    /// Adds the mail to the block of the page or note when it is there; false when it is not.
    fn mark(&mut self, source: ContextSource, title: &str, mail: usize) -> bool {
        let Some(block) = self.blocks.iter_mut().find(|b| b.source == source && b.title == title) else {
            return false;
        };
        if !block.mails.contains(&mail) {
            block.mails.push(mail);
        }
        true
    }
}

/// Sender, subject, date and unsubscribe link of a mail, as a row shows them.
type Texts = (String, String, String, Option<String>);

/// What one mail of the batch came to.
enum Step {
    /// The mail is taken: its row state, and the stored summary that goes into the batch summary.
    Taken(InboxRowState, Option<String>),
    /// The mail is gone from the mailbox; the next run does not see it.
    Gone,
    /// The run ends here, with this outcome.
    Stop(MailRunOutcome),
    /// The database failed.
    Store(StoreError),
}

/// Releases the running flag when the run ends or its future is dropped.
struct Running(Arc<AtomicBool>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Holds the running flag for Erase Everything: no run is going and none starts until it is dropped.
pub struct RunHold {
    _running: Running,
    stopping: Arc<AtomicBool>,
}

impl Drop for RunHold {
    fn drop(&mut self) {
        self.stopping.store(false, Ordering::SeqCst);
    }
}

/// A run that passed its checks and has a batch: it holds the running flag until it ends.
struct Started {
    _running: Running,
    run_id: i64,
    batch: Vec<String>,
    /// The date of the newest inbox mail of each thread: a Sent mail older than it is not the last of its thread.
    inbox_newest: HashMap<String, DateTime<FixedOffset>>,
}

/// The latest instant at or before `now` at which one of `hours` (0 to 23, in `zone`) began, today or yesterday.
fn due_hour(now: DateTime<Utc>, hours: &[u32], zone: Tz) -> Option<DateTime<Utc>> {
    let local = now.with_timezone(&zone);
    (0..2)
        .filter_map(|back| local.date_naive().checked_sub_days(chrono::Days::new(back)))
        .flat_map(|day| hours.iter().filter_map(move |h| on_clock(day.and_hms_opt(*h, 0, 0)?, zone)))
        .filter(|at| *at <= now)
        .max()
}

/// A Mail Inbox Run (ADR 0074): takes a batch of inbox mail, gets each one its verdict, summary and Proposal through
/// [`MailAssist`], and writes one summary of the batch. It reads through the Mail port. Its one write is the label
/// "Assistant" on each mail it took, sent through the OutboundPort under the user's standing Approval for that tool
/// (ADR 0075); without that Approval it changes nothing in the mailbox, the Tasks or the Vault.
pub struct MailInboxRunService {
    me: Weak<Self>,
    mail: Arc<MailService>,
    notebook: Arc<dyn Notebook>,
    vault: Arc<VaultService>,
    assist: Arc<dyn MailAssist>,
    assist_store: Arc<dyn MailAssistStore>,
    store: Arc<dyn MailInboxRunStore>,
    chores: Arc<dyn ChoreStore>,
    approvals: Arc<dyn ApprovalStore>,
    outbound: Arc<OutboundPort>,
    model: Arc<dyn ModelGateway>,
    clock: Arc<dyn Clock>,
    tokens: Arc<dyn TokenCounter>,
    settings: LiveSettings,
    memory: Arc<MemoryWatch>,
    turns: watch::Receiver<usize>,
    running: Arc<AtomicBool>,
    /// Erase Everything waits for the run: it ends after the mail in hand, and no new run starts.
    stopping: Arc<AtomicBool>,
    /// When the schedule last started a run, also one that found no mail and so left no run row.
    // shortcut: kept in memory, so a restart after a set hour starts one more run, which lists the inbox and, with
    // nothing to take, stops; keep it in the database if that listing costs too much.
    scheduled: Mutex<Option<DateTime<Utc>>>,
    /// The texts of the rows last shown or taken, so a report read while a run goes lists its rows without a Gmail
    /// read. Memory only: no mail text is stored in the database.
    texts: Mutex<HashMap<String, Texts>>,
    /// The note each Inform proposal found for its mail, so a report does not search the Vault again and the proposed
    /// note stays the same while the row is open (ADR 0081).
    inform_notes: Mutex<HashMap<String, String>>,
}

impl MailInboxRunService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        mail: Arc<MailService>,
        notebook: Arc<dyn Notebook>,
        vault: Arc<VaultService>,
        assist: Arc<dyn MailAssist>,
        ports: &Ports,
        tokens: Arc<dyn TokenCounter>,
        settings: LiveSettings,
        memory: Arc<MemoryWatch>,
        turns: watch::Receiver<usize>,
        outbound: Arc<OutboundPort>,
    ) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            mail,
            notebook,
            vault,
            assist,
            assist_store: ports.mail_assist.clone(),
            store: ports.mail_inbox_runs.clone(),
            chores: ports.chores.clone(),
            approvals: ports.approvals.clone(),
            outbound,
            model: ports.model.clone(),
            clock: ports.clock.clone(),
            tokens,
            settings,
            memory,
            turns,
            running: Arc::new(AtomicBool::new(false)),
            stopping: Arc::new(AtomicBool::new(false)),
            scheduled: Mutex::new(None),
            texts: Mutex::new(HashMap::new()),
            inform_notes: Mutex::new(HashMap::new()),
        })
    }

    /// Stops a run that goes, after the mail it has in hand, waits for it to end, and keeps any run from starting
    /// while the hold lives (ADR 0041).
    // shortcut: a model call in hand is waited for, not cancelled; cancel it if an erase must not wait for one.
    pub async fn hold(&self) -> RunHold {
        self.stopping.store(true, Ordering::SeqCst);
        while self.running.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        self.texts.lock().unwrap().clear();
        self.inform_notes.lock().unwrap().clear();
        RunHold { _running: Running(self.running.clone()), stopping: self.stopping.clone() }
    }

    /// The report of a first run that has taken no mail yet.
    fn placeholder(&self) -> InboxRun {
        InboxRun {
            id: 0,
            origin: InboxRunOrigin::User,
            started_at: self.clock.now(),
            ended_at: None,
            outcome: None,
            summary: None,
            older_not_read: false,
        }
    }

    /// The inbox ids, newest first, and whether the inbox holds more mails than the listing reaches.
    async fn inbox(&self) -> Result<Inbox, ()> {
        let (mut ids, mut after, mut capped) = (Vec::new(), None::<String>, false);
        let mut newest: HashMap<String, DateTime<FixedOffset>> = HashMap::new();
        loop {
            let page = self.mail.search("", after.as_deref()).await.map_err(drop)?;
            for hit in page.messages {
                if let Ok(date) = DateTime::parse_from_rfc2822(&hit.date) {
                    let at = newest.entry(hit.thread_id).or_insert(date);
                    *at = (*at).max(date);
                }
                ids.push(hit.id);
            }
            capped |= page.capped;
            match page.next {
                Some(next) => after = Some(next),
                None => return Ok((ids, capped, newest)),
            }
        }
    }

    /// The date of the newest mail the user sent in each thread, from the Sent folder. A search that fails leaves the
    /// map short: no Waiting-for is proposed, and the run goes on.
    async fn sent_threads(&self) -> HashMap<String, DateTime<FixedOffset>> {
        let (mut latest, mut after) = (HashMap::new(), None::<String>);
        for _ in 0..SENT_PAGES {
            let Ok(page) = self.mail.search("in:sent", after.as_deref()).await else { break };
            for sent in page.messages {
                let Ok(date) = DateTime::parse_from_rfc2822(&sent.date) else { continue };
                let newest: &mut DateTime<FixedOffset> = latest.entry(sent.thread_id).or_insert(date);
                *newest = (*newest).max(date);
            }
            match page.next {
                Some(next) => after = Some(next),
                None => break,
            }
        }
        latest
    }

    /// The outcome that ends the run when `error` is not a failure of this mail. A model that does not answer ends
    /// the run: the next mail would fail the same way.
    fn stops(&self, error: &MailAssistError) -> Option<MailRunOutcome> {
        match error {
            MailAssistError::Unavailable(MailAssistUnavailable::Off) => Some(MailRunOutcome::Stopped),
            MailAssistError::Unavailable(MailAssistUnavailable::Mailbox) => {
                Some(MailRunOutcome::MailboxError)
            }
            _ if self.memory.refused() => Some(MailRunOutcome::Refused),
            MailAssistError::Unavailable(MailAssistUnavailable::Model) => Some(MailRunOutcome::Failed),
            _ => None,
        }
    }

    /// What a failed step comes to: the end of the run, a store failure, or a row in `state`.
    fn failed(&self, error: MailAssistError, state: InboxRowState) -> Step {
        match error {
            MailAssistError::Store(error) => Step::Store(error),
            error => self.stops(&error).map_or(Step::Taken(state, None), Step::Stop),
        }
    }

    /// The verdict, then, for a mail the verdict does not flag, its Proposal and summary. A flagged mail is never
    /// sent to the model again: an instructing mail gets no Proposal and no summary, spam or phishing gets Archive.
    async fn take(&self, id: &str) -> Step {
        let verdict = match self.assist.verdict(id).await {
            Ok(Some(verdict)) => verdict,
            Ok(None) => return Step::Gone,
            Err(error) => return self.failed(error, InboxRowState::NoVerdict),
        };
        if verdict.assistant_instructions {
            return Step::Taken(InboxRowState::Instructing, None);
        }
        if verdict.spam_or_phishing {
            return Step::Taken(InboxRowState::Proposed, None);
        }
        match self.assist.propose(id).await {
            Ok(Some(proposal)) if proposal.act == ProposedAct::Reply && proposal.draft.is_none() => {
                if let Err(step) = self.write_draft(id, proposal).await {
                    return step;
                }
            }
            Ok(Some(_)) => {}
            Ok(None) => return Step::Gone,
            Err(error) => return self.failed(error, InboxRowState::NoProposal),
        }
        match self.assist.summary(id).await {
            Ok(summary) => Step::Taken(InboxRowState::Proposed, summary),
            Err(error) => self.failed(error, InboxRowState::Proposed),
        }
    }

    /// The draft of a Reply Proposal, written with the reply prompt and stored in the Proposal's row, not as a `draft`
    /// row (ADR 0083). A draft that cannot be written leaves the row without one: it shows Keep. Err: the run goes on
    /// with this step instead.
    async fn write_draft(&self, id: &str, proposal: MailProposal) -> Result<(), Step> {
        let text = match self.assist.draft_revision(id, None, None).await {
            Ok(Some(text)) => text,
            Ok(None) => return Err(Step::Gone),
            Err(MailAssistError::Store(error)) => return Err(Step::Store(error)),
            Err(error) => return self.stops(&error).map_or(Ok(()), |outcome| Err(Step::Stop(outcome))),
        };
        if let Some(row) = self.assist_store.find(id, MailAssistKind::Triage).map_err(Step::Store)? {
            let body = proposal_body(&MailProposal { draft: Some(text), ..proposal });
            self.assist_store.save(&MailAssistEntry { body, ..row }).map_err(Step::Store)?;
        }
        Ok(())
    }

    /// The one summary of the batch. Err: the outcome the run ends with instead.
    async fn batch_summary(
        &self,
        summaries: &[String],
        context: &[RunContext],
        turns: &mut watch::Receiver<usize>,
    ) -> Result<String, MailRunOutcome> {
        let prompt = mail_run_summary_prompt(summaries, context, room(&self.settings), &*self.tokens)
            .ok_or(MailRunOutcome::Failed)?;
        match until_turn(turns, self.model.summarize_mail(&prompt)).await {
            None => Err(MailRunOutcome::Stopped),
            Some(Ok(summary)) => Ok(summary),
            Some(Err(_)) if self.memory.refused() => Err(MailRunOutcome::Refused),
            Some(Err(_)) => Err(MailRunOutcome::Failed),
        }
    }

    /// Adds the Notebook pages `mail` is about, and for each the Vault note found by the page's title (ADR 0079). The
    /// Vault is never searched with text from the mail. A read that fails is skipped.
    async fn read_context(&self, mail: &MailMessage, number: usize, reading: &mut RunReading) {
        // The five pages are held: `related` would cost an embedding call for nothing.
        if reading.count(ContextSource::Page) == MAX_CONTEXT {
            return;
        }
        let pages = match self.notebook.related(mail).await {
            Ok(related) => related.pages,
            Err(error) => {
                tracing::warn!(error = kind(&error), "the pages a mail is about could not be read");
                return;
            }
        };
        for page in pages {
            if reading.mark(ContextSource::Page, &page.title, number) {
                let note = reading
                    .notes
                    .iter()
                    .find(|(title, _)| *title == page.title)
                    .map(|(_, path)| path.clone());
                if let Some(path) = note {
                    reading.mark(ContextSource::Note, &path, number);
                }
                continue;
            }
            if reading.count(ContextSource::Page) == MAX_CONTEXT {
                break;
            }
            if reading.notebook.is_none() {
                reading.notebook = Some(
                    self.notebook
                        .read()
                        .await
                        .inspect_err(|error| {
                            tracing::warn!(error = kind(error), "the Notebook could not be read");
                        })
                        .ok(),
                );
            }
            let Some(Some(notebook)) = &reading.notebook else { return };
            let Some(read) = notebook.pages.iter().find(|p| p.title == page.title && p.kind == page.kind)
            else {
                continue;
            };
            let text = read.markdown.clone();
            reading.blocks.push(RunContext {
                mails: vec![number],
                title: page.title.clone(),
                source: ContextSource::Page,
                text,
            });
            let Some(path) = self.vault.note_named(&page.title) else { continue };
            reading.notes.push((page.title.clone(), path.clone()));
            // Never more than five notes: a note comes with a page and there are at most five pages.
            if !reading.mark(ContextSource::Note, &path, number)
                && let Some(text) = self.vault.read(&path)
            {
                reading.blocks.push(RunContext {
                    mails: vec![number],
                    title: path,
                    source: ContextSource::Note,
                    text,
                });
            }
        }
    }

    /// Checks whether a run may start and takes its batch. Ok(None): there is nothing to take, and no run row is
    /// written.
    async fn start(&self, origin: InboxRunOrigin) -> Result<Result<Option<Started>, RunRefusal>, StoreError> {
        let settings = self.settings.get();
        if !settings.mail_inbox_run.enabled || !settings.mail_assist.enabled {
            return Ok(Err(RunRefusal::Off));
        }
        // An Erase Everything that waits for the run to end also keeps a new one from starting.
        if self.stopping.load(Ordering::SeqCst)
            || self.running.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err()
        {
            return Ok(Err(RunRefusal::Running));
        }
        let running = Running(self.running.clone());
        if !self.mail.configured() {
            return Ok(Err(RunRefusal::Mailbox));
        }
        if self.memory.refused() {
            return Ok(Err(RunRefusal::Memory));
        }
        if *self.turns.borrow() > 0 {
            return Ok(Err(RunRefusal::Turn));
        }
        let Ok((inbox, older_not_read, inbox_newest)) = self.inbox().await else {
            return Ok(Err(RunRefusal::Mailbox));
        };
        // The report holds at most max_mails open rows: the run only tops it up. A row whose mail is not in the
        // listing may still be in the inbox, further back than the listing reaches: Gmail says.
        let max = settings.mail_inbox_run.max_mails as usize;
        let in_inbox: HashSet<&String> = inbox.iter().collect();
        let mut open = 0;
        for row in self.store.mails()?.iter().filter(|row| row.closed_as.is_none()) {
            if open >= max {
                break;
            }
            if in_inbox.contains(&row.mail_id) {
                open += 1;
            } else {
                match self.mail.message(&row.mail_id).await {
                    Ok(Some(mail)) if mail.in_inbox => open += 1,
                    // Out of the inbox elsewhere: the row is closed, and its mail is not read again.
                    Ok(_) => {
                        self.store.close(&row.mail_id, Some(InboxRowClosed::Gone), self.clock.now())?;
                    }
                    // One mail that cannot be read does not stop the run: it counts as no open row.
                    Err(_) => {}
                }
            }
        }
        let taken = self.store.taken()?;
        let batch: Vec<String> = inbox
            .iter()
            .rev()
            .filter(|id| !taken.contains(*id))
            .take(max.saturating_sub(open))
            .cloned()
            .collect();
        if batch.is_empty() {
            return Ok(Ok(None));
        }
        let run_id = self.store.start(origin, self.clock.now(), older_not_read)?;
        Ok(Ok(Some(Started { _running: running, run_id, batch, inbox_newest })))
    }

    /// Runs the batch and ends the run row. A database failure ends the run as failed.
    async fn execute(&self, started: Started) {
        let run_id = started.run_id;
        if let Err(error) = self.go(started).await {
            tracing::warn!(error = kind(&error), "the mail inbox run failed");
            if let Err(error) = self.store.end(run_id, MailRunOutcome::Failed, None, self.clock.now()) {
                tracing::warn!(error = kind(&error), "the mail inbox run could not be ended");
            }
        }
    }

    async fn go(&self, started: Started) -> Result<(), StoreError> {
        let Started { run_id, batch, inbox_newest, .. } = started;
        let mut turns = self.turns.clone();
        let sent = self.sent_threads().await;
        let (mut outcome, mut summaries, mut position) = (MailRunOutcome::Done, Vec::new(), 0);
        let mut reading = RunReading::default();
        // Read once: switching the setting during a run applies from the next run (ADR 0079).
        let use_notes = self.settings.get().mail_inbox_run.use_notes;
        for id in batch {
            if *turns.borrow() > 0 || self.stopping.load(Ordering::SeqCst) {
                outcome = MailRunOutcome::Stopped;
            } else if self.memory.refused() {
                outcome = MailRunOutcome::Refused;
            } else {
                // The mailbox read is outside until_turn: a turn drops only the work on the model.
                // shortcut: the reads inside verdict, propose and summary stay inside it, because MailAssist reads
                // the mail itself; split them with a call that takes the mail if a dropped read costs too much.
                let message = match self.mail.message(&id).await {
                    Ok(Some(mail)) => mail,
                    Ok(None) => continue,
                    Err(_) => {
                        outcome = MailRunOutcome::MailboxError;
                        break;
                    }
                };
                let thread_id = message.thread_id.clone();
                let texts = (
                    message.from.clone(),
                    message.subject.clone(),
                    message.date.clone(),
                    message.unsubscribe_link.clone(),
                );
                match until_turn(&mut turns, self.take(&id)).await {
                    None => outcome = MailRunOutcome::Stopped,
                    Some(Step::Stop(stop)) => outcome = stop,
                    Some(Step::Store(error)) => return Err(error),
                    Some(Step::Gone) => continue,
                    Some(Step::Taken(state, summary)) => {
                        position += 1;
                        // A mail with a summary is not instructing, spam or phishing: only such a mail adds context.
                        if summary.is_some() && use_notes {
                            self.read_context(&message, summaries.len() + 1, &mut reading).await;
                        }
                        summaries.extend(summary);
                        // shortcut: only the user's newest mail of the thread is seen, not a later mail of the other side
                        // that is no longer in the inbox; the Proposal is only a hint the user can leave.
                        let waiting_for = state == InboxRowState::Proposed
                            && DateTime::parse_from_rfc2822(&texts.2).is_ok_and(|date| {
                                let newest = inbox_newest.get(&thread_id).map_or(date, |n| (*n).max(date));
                                sent.get(&thread_id).is_some_and(|last| *last > newest)
                            });
                        self.texts.lock().unwrap().insert(id.clone(), texts);
                        self.store.add_mail(&InboxRunMail {
                            mail_id: id.clone(),
                            run_id,
                            thread_id,
                            position,
                            state,
                            waiting_for,
                            closed_as: None,
                            closed_at: None,
                        })?;
                        self.label(&id).await;
                        continue;
                    }
                }
            }
            break;
        }
        // A stop during the last mail ends the run as stopped, without the summary call.
        if outcome == MailRunOutcome::Done && (*turns.borrow() > 0 || self.stopping.load(Ordering::SeqCst)) {
            outcome = MailRunOutcome::Stopped;
        }
        let mut summary = None;
        if outcome == MailRunOutcome::Done && !summaries.is_empty() {
            match self.batch_summary(&summaries, &reading.blocks, &mut turns).await {
                Ok(text) => summary = Some(text),
                Err(failed) => outcome = failed,
            }
        }
        tracing::info!(outcome = outcome.name(), mails = position, "the mail inbox run ended");
        self.store.end(run_id, outcome, summary.as_deref(), self.clock.now())?;
        self.store.trim_runs(KEEP_RUNS)
    }

    /// Puts the label "Assistant" on a mail the run took, when the user gave the standing Approval for it. The write
    /// goes through the OutboundPort, which stores the Disclosure first. A label that cannot be put on does not fail
    /// the run: the mail stays taken.
    async fn label(&self, mail_id: &str) {
        let standing = match self.approvals.button_always("gmail", LABEL_TOOL) {
            Ok(Some(standing)) => standing,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(error = kind(&error), "the standing Approval for the label could not be read");
                return;
            }
        };
        let arguments = json!({ "message_id": mail_id }).to_string();
        match self
            .outbound
            .send_button_act("gmail", LABEL_TOOL, &arguments, &arguments, standing.id, ApprovalChoice::Always)
            .await
        {
            Ok(ButtonAct::Sent) => {}
            Ok(other) => tracing::warn!(result = ?other, "the label was not put on a mail of the run"),
            Err(error) => tracing::warn!(error = kind(&error), "the label could not be put on a mail"),
        }
    }

    /// Inform is still to be done for the row: it is open or applied. The caller has checked that no Inform is recorded.
    fn inform_open(mail: &InboxRunMail) -> bool {
        matches!(mail.closed_as, None | Some(InboxRowClosed::Applied))
    }

    /// The Inform of a mail (ADR 0081): its stored summary as text for a Vault note, the note the subject matches or
    /// else a new one in the writable folder named by day and subject. None without a Vault in use or a stored summary.
    fn inform_of(
        &self,
        mail: &InboxRunMail,
        subject: &str,
        today: NaiveDate,
    ) -> Result<Option<MailProposal>, StoreError> {
        let Some(folder) = self.vault.writable_folder() else { return Ok(None) };
        let Some(summary) = self.assist_store.find(&mail.mail_id, MailAssistKind::Summary)? else {
            return Ok(None);
        };
        // The day of the run that took the mail, so the note is the same on every report built later.
        let day =
            self.store.runs()?.iter().find(|run| run.id == mail.run_id).map_or(today, |run| {
                run.started_at.with_timezone(&self.settings.get().place.zone).date_naive()
            });
        let day = day.to_string();
        let cached = self.inform_notes.lock().unwrap().get(&mail.mail_id).cloned();
        let note = cached.unwrap_or_else(|| {
            let found = self
                .vault
                .matching_note(subject)
                .unwrap_or_else(|| format!("{folder}/{}", note_name(&day, subject)));
            self.inform_notes.lock().unwrap().insert(mail.mail_id.clone(), found.clone());
            found
        });
        let title = task_title(subject).unwrap_or_default();
        Ok(Some(MailProposal {
            note: Some(note),
            text: Some(format!("### {day} {title}\n\n{}", summary.body.trim())),
            ..MailProposal::new(ProposedAct::Inform, "")
        }))
    }

    /// The Proposals the report shows for a mail that has them (ADR 0076). Spam or phishing: Archive, without a reason.
    /// Else by the stored act: `archive` is Archive; `task` is a Task and Archive; `reply` with a draft is a Reply and
    /// Archive (ADR 0083); any other act is Keep. A mail the user already answered also gets Waiting-for first, and it
    /// takes the place of Keep with Archive.
    fn proposals_of(
        &self,
        mail: &InboxRunMail,
        spam: bool,
        from: &str,
        subject: &str,
        unsubscribe: Option<&str>,
        informs: &[AppliedInform],
    ) -> Result<Vec<MailProposal>, StoreError> {
        let today = self.clock.now().with_timezone(&self.settings.get().place.zone).date_naive();
        // A day in the past, or more than a year ahead, is a misreading of the mail: the Task has none.
        let sane = |day: Option<NaiveDate>| day.filter(|d| *d >= today && *d <= today + Days::new(366));
        let archive = |reason: String| MailProposal::new(ProposedAct::Archive, reason);
        let mut proposals = if spam {
            vec![archive(String::new())]
        } else {
            match self
                .assist_store
                .find(&mail.mail_id, MailAssistKind::Triage)?
                .and_then(|row| parse_proposal(&row.body))
            {
                None => Vec::new(),
                Some(p) => match p.act {
                    ProposedAct::Archive => vec![archive(p.reason)],
                    ProposedAct::Task => vec![
                        MailProposal {
                            title: p.title.or_else(|| task_title(subject)),
                            due: sane(p.due),
                            ..p
                        },
                        archive(String::new()),
                    ],
                    // A Reply with a draft is offered; without one (the draft could not be written) it is Keep.
                    // A report as spam closed the row: it offers no Reply any more.
                    ProposedAct::Reply
                        if p.draft.is_some() && mail.closed_as != Some(InboxRowClosed::Spam) =>
                    {
                        vec![p, archive(String::new())]
                    }
                    // The proposal of a row that has its Inform is built from the stored record, with no search, so
                    // Undo all brings the form back. A row the user closed is not searched for a note again.
                    ProposedAct::Inform => match match informs.iter().find(|i| i.mail_id == mail.mail_id) {
                        Some(record) => Some(MailProposal {
                            note: Some(record.note.clone()),
                            text: Some(record.written.trim().to_string()),
                            ..MailProposal::new(ProposedAct::Inform, "")
                        }),
                        None => Self::inform_open(mail)
                            .then(|| self.inform_of(mail, subject, today))
                            .transpose()?
                            .flatten(),
                    } {
                        Some(inform) => {
                            vec![MailProposal { reason: p.reason.clone(), ..inform }, archive(String::new())]
                        }
                        None => vec![archive(p.reason)],
                    },
                    _ => vec![MailProposal::new(ProposedAct::Keep, p.reason)],
                },
            }
        };
        if mail.waiting_for && !spam {
            if proposals.iter().all(|p| p.act == ProposedAct::Keep) {
                proposals = vec![archive(String::new())];
            }
            proposals.insert(
                0,
                MailProposal {
                    title: task_title(&format!("Waiting for {}", sender_name(from))),
                    due: Some(add_working_days(today, WAITING_DAYS)),
                    ..MailProposal::new(ProposedAct::WaitingFor, "You wrote the last message of this thread.")
                },
            );
        }
        // The link is the mail's own and nothing is sent to it: the user opens it in the browser (ADR 0082).
        if let Some(link) = unsubscribe {
            proposals.push(MailProposal {
                link: Some(link.to_string()),
                ..MailProposal::new(ProposedAct::Unsubscribe, "")
            });
        }
        Ok(proposals)
    }
}

#[async_trait]
impl MailInboxRuns for MailInboxRunService {
    async fn run_now(&self) -> Result<Result<(), RunRefusal>, StoreError> {
        Ok(match self.start(InboxRunOrigin::User).await? {
            Ok(Some(started)) => {
                if let Some(me) = self.me.upgrade() {
                    tokio::spawn(async move { me.execute(started).await });
                }
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(refusal) => Err(refusal),
        })
    }

    async fn wake(&self) {
        let settings = self.settings.get();
        let now = self.clock.now();
        let Some(due) = due_hour(now, &settings.mail_inbox_run.hours, settings.place.zone) else { return };
        let last_run = match self.store.runs() {
            Ok(runs) => {
                runs.iter().filter(|r| r.origin == InboxRunOrigin::Schedule).map(|r| r.started_at).max()
            }
            Err(error) => {
                tracing::warn!(error = kind(&error), "the mail inbox runs could not be read");
                return;
            }
        };
        let tried = *self.scheduled.lock().unwrap();
        if last_run.into_iter().chain(tried).any(|at| at >= due) {
            return;
        }
        // The user waits for the answer of a Chore: it goes first, and the next wake tries again (ADR 0100).
        match chore_waits(&*self.chores, &self.settings) {
            Ok(false) => {}
            Ok(true) => return,
            Err(error) => return tracing::warn!(error = kind(&error), "the chores could not be read"),
        }
        match self.start(InboxRunOrigin::Schedule).await {
            Ok(Ok(started)) => {
                *self.scheduled.lock().unwrap() = Some(now);
                if let Some(started) = started {
                    self.execute(started).await;
                }
            }
            Ok(Err(refusal)) => tracing::debug!(?refusal, "no scheduled mail inbox run"),
            Err(error) => tracing::warn!(error = kind(&error), "the mail inbox run could not start"),
        }
    }

    fn running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    async fn report(&self) -> Result<Option<InboxReport>, StoreError> {
        let running = self.running();
        let run = match self.store.latest()? {
            Some(run) => run,
            None if running => self.placeholder(),
            None => return Ok(None),
        };
        let mut rows = Vec::new();
        let mut shown = HashMap::new();
        let acts = self.store.acts()?;
        let drafts = self.store.drafts()?;
        let informs = self.store.informs()?;
        // shortcut: one Gmail read after another, the rows of the latest run and the open rows of earlier ones; read
        // them at the same time if the report is slow.
        for mail in self.store.mails()? {
            if mail.closed_as == Some(InboxRowClosed::Gone) {
                continue;
            }
            // The rows of the latest run stay, closed or not. Of an earlier run the open ones stay, and the ones
            // closed since the latest run started, so an Archive keeps its Undo.
            // An applied row with an Inform and no Task stays until Undo all takes the text out.
            let informed = informs.iter().any(|i| i.mail_id == mail.mail_id);
            // shortcut: an applied row with only an Inform stays for as long as its record lasts; no age limit, add one if
            // such rows pile up.
            let text_only = mail.closed_as == Some(InboxRowClosed::Applied)
                && informed
                && !acts.iter().any(|a| a.mail_id == mail.mail_id);
            if mail.run_id != run.id
                && mail.closed_as.is_some()
                && mail.closed_at.is_none_or(|at| at < run.started_at)
                && !text_only
            {
                continue;
            }
            // While a run goes a row's texts come from memory: a poll must not read every row from Gmail. A row not in
            // memory is read once, and then it is.
            let cached = if running { self.texts.lock().unwrap().get(&mail.mail_id).cloned() } else { None };
            let read = if cached.is_some() { Ok(None) } else { self.mail.message(&mail.mail_id).await };
            // A mail that left the inbox elsewhere drops out, and its open row is closed so that no run or report
            // reads it again; one archived or reported as spam from the report stays, with Undo.
            let left = match &read {
                _ if running => false,
                Ok(None) => true,
                Ok(Some(m)) => !m.in_inbox,
                Err(_) => false,
            };
            // A row with an Inform stays too: Undo all has the text to take out.
            if left
                && !informed
                && !matches!(mail.closed_as, Some(InboxRowClosed::Archived | InboxRowClosed::Spam))
            {
                if mail.closed_as.is_none() {
                    self.store.close(&mail.mail_id, Some(InboxRowClosed::Gone), self.clock.now())?;
                }
                continue;
            }
            let texts = match read.ok().flatten() {
                Some(m) => Some((m.from, m.subject, m.date, m.unsubscribe_link)),
                None => cached,
            };
            let verdict = self
                .assist_store
                .find(&mail.mail_id, MailAssistKind::Verdict)?
                .and_then(|row| parse_verdict(&row.body));
            let spam = verdict.as_ref().is_some_and(|v| v.spam_or_phishing);
            // Only a mail with a clean verdict and a sender that passed the check (a missing result does not pass),
            // and not reported as spam (ADR 0082).
            let unsubscribe = texts.as_ref().and_then(|t| t.3.as_deref()).filter(|_| {
                mail.closed_as != Some(InboxRowClosed::Spam)
                    && verdict.as_ref().is_some_and(|v| !v.flags() && v.auth == AuthResult::Pass)
            });
            let failure = match mail.state {
                InboxRowState::NoVerdict => {
                    self.assist_store.failure(&mail.mail_id, MailAssistKind::Verdict)?.map(|f| f.cause)
                }
                _ => None,
            };
            let proposals = if mail.state == InboxRowState::Proposed {
                let (from, subject, ..) = texts.clone().unwrap_or_default();
                self.proposals_of(&mail, spam, &from, &subject, unsubscribe, &informs)?
            } else {
                Vec::new()
            };
            let done = acts
                .iter()
                .filter(|a| a.mail_id == mail.mail_id)
                .map(|a| a.act)
                .chain(drafts.iter().any(|d| d.mail_id == mail.mail_id).then_some(ProposedAct::Reply))
                .chain(informs.iter().filter(|i| i.mail_id == mail.mail_id).map(|_| ProposedAct::Inform))
                .collect();
            let inform_note = informs.iter().find(|i| i.mail_id == mail.mail_id).map(|i| i.note.clone());
            let found = texts.is_some();
            let (from, subject, date, _) = texts.clone().unwrap_or_default();
            if let Some(texts) = texts {
                shown.insert(mail.mail_id.clone(), texts);
            }
            rows.push(InboxRow {
                mail_id: mail.mail_id,
                run_id: mail.run_id,
                from,
                subject,
                date,
                found,
                state: mail.state,
                proposals,
                applied: done,
                spam,
                failure,
                closed_as: mail.closed_as,
                inform_note,
            });
        }
        // A report that began with no run going must not wipe the texts a run took meanwhile, and after Erase
        // Everything stopped the run no text is kept.
        if !self.stopping.load(Ordering::SeqCst) {
            let mut cache = self.texts.lock().unwrap();
            if self.running() {
                cache.extend(shown);
            } else {
                *cache = shown;
            }
        }
        let open = rows.iter().filter(|row| row.closed_as.is_none()).count();
        Ok(Some(InboxReport { run, rows, open, running }))
    }

    async fn close(&self, mail_id: &str, closed: InboxRowClosed) -> Result<bool, StoreError> {
        self.store.close(mail_id, Some(closed), self.clock.now())
    }

    fn labelling(&self) -> Result<bool, StoreError> {
        Ok(self.approvals.button_always("gmail", LABEL_TOOL)?.is_some())
    }

    fn label_on(&self) -> Result<(), StoreError> {
        self.approvals
            .grant(&StandingApproval {
                id: ApprovalId::mint(),
                connector: "gmail".into(),
                tool: LABEL_TOOL.into(),
                session_id: None,
                origin: ApprovalOrigin::Button,
                granted_at: self.clock.now(),
            })
            .map(drop)
    }

    fn label_off(&self) -> Result<(), StoreError> {
        if let Some(standing) = self.approvals.button_always("gmail", LABEL_TOOL)? {
            self.approvals.revoke_always(standing.id)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_hour_the_clocks_skip_is_due_an_hour_later() {
        // In Athens the clocks go from 03:00 to 04:00 on 29 March 2026.
        let due = due_hour("2026-03-29T02:00:00Z".parse().unwrap(), &[3], chrono_tz::Europe::Athens);
        assert_eq!(due, Some("2026-03-29T01:00:00Z".parse().unwrap()));
    }
}
