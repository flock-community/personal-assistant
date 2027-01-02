use std::collections::HashSet;
use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use tokio::sync::watch;

use async_trait::async_trait;
use pa_domain::connector::{ToolCall, ToolExchange};
use pa_domain::context::TokenCounter;
use pa_domain::mail::{
    AuthResult, GMAIL, MAIL_ASSIST_TRIES, MailAssistEntry, MailAssistKind, MailAssistOrigin, MailAssistRun,
    MailFailureCause, MailPrompt, MailProposal, MailRunOutcome, MailText, MailVerdict, ProposedAct,
    account_of, discussed_mail, is_mail_account, mail_auth, mail_reply_prompt, mail_summary_prompt,
    mail_triage_prompt, mail_verdict_prompt, without_subject_line,
};
use pa_domain::model::{AssistantMessage, MessageId, Session, SessionId};
use serde_json::{Value, json};

use crate::port::inbound::{
    Mail, MailAssist, MailAssistError, MailAssistUnavailable, MailDraft, MailMessage, MailSearch,
    MailSummary, StoredAssist,
};
use crate::port::outbound::{
    Clock, MailAssistStore, MailDetector, ModelGateway, SessionRepository, StoreError, Transactions,
    in_transaction,
};
use crate::service::background::until_turn;
use crate::service::mail::may_store;
use crate::service::{MailService, MemoryWatch, Ports, kind};
use crate::settings::{LiveSettings, MailAssistSettings};

/// The mails with a saved draft that one page lists.
const DRAFT_PAGE: usize = 25;

/// The name the user gave the account; None for Gmail.
fn user_named(account: &str) -> Option<&str> {
    account.strip_prefix("mail-")
}

/// The subject a draft is listed with when the account does not return its mail.
fn not_returned(mail_id: &str) -> String {
    match user_named(account_of(mail_id)) {
        Some(name) => format!("The mail account {name} did not return this mail"),
        None => "Gmail did not return this mail".into(),
    }
}

/// The room the window leaves for the instruction and the mail: the window minus the reply budget, less a margin.
///
/// shortcut: a margin of 25% of the room, because `EstimatedTokenCounter` undercounts text in CJK scripts and emoji;
/// upgrade by counting with the model server's own tokenizer.
pub(crate) fn room(settings: &LiveSettings) -> usize {
    let budget = settings.get().budget;
    let room = budget.window.saturating_sub(budget.reply);
    room - room / 4
}

/// The Lookup a mail attached with Discuss in chat is stored as, after the name of its account.
const DISCUSSED_MAIL: &str = "_get_message";

/// Whether a mail attached with Discuss in chat is stored under this name.
pub(super) fn is_discussed_mail(call: &str) -> bool {
    call.strip_suffix(DISCUSSED_MAIL).is_some_and(is_mail_account)
}

/// The opening Message of a Session the user opened with Discuss in chat (ADR 0058). It names no subject or sender:
/// those are written by someone else.
fn discuss_opening(account: &str) -> String {
    let (from, drafts) = match user_named(account) {
        Some(name) => (format!("your mail account {name}"), "there"),
        None => ("your inbox".into(), "in Gmail"),
    };
    format!(
        "I've attached a mail from {from}. I can't send mail or save drafts {drafts}; to keep a reply I write, press Use as draft under it. What would you like to do with it?"
    )
}

fn mail_text(mail: &MailMessage) -> MailText<'_> {
    MailText {
        account: account_of(&mail.id),
        from: &mail.from,
        to: &mail.to,
        subject: &mail.subject,
        date: &mail.date,
        body: &mail.body,
    }
}

