use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use async_trait::async_trait;
use chrono::{DateTime, Datelike, TimeZone, Utc};
use chrono_tz::Tz;
use pa_domain::connector::{ApprovalChoice, ApprovalOrigin, StandingApproval};
use pa_domain::context::TokenCounter;
use pa_domain::mail::{
    InboxRowClosed, InboxRowState, InboxRun, InboxRunMail, InboxRunOrigin, MailAssistKind, MailProposal,
    MailRunOutcome, ProposedAct, mail_run_summary_prompt,
};
use pa_domain::model::ApprovalId;
use serde_json::json;
use tokio::sync::watch;

use super::mail_assist::{parse_proposal, parse_verdict, room};
use crate::port::inbound::{
    InboxReport, InboxRow, Mail, MailAssist, MailAssistError, MailAssistUnavailable, MailInboxRuns,
    RunRefusal,
};
use crate::port::outbound::{
    ApprovalStore, Clock, MailAssistStore, MailInboxRunStore, ModelGateway, StoreError,
};
use crate::service::background::until_turn;
use crate::service::outbound::ButtonAct;
use crate::service::{MailService, MemoryWatch, OutboundPort, Ports, kind};
use crate::settings::LiveSettings;

/// The runs whose summary is kept (ADR 0074). The rows stay: a mail id is how a mail stays taken.
const KEEP_RUNS: usize = 30;

/// The Gmail tool that applies the label "Assistant" (ADR 0075).
const LABEL_TOOL: &str = "label_assistant";

/// Sender, subject and date of a mail, as a row shows them.
type Texts = (String, String, String);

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
}

/// The latest instant at or before `now` at which one of `hours` (0 to 23, in `zone`) began, today or yesterday.
fn due_hour(now: DateTime<Utc>, hours: &[u32], zone: Tz) -> Option<DateTime<Utc>> {
    let local = now.with_timezone(&zone);
    (0..2)
        .filter_map(|back| local.date_naive().checked_sub_days(chrono::Days::new(back)))
        .flat_map(|day| {
            hours.iter().filter_map(move |h| {
                zone.with_ymd_and_hms(day.year(), day.month(), day.day(), *h, 0, 0).earliest()
            })
        })
        .map(|at| at.with_timezone(&Utc))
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
    assist: Arc<dyn MailAssist>,
    assist_store: Arc<dyn MailAssistStore>,
    store: Arc<dyn MailInboxRunStore>,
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
}