fn prompt_of(
    mail: &MailMessage,
    settings: &LiveSettings,
    build: impl FnOnce(&MailText<'_>, usize) -> Option<MailPrompt>,
) -> Result<MailPrompt, MailAssistUnavailable> {
    build(&mail_text(mail), room(settings)).ok_or(MailAssistUnavailable::NoRoom)
}

/// The first MailDetector: the chat model answers, and the header Gmail added says whether the sender is who it
/// claims. The model's answers are hints for the user, not a control for anything else (ADR 0038).
pub struct ChatModelDetector {
    model: Arc<dyn ModelGateway>,
    tokens: Arc<dyn TokenCounter>,
    settings: LiveSettings,
}

impl ChatModelDetector {
    pub fn new(model: Arc<dyn ModelGateway>, tokens: Arc<dyn TokenCounter>, settings: LiveSettings) -> Self {
        Self { model, tokens, settings }
    }
}

#[async_trait]
impl MailDetector for ChatModelDetector {
    async fn check(&self, mail: &MailMessage) -> Result<MailVerdict, MailAssistUnavailable> {
        let prompt =
            prompt_of(mail, &self.settings, |text, room| mail_verdict_prompt(text, room, &*self.tokens))?;
        let reply = self.model.check_mail(&prompt).await.map_err(|_| MailAssistUnavailable::Model)?;
        let auth = mail_auth(&mail.authentication_results);
        Ok(MailVerdict {
            spam_or_phishing: reply.spam_or_phishing,
            assistant_instructions: reply.assistant_instructions,
            auth: auth.result,
            auth_domain: auth.domain,
            reason: reply.reason,
        })
    }
}

fn verdict_body(verdict: &MailVerdict) -> String {
    json!({
        "spamOrPhishing": verdict.spam_or_phishing,
        "assistantInstructions": verdict.assistant_instructions,
        "auth": verdict.auth.name(),
        "authDomain": verdict.auth_domain,
        "reason": verdict.reason,
    })
    .to_string()
}

pub(crate) fn parse_verdict(body: &str) -> Option<MailVerdict> {
    let stored: Value = serde_json::from_str(body).ok()?;
    Some(MailVerdict {
        spam_or_phishing: stored.get("spamOrPhishing")?.as_bool()?,
        assistant_instructions: stored.get("assistantInstructions")?.as_bool()?,
        auth: AuthResult::from_name(stored.get("auth")?.as_str()?)?,
        auth_domain: stored.get("authDomain").and_then(Value::as_str).map(str::to_string),
        reason: stored.get("reason")?.as_str()?.to_string(),
    })
}

pub(crate) fn proposal_body(proposal: &MailProposal) -> String {
    json!({
        "act": proposal.act.name(),
        "reason": proposal.reason,
        "title": proposal.title,
        "due": proposal.due.map(|day| day.to_string()),
        "draft": proposal.draft,
    })
    .to_string()
}

pub(crate) fn parse_proposal(body: &str) -> Option<MailProposal> {
    let stored: Value = serde_json::from_str(body).ok()?;
    Some(MailProposal {
        act: ProposedAct::from_answer(stored.get("act")?.as_str()?)?,
        reason: stored.get("reason")?.as_str()?.to_string(),
        // A row stored before the run (ADR 0076) has neither.
        title: stored.get("title").and_then(Value::as_str).map(str::to_string),
        due: stored.get("due").and_then(Value::as_str).and_then(|day| day.parse().ok()),
        link: None,
        draft: stored.get("draft").and_then(Value::as_str).map(str::to_string),
        note: None,
        text: None,
    })
}

/// The run log keeps this many runs; each write deletes the oldest over it.
const RUN_LOG_CAP: usize = 500;

enum Prefetched {
    Done,
    Stopped,
}

/// What the assistant writes about the user's mail, once, and keeps (ADR 0038). It reaches the mailbox through
/// [`MailService`] only. No Extraction, Approval or Disclosure is involved, and no Session but the one Discuss in chat
/// opens (ADR 0058).
pub struct MailAssistService {
    mail: Arc<MailService>,
    sessions: Arc<dyn SessionRepository>,
    model: Arc<dyn ModelGateway>,
    detector: Arc<dyn MailDetector>,
    store: Arc<dyn MailAssistStore>,
    clock: Arc<dyn Clock>,
    tokens: Arc<dyn TokenCounter>,
    settings: LiveSettings,
    transactions: Arc<dyn Transactions>,
    memory: Arc<MemoryWatch>,
    turns: watch::Receiver<usize>,
}

impl MailAssistService {
    pub fn new(
        mail: Arc<MailService>,
        detector: Arc<dyn MailDetector>,
        ports: &Ports,
        tokens: Arc<dyn TokenCounter>,
        settings: LiveSettings,
        memory: Arc<MemoryWatch>,
        turns: watch::Receiver<usize>,
    ) -> Self {
        Self {
            mail,
            sessions: ports.sessions.clone(),
            model: ports.model.clone(),
            detector,
            store: ports.mail_assist.clone(),
            clock: ports.clock.clone(),
            tokens,
            settings,
            transactions: ports.transactions.clone(),
            memory,
            turns,
        }
    }

    /// Deletes every row of the mail and its failures. A plain delete, not an Erase.
    pub fn delete_for_mail(&self, mail_id: &str) -> Result<usize, StoreError> {
        self.store.delete_for_mail(mail_id)
    }

    fn stored_proposal(&self, mail_id: &str) -> Result<Option<MailProposal>, MailAssistError> {
        Ok(self.store.find(mail_id, MailAssistKind::Triage)?.and_then(|row| parse_proposal(&row.body)))
    }

    pub(crate) fn stored_verdict(&self, mail_id: &str) -> Result<Option<MailVerdict>, MailAssistError> {
        Ok(self.store.find(mail_id, MailAssistKind::Verdict)?.and_then(|row| parse_verdict(&row.body)))
    }

    /// The check of a mail that the chief of staff made a question of (ADR 0105). It also runs while Mail assist is off,
    /// and stores nothing then.
    pub(crate) async fn vet(&self, mail_id: &str) -> Result<Option<MailVerdict>, MailAssistError> {
        if let Some(stored) = self.stored_verdict(mail_id)? {
            return Ok(Some(stored));
        }
        let Some(mail) = self.read(mail_id).await? else { return Ok(None) };
        if self.switched_on().is_err() {
            return Ok(Some(self.detector.check(&mail).await?));
        }
        self.write_verdict(&mail, MailAssistOrigin::User).await.map(Some)
    }

    async fn read(&self, mail_id: &str) -> Result<Option<MailMessage>, MailAssistError> {
        self.mail.message(mail_id).await.map_err(|_| MailAssistUnavailable::Mailbox.into())
    }

    /// Asks the model, then stores as the last step, so a call that is dropped while it waits stores nothing and
    /// counts no try.
    async fn write_summary(
        &self,
        mail: &MailMessage,
        origin: MailAssistOrigin,
    ) -> Result<String, MailAssistError> {
        let written = async {
            let prompt =
                prompt_of(mail, &self.settings, |text, room| mail_summary_prompt(text, room, &*self.tokens))?;
            let summary =
                self.model.summarize_mail(&prompt).await.map_err(|_| MailAssistUnavailable::Model)?;
            self.keep(mail, MailAssistKind::Summary, summary.clone(), origin).await?;
            Ok(summary)
        }
        .await;
        if let Err(error) = &written {
            self.note_failure(&mail.id, MailAssistKind::Summary, error, origin);
        }
        written
    }

    async fn write_verdict(
        &self,
        mail: &MailMessage,
        origin: MailAssistOrigin,
    ) -> Result<MailVerdict, MailAssistError> {
        let written = async {
            let verdict = self.detector.check(mail).await?;
            self.keep(mail, MailAssistKind::Verdict, verdict_body(&verdict), origin).await?;
            Ok(verdict)
        }
        .await;
        if let Err(error) = &written {
            self.note_failure(&mail.id, MailAssistKind::Verdict, error, origin);
        }
        written
    }

    /// Keeps the failure to show it. Model and no-room failures of the prefetch count a try; a mailbox failure is
    /// shown but not counted, so an outage does not block the inbox. A failure of a read the user starts is shown
    /// but not counted. A memory refusal is not a failure of the mail.
    fn note_failure(
        &self,
        mail_id: &str,
        row_kind: MailAssistKind,
        error: &MailAssistError,
        origin: MailAssistOrigin,
    ) {
        if !may_store(&*self.mail, mail_id) {
            return;
        }
        let prefetch = origin == MailAssistOrigin::Prefetch;
        let (cause, counted) = match error {
            MailAssistError::Unavailable(MailAssistUnavailable::Model) if !self.memory.refused() => {
                (MailFailureCause::Model, prefetch)
            }
            MailAssistError::Unavailable(MailAssistUnavailable::NoRoom) => {
                (MailFailureCause::NoRoom, prefetch)
            }
            MailAssistError::Unavailable(MailAssistUnavailable::Mailbox) => {
                (MailFailureCause::Mailbox, false)
            }
            _ => return,
        };
        if let Err(error) = self.store.note_failure(mail_id, row_kind, cause, counted, self.clock.now()) {
            tracing::warn!(error = kind(&error), "the mail-assist failure could not be kept");
        }
    }

    async fn keep(
        &self,
        mail: &MailMessage,
        kind: MailAssistKind,
        body: String,
        origin: MailAssistOrigin,
    ) -> Result<(), MailAssistError> {
        let model = self.model.models().await.ok().and_then(|served| served.current);
        if !may_store(&*self.mail, &mail.id) {
            return Ok(());
        }
        let now = self.clock.now();
        let entry = MailAssistEntry {
            mail_id: mail.id.clone(),
            thread_id: mail.thread_id.clone(),
            kind,
            body,
            model,
            origin: Some(origin),
            created_at: now,
            updated_at: now,
        };
        Ok(self.store.save(&entry)?)
    }

    /// Refuses while the user switched Mail assist off: nothing new is summarised, checked or drafted.
    fn switched_on(&self) -> Result<(), MailAssistUnavailable> {
        if self.settings.get().mail_assist.enabled { Ok(()) } else { Err(MailAssistUnavailable::Off) }
    }

    /// Minutes between two wakes of the background task, as saved now, and at least 1: the configuration file has no
    /// range check.
    pub fn wake_minutes(&self) -> u32 {
        self.settings.get().mail_assist.wake_minutes.max(1)
    }

    fn kept_until(&self, draft: &MailAssistEntry) -> DateTime<Utc> {
        draft.updated_at + Duration::days(i64::from(self.settings.get().mail_assist.draft.ttl_days))
    }

    /// The thread of the mail: from a stored row when there is one, else from the mailbox. None: no such mail.
    async fn thread_id(&self, mail_id: &str) -> Result<Option<String>, MailAssistError> {
        for row_kind in [MailAssistKind::Draft, MailAssistKind::Summary, MailAssistKind::Verdict] {
            if let Some(row) = self.store.find(mail_id, row_kind)? {
                return Ok(Some(row.thread_id));
            }
        }
        Ok(self.read(mail_id).await?.map(|mail| mail.thread_id))
    }

    /// One wake of the background task: the sweeper when it is due, then the prefetch when it is due. It does
    /// nothing without a mail account. The prefetch reads Gmail only.
    pub async fn wake(&self) {
        if self.mail.accounts().is_empty() {
            return;
        }
        let settings = self.settings.get().mail_assist;
        let now = self.clock.now();
        // The sweep runs also while Mail assist is off: what is stored still goes at its time.
        self.sweep(&settings, now);
        if settings.enabled {
            self.prefetch(&settings, now).await;
        }
    }

    /// Whether the task last ran at least `hours` ago, or never. A store that cannot answer counts as not due.
    fn due(&self, task: &str, hours: u32, now: DateTime<Utc>) -> bool {
        match self.store.last_run(task) {
            Ok(last) => last.is_none_or(|at| now - at >= Duration::hours(i64::from(hours))),
            Err(error) => {
                tracing::warn!(task, error = kind(&error), "the mail-assist last run could not be read");
                false
            }
        }
    }

    /// Deletes rows past their TTL, and the oldest summaries and verdicts over their cap. Never a draft for the cap.
    /// Blanks the mail attached to a Session the user never wrote in, under the summary TTL (ADR 0058).
    fn sweep(&self, settings: &MailAssistSettings, now: DateTime<Utc>) {
        if !self.due("sweep", settings.sweep_every_hours, now) {
            return;
        }
        let (mut deleted, mut blanked) = (0, 0);
        let swept = (|| -> Result<(), StoreError> {
            // A proposal is kept under the summary's cap and TTL (ADR 0066).
            for (row_kind, limit) in [
                (MailAssistKind::Summary, settings.summary),
                (MailAssistKind::Verdict, settings.verdict),
                (MailAssistKind::Draft, settings.draft),
                (MailAssistKind::Triage, settings.summary),
            ] {
                let expired = now - Duration::days(i64::from(limit.ttl_days));
                deleted += self.store.delete_older_than(row_kind, expired)?;
                self.store.delete_failures_older_than(row_kind, expired)?;
                if row_kind != MailAssistKind::Draft {
                    deleted += self.store.delete_oldest_over(row_kind, limit.cap as usize)?;
                }
            }
            blanked = self
                .sessions
                .blank_unused_exchanges(now - Duration::days(i64::from(settings.summary.ttl_days)))?;
            self.store.record_run("sweep", now)?;
            Ok(())
        })();
        let outcome = match swept {
            Ok(()) => {
                tracing::info!(deleted, blanked, "the mail-assist sweep ran");
                MailRunOutcome::Done
            }
            Err(error) => {
                tracing::warn!(error = kind(&error), "the mail-assist sweep failed");
                MailRunOutcome::Failed
            }
        };
        self.log_run(MailAssistRun {
            task: "sweep".into(),
            started_at: now,
            ended_at: self.clock.now(),
            outcome,
            handled: 0,
            skipped: 0,
            deleted,
            blanked,
        });
    }

    /// Writes the run and trims the log to its cap, so a prefetch that fails at every wake cannot grow it between two
    /// sweeps. A run log that cannot be written does not stop the task.
    fn log_run(&self, run: MailAssistRun) {
        if let Err(error) = self.store.log_run(&run) {
            tracing::warn!(task = run.task, error = kind(&error), "the mail-assist run could not be logged");
        }
        if let Err(error) = self.store.trim_run_log(RUN_LOG_CAP) {
            tracing::warn!(error = kind(&error), "the mail-assist run log could not be trimmed");
        }
    }

    fn log_prefetch(
        &self,
        started_at: DateTime<Utc>,
        outcome: MailRunOutcome,
        handled: usize,
        skipped: usize,
    ) {
        tracing::info!(handled, skipped, outcome = outcome.name(), "the mail-assist prefetch ended");
        self.log_run(MailAssistRun {
            task: "prefetch".into(),
            started_at,
            ended_at: self.clock.now(),
            outcome,
            handled,
            skipped,
            deleted: 0,
            blanked: 0,
        });
    }

    /// Writes the summary and the verdict of inbox mails that lack one, at most `prefetch_max_mails` mails. It stops
    /// when a turn starts, cancelling the model call in flight. It logs every run, and moves the gate (`record_run`)
    /// only when it reached its end.
    async fn prefetch(&self, settings: &MailAssistSettings, now: DateTime<Utc>) {
        if !settings.prefetch
            || !self.due("prefetch", settings.prefetch_every_hours, now)
            || self.memory.refused()
            || *self.turns.borrow() > 0
        {
            return;
        }
        // `now` was read before the sweep ran: it is the gate's time, and the log gets the real start.
        let started = self.clock.now();
        let ids = match self.inbox_mails_to_prefetch(settings.prefetch_max_mails as usize).await {
            Ok(ids) => ids,
            Err(error) => {
                tracing::warn!(error = kind(&error), "the mail-assist prefetch could not list the inbox");
                self.log_prefetch(started, MailRunOutcome::MailboxError, 0, 0);
                return;
            }
        };
        let mut turns = self.turns.clone();
        let (mut handled, mut skipped) = (0usize, 0usize);
        for id in &ids {
            if *turns.borrow() > 0 || self.switched_on().is_err() {
                return self.log_prefetch(started, MailRunOutcome::Stopped, handled, skipped);
            }
            if self.memory.refused() {
                return self.log_prefetch(started, MailRunOutcome::Refused, handled, skipped);
            }
            match self.prefetch_mail(id, &mut turns).await {
                Ok(Prefetched::Done) => handled += 1,
                Ok(Prefetched::Stopped) => {
                    return self.log_prefetch(started, MailRunOutcome::Stopped, handled, skipped);
                }
                // The model server failing is not a failure of one mail: the run ends after one counted try, so an
                // outage blocks at most one mail per run. The gate moves, so the next try waits for the next run.
                Err(MailAssistError::Unavailable(MailAssistUnavailable::Model)) if !self.memory.refused() => {
                    self.record_prefetch(now);
                    return self.log_prefetch(started, MailRunOutcome::Failed, handled, skipped + 1);
                }
                Err(_) => skipped += 1,
            }
        }
        if self.memory.refused() {
            return self.log_prefetch(started, MailRunOutcome::Refused, handled, skipped);
        }
        self.record_prefetch(now);
        self.log_prefetch(started, MailRunOutcome::Done, handled, skipped);
    }

    fn record_prefetch(&self, now: DateTime<Utc>) {
        if let Err(error) = self.store.record_run("prefetch", now) {
            tracing::warn!(error = kind(&error), "the mail-assist prefetch run could not be recorded");
        }
    }

    /// Reads the mail to the end, then writes what is missing. Only the model calls give way to a turn: a call to the
    /// mailbox dropped half way could leave a partial request in the Connector's input.
    async fn prefetch_mail(
        &self,
        id: &str,
        turns: &mut watch::Receiver<usize>,
    ) -> Result<Prefetched, MailAssistError> {
        let kinds = self.to_prefetch(id)?;
        if kinds.is_empty() {
            return Ok(Prefetched::Done);
        }
        let mail = match self.read(id).await {
            Ok(Some(mail)) => mail,
            Ok(None) => return Ok(Prefetched::Done),
            Err(error) => {
                kinds.iter().for_each(|row_kind| {
                    self.note_failure(id, *row_kind, &error, MailAssistOrigin::Prefetch)
                });
                return Err(error);
            }
        };
        // Each kind fails on its own: a summary that fails does not keep the verdict from being written.
        let mut failed = None;
        for row_kind in kinds {
            if *turns.borrow() > 0 {
                return Ok(Prefetched::Stopped);
            }
            let write = async {
                match row_kind {
                    MailAssistKind::Summary => {
                        self.write_summary(&mail, MailAssistOrigin::Prefetch).await.map(drop)
                    }
                    _ => self.write_verdict(&mail, MailAssistOrigin::Prefetch).await.map(drop),
                }
            };
            let Some(written) = until_turn(turns, write).await else { return Ok(Prefetched::Stopped) };
            if let Err(error) = written {
                if self.memory.refused()
                    || matches!(error, MailAssistError::Unavailable(MailAssistUnavailable::Model))
                {
                    return Err(error);
                }
                failed = Some(error);
            }
        }
        failed.map_or(Ok(Prefetched::Done), Err)
    }

    /// The kinds the prefetch writes for the mail: the summary and the verdict that are not stored and did not fail
    /// [`MAIL_ASSIST_TRIES`] times.
    fn to_prefetch(&self, mail_id: &str) -> Result<Vec<MailAssistKind>, MailAssistError> {
        let tries_left = |row_kind| -> Result<bool, MailAssistError> {
            Ok(self.store.failure(mail_id, row_kind)?.is_none_or(|f| f.tries < MAIL_ASSIST_TRIES))
        };
        let mut kinds = Vec::new();
        if self.store.find(mail_id, MailAssistKind::Summary)?.is_none()
            && tries_left(MailAssistKind::Summary)?
        {
            kinds.push(MailAssistKind::Summary);
        }
        if self.stored_verdict(mail_id)?.is_none() && tries_left(MailAssistKind::Verdict)? {
            kinds.push(MailAssistKind::Verdict);
        }
        Ok(kinds)
    }

    /// The ids of inbox mails, newest first, that have a summary or a verdict to write, at most `limit`.
    async fn inbox_mails_to_prefetch(&self, limit: usize) -> Result<Vec<String>, MailAssistError> {
        let (mut ids, mut after) = (Vec::new(), None::<String>);
        if limit == 0 {
            return Ok(ids);
        }
        loop {
            let page =
                self.mail.search("", after.as_deref()).await.map_err(|_| MailAssistUnavailable::Mailbox)?;
            for mail in page.messages {
                if !self.to_prefetch(&mail.id)?.is_empty() {
                    ids.push(mail.id);
                    if ids.len() >= limit {
                        return Ok(ids);
                    }
                }
            }
            match page.next {
                Some(next) if !page.capped => after = Some(next),
                _ => return Ok(ids),
            }
        }
    }
}

impl MailAssistService {
    /// The save of a draft. `only_new`: a draft the mail has already is not replaced (`DraftExists`), also when the user
    /// saved it a moment ago: the check and the write are one transaction.
    async fn store_draft(
        &self,
        mail_id: &str,
        body: &str,
        only_new: bool,
    ) -> Result<Option<MailDraft>, MailAssistError> {
        let Some(thread_id) = self.thread_id(mail_id).await? else { return Ok(None) };
        let cap = self.settings.get().mail_assist.draft.cap as usize;
        let now = self.clock.now();
        let saved = in_transaction(&*self.transactions, || {
            let existing = self.store.find(mail_id, MailAssistKind::Draft)?;
            if only_new && existing.is_some() {
                return Ok(Err(MailAssistError::DraftExists));
            }
            if existing.is_none() && self.store.count(MailAssistKind::Draft)? >= cap {
                return Ok(Err(MailAssistError::DraftsFull));
            }
            let entry = MailAssistEntry {
                mail_id: mail_id.into(),
                thread_id: thread_id.clone(),
                kind: MailAssistKind::Draft,
                body: body.into(),
                model: None,
                origin: Some(MailAssistOrigin::User),
                created_at: existing.map_or(now, |e| e.created_at),
                updated_at: now,
            };
            self.store.save(&entry)?;
            Ok(Ok(entry))
        })??;
        Ok(Some(MailDraft { kept_until: self.kept_until(&saved), body: saved.body }))
    }
}

#[async_trait]
impl MailAssist for MailAssistService {
    async fn stored(&self, mail_id: &str) -> Result<StoredAssist, MailAssistError> {
        let verdict = self.stored_verdict(mail_id)?;
        // Decision #31: a proposal is shown only beside a verdict that does not flag the mail.
        let proposal = match &verdict {
            Some(verdict) if !verdict.flags() => self.stored_proposal(mail_id)?,
            _ => None,
        };
        let summary = self.store.find(mail_id, MailAssistKind::Summary)?.map(|row| row.body);
        let failure_of = |row_kind, stored: bool| -> Result<_, MailAssistError> {
            Ok(if stored { None } else { self.store.failure(mail_id, row_kind)? })
        };
        Ok(StoredAssist {
            summary_failure: failure_of(MailAssistKind::Summary, summary.is_some())?,
            verdict_failure: failure_of(MailAssistKind::Verdict, verdict.is_some())?,
            summary,
            verdict,
            draft: self
                .store
                .find(mail_id, MailAssistKind::Draft)?
                .map(|row| MailDraft { kept_until: self.kept_until(&row), body: row.body }),
            proposal,
        })
    }

    async fn summary(&self, mail_id: &str) -> Result<Option<String>, MailAssistError> {
        if let Some(row) = self.store.find(mail_id, MailAssistKind::Summary)? {
            return Ok(Some(row.body));
        }
        self.switched_on()?;
        match self.read(mail_id).await? {
            Some(mail) => self.write_summary(&mail, MailAssistOrigin::User).await.map(Some),
            None => Ok(None),
        }
    }

    async fn verdict(&self, mail_id: &str) -> Result<Option<MailVerdict>, MailAssistError> {
        if let Some(stored) = self.stored_verdict(mail_id)? {
            return Ok(Some(stored));
        }
        self.switched_on()?;
        match self.read(mail_id).await? {
            Some(mail) => self.write_verdict(&mail, MailAssistOrigin::User).await.map(Some),
            None => Ok(None),
        }
    }

    /// The rule of the Run (decision #31): no proposal for a mail the verdict flags, and a mail without a stored verdict
    /// is checked first, also when a proposal is stored.
    async fn propose(&self, mail_id: &str) -> Result<Option<MailProposal>, MailAssistError> {
        let mut read = None;
        let verdict = match self.stored_verdict(mail_id)? {
            Some(verdict) => verdict,
            None => {
                self.switched_on()?;
                let Some(mail) = self.read(mail_id).await? else { return Ok(None) };
                let verdict = self.write_verdict(&mail, MailAssistOrigin::User).await?;
                read = Some(mail);
                verdict
            }
        };
        if verdict.flags() {
            return Err(MailAssistError::Flagged);
        }
        if let Some(stored) = self.stored_proposal(mail_id)? {
            return Ok(Some(stored));
        }
        self.switched_on()?;
        let mail = match read {
            Some(mail) => mail,
            None => match self.read(mail_id).await? {
                Some(mail) => mail,
                None => return Ok(None),
            },
        };
        let today = self.clock.now().with_timezone(&self.settings.get().place.zone).date_naive();
        let prompt = prompt_of(&mail, &self.settings, |text, room| {
            mail_triage_prompt(text, today, room, &*self.tokens)
        })?;
        let proposal =
            self.model.propose_mail_act(&prompt).await.map_err(|_| MailAssistUnavailable::Model)?;
        self.keep(&mail, MailAssistKind::Triage, proposal_body(&proposal), MailAssistOrigin::User).await?;
        Ok(Some(proposal))
    }

    async fn draft_revision(
        &self,
        mail_id: &str,
        current: Option<&str>,
        instruction: Option<&str>,
    ) -> Result<Option<String>, MailAssistError> {
        self.switched_on()?;
        let Some(mail) = self.read(mail_id).await? else { return Ok(None) };
        let prompt = prompt_of(&mail, &self.settings, |text, room| {
            mail_reply_prompt(text, current, instruction, room, &*self.tokens)
        })?;
        let reply = self.model.draft_mail_reply(&prompt).await.map_err(|_| MailAssistUnavailable::Model)?;
        Ok(Some(without_subject_line(&reply)))
    }

    async fn save_draft(&self, mail_id: &str, body: &str) -> Result<Option<MailDraft>, MailAssistError> {
        self.store_draft(mail_id, body, false).await
    }

    async fn create_draft(&self, mail_id: &str, body: &str) -> Result<Option<MailDraft>, MailAssistError> {
        self.store_draft(mail_id, body, true).await
    }

    async fn delete_draft_if(&self, mail_id: &str, body: &str) -> Result<(), StoreError> {
        self.store.delete_if_body(mail_id, MailAssistKind::Draft, body).map(drop)
    }

    async fn delete_draft(&self, mail_id: &str) -> Result<(), StoreError> {
        self.store.delete(mail_id, MailAssistKind::Draft).map(drop)
    }

    async fn drafts(&self, after: Option<&str>) -> Result<MailSearch, StoreError> {
        if self.mail.accounts().is_empty() {
            return Ok(MailSearch { messages: Vec::new(), next: None, capped: false });
        }
        let offset = after.and_then(|after| after.parse().ok()).unwrap_or(0);
        let rows = self.store.drafts(offset, DRAFT_PAGE + 1)?;
        let next = (rows.len() > DRAFT_PAGE).then(|| offset.saturating_add(DRAFT_PAGE).to_string());
        let mut messages = Vec::new();
        // shortcut: one Gmail read after another, up to 25 a page; read them at the same time if the folder is slow.
        // An account that did not answer is not asked again: each try can take half a minute.
        let mut silent = HashSet::new();
        for row in rows.into_iter().take(DRAFT_PAGE) {
            let account = account_of(&row.mail_id);
            let found = match silent.contains(account) {
                true => None,
                false => self.mail.message(&row.mail_id).await.unwrap_or_else(|_| {
                    if account != GMAIL {
                        silent.insert(account.to_string());
                    }
                    None
                }),
            };
            let snippet = row.body.split_whitespace().collect::<Vec<_>>().join(" ");
            messages.push(match found {
                Some(mail) => MailSummary {
                    id: row.mail_id,
                    thread_id: mail.thread_id,
                    from: mail.from,
                    subject: mail.subject,
                    date: mail.date,
                    snippet,
                },
                // Gmail answers a deleted mail as it answers a failed read, so the two are not told apart.
                None => MailSummary {
                    subject: not_returned(&row.mail_id),
                    id: row.mail_id,
                    thread_id: String::new(),
                    from: String::new(),
                    date: String::new(),
                    snippet,
                },
            });
        }
        Ok(MailSearch { messages, next, capped: false })
    }

    async fn discuss(&self, mail_id: &str) -> Result<Option<SessionId>, MailAssistError> {
        let Some(mail) = self.read(mail_id).await? else { return Ok(None) };
        let draft = self.store.find(mail_id, MailAssistKind::Draft)?.map(|row| row.body);
        let account = account_of(mail_id);
        let now = self.clock.now();
        let opening = AssistantMessage {
            id: MessageId::mint(),
            authored_at: now,
            text: discuss_opening(account),
            answers: Vec::new(),
            recalled: Vec::new(),
        };
        // The Lookup a chat turn would store for the same mail, so the Session holds Connector content.
        let exchange = ToolExchange {
            call: ToolCall {
                id: format!("call_{}", opening.id),
                name: format!("{account}{DISCUSSED_MAIL}"),
                arguments: json!({ "id": mail_id }).to_string(),
            },
            result: discussed_mail(
                &mail_text(&mail),
                draft.as_deref(),
                self.settings.get().budget.connector_result,
                &*self.tokens,
            ),
            connector_content: true,
            links: Vec::new(),
        };
        let session = Session::new(SessionId::mint(), now, None);
        self.sessions.open_with_exchange(&session, &opening, &exchange)?;
        tracing::debug!(session = %session.id, draft = draft.is_some(), "opened a session on a mail");
        Ok(Some(session.id))
    }
}