impl MailInboxRunService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        mail: Arc<MailService>,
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
            assist,
            assist_store: ports.mail_assist.clone(),
            store: ports.mail_inbox_runs.clone(),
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
    async fn inbox(&self) -> Result<(Vec<String>, bool), ()> {
        let (mut ids, mut after, mut capped) = (Vec::new(), None::<String>, false);
        loop {
            let page = self.mail.search("", after.as_deref()).await.map_err(drop)?;
            ids.extend(page.messages.into_iter().map(|m| m.id));
            capped |= page.capped;
            match page.next {
                Some(next) => after = Some(next),
                None => return Ok((ids, capped)),
            }
        }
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
            Ok(Some(_)) => {}
            Ok(None) => return Step::Gone,
            Err(error) => return self.failed(error, InboxRowState::NoProposal),
        }
        match self.assist.summary(id).await {
            Ok(summary) => Step::Taken(InboxRowState::Proposed, summary),
            Err(error) => self.failed(error, InboxRowState::Proposed),
        }
    }

    /// The one summary of the batch. Err: the outcome the run ends with instead.
    async fn batch_summary(
        &self,
        summaries: &[String],
        turns: &mut watch::Receiver<usize>,
    ) -> Result<String, MailRunOutcome> {
        let prompt = mail_run_summary_prompt(summaries, room(&self.settings), &*self.tokens)
            .ok_or(MailRunOutcome::Failed)?;
        match until_turn(turns, self.model.summarize_mail(&prompt)).await {
            None => Err(MailRunOutcome::Stopped),
            Some(Ok(summary)) => Ok(summary),
            Some(Err(_)) if self.memory.refused() => Err(MailRunOutcome::Refused),
            Some(Err(_)) => Err(MailRunOutcome::Failed),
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
        let Ok((inbox, older_not_read)) = self.inbox().await else { return Ok(Err(RunRefusal::Mailbox)) };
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
        Ok(Ok(Some(Started { _running: running, run_id, batch })))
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
        let Started { run_id, batch, .. } = started;
        let mut turns = self.turns.clone();
        let (mut outcome, mut summaries, mut position) = (MailRunOutcome::Done, Vec::new(), 0);
        for id in batch {
            if *turns.borrow() > 0 || self.stopping.load(Ordering::SeqCst) {
                outcome = MailRunOutcome::Stopped;
            } else if self.memory.refused() {
                outcome = MailRunOutcome::Refused;
            } else {
                // The mailbox read is outside until_turn: a turn drops only the work on the model.
                // shortcut: the reads inside verdict, propose and summary stay inside it, because MailAssist reads
                // the mail itself; split them with a call that takes the mail if a dropped read costs too much.
                let (thread_id, texts) = match self.mail.message(&id).await {
                    Ok(Some(mail)) => (mail.thread_id, (mail.from, mail.subject, mail.date)),
                    Ok(None) => continue,
                    Err(_) => {
                        outcome = MailRunOutcome::MailboxError;
                        break;
                    }
                };
                match until_turn(&mut turns, self.take(&id)).await {
                    None => outcome = MailRunOutcome::Stopped,
                    Some(Step::Stop(stop)) => outcome = stop,
                    Some(Step::Store(error)) => return Err(error),
                    Some(Step::Gone) => continue,
                    Some(Step::Taken(state, summary)) => {
                        position += 1;
                        summaries.extend(summary);
                        self.texts.lock().unwrap().insert(id.clone(), texts);
                        self.store.add_mail(&InboxRunMail {
                            mail_id: id.clone(),
                            run_id,
                            thread_id,
                            position,
                            state,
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
            match self.batch_summary(&summaries, &mut turns).await {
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
            .send_button_act("gmail", LABEL_TOOL, &arguments, standing.id, ApprovalChoice::Always)
            .await
        {
            Ok(ButtonAct::Sent) => {}
            Ok(other) => tracing::warn!(result = ?other, "the label was not put on a mail of the run"),
            Err(error) => tracing::warn!(error = kind(&error), "the label could not be put on a mail"),
        }
    }

    /// The Proposal the report shows for a mail that has one: Archive for spam or phishing, without a reason, else
    /// the stored act with Archive as itself and any other act as Keep (PER-183 and PER-186 give them their own).
    fn proposal_of(&self, mail_id: &str, spam: bool) -> Result<Option<MailProposal>, StoreError> {
        if spam {
            return Ok(Some(MailProposal { act: ProposedAct::Archive, reason: String::new() }));
        }
        let stored = self
            .assist_store
            .find(mail_id, MailAssistKind::Triage)?
            .and_then(|row| parse_proposal(&row.body));
        Ok(stored.map(|p| MailProposal {
            act: if p.act == ProposedAct::Archive { ProposedAct::Archive } else { ProposedAct::Keep },
            reason: p.reason,
        }))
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
        // shortcut: one Gmail read after another, the rows of the latest run and the open rows of earlier ones; read
        // them at the same time if the report is slow.
        for mail in self.store.mails()? {
            if mail.closed_as == Some(InboxRowClosed::Gone) {
                continue;
            }
            // The rows of the latest run stay, closed or not. Of an earlier run the open ones stay, and the ones
            // closed since the latest run started, so an Archive keeps its Undo.
            if mail.run_id != run.id
                && mail.closed_as.is_some()
                && mail.closed_at.is_none_or(|at| at < run.started_at)
            {
                continue;
            }
            // While a run goes a row's texts come from memory: a poll must not read every row from Gmail. A row not in
            // memory is read once, and then it is.
            let cached = if running { self.texts.lock().unwrap().get(&mail.mail_id).cloned() } else { None };
            let read = if cached.is_some() { Ok(None) } else { self.mail.message(&mail.mail_id).await };
            // A mail that left the inbox elsewhere drops out, and its open row is closed so that no run or report
            // reads it again; one archived from the report stays, with Undo.
            let left = match &read {
                _ if running => false,
                Ok(None) => true,
                Ok(Some(m)) => !m.in_inbox,
                Err(_) => false,
            };
            if left && mail.closed_as != Some(InboxRowClosed::Archived) {
                if mail.closed_as.is_none() {
                    self.store.close(&mail.mail_id, Some(InboxRowClosed::Gone), self.clock.now())?;
                }
                continue;
            }
            let texts = match read.ok().flatten() {
                Some(m) => Some((m.from, m.subject, m.date)),
                None => cached,
            };
            let spam = self
                .assist_store
                .find(&mail.mail_id, MailAssistKind::Verdict)?
                .and_then(|row| parse_verdict(&row.body))
                .is_some_and(|v| v.spam_or_phishing);
            let failure = match mail.state {
                InboxRowState::NoVerdict => {
                    self.assist_store.failure(&mail.mail_id, MailAssistKind::Verdict)?.map(|f| f.cause)
                }
                _ => None,
            };
            let proposal = if mail.state == InboxRowState::Proposed {
                self.proposal_of(&mail.mail_id, spam)?
            } else {
                None
            };
            let found = texts.is_some();
            let (from, subject, date) = texts.clone().unwrap_or_default();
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
                proposal,
                spam,
                failure,
                closed_as: mail.closed_as,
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
