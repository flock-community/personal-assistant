use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Duration, Timelike, Utc};
use pa_domain::calendar::CalendarEvent;
use pa_domain::mail::MailAssistKind;
use pa_domain::model::RoundId;
use pa_domain::round::{
    BriefReply, Gate, MAX_EVENTS, MAX_MAILS, MAX_TASKS, NOTE_TASKS_WATERMARK, NoteTask, Round, RoundBrief,
    RoundInput, RoundMail, RoundOutcome, RoundPrompt, Skip, VAULT_WATERMARK, capped_brief, changed_notes,
    gate, is_due, is_quiet, round_prompt,
};
use pa_domain::vault::VaultNote;
use tokio::sync::{Mutex, watch};

use crate::port::inbound::{Mail, RoundRun, RoundStatus, Rounds};
use crate::port::outbound::{
    BriefStore, Calendar, Clock, MailAssistStore, ModelGateway, NoteTaskSource, RoundStore,
    SessionRepository, StoreError, Transactions, in_transaction,
};
use crate::service::background::until_turn;
use crate::service::{MailService, MemoryWatch, Ports, ReplyService, VaultService, kind};
use crate::settings::{LiveSettings, RoundSettings};

/// How many recently changed notes a Round looks through.
const RECENT_NOTES: usize = 50;
/// How many Rounds and Latest developments are kept.
const ROUNDS_KEPT: usize = 200;
const BRIEFS_KEPT: usize = 20;
/// The fixed query of the mail source: the inbox, newest first.
const INBOX: &str = "in:inbox";
/// How far ahead the calendar source reads.
const CALENDAR_HOURS: i64 = 24;

/// What a Round read before it asked the model.
#[derive(Default)]
struct Read {
    notes: Vec<VaultNote>,
    tasks: Vec<NoteTask>,
    events: Vec<CalendarEvent>,
    mails: Vec<RoundMail>,
}

/// Rounds (ADR 0040): a background pass, outside any Session, over the user's notes, Tasks, calendar and, when
/// switched on, inbox, which keeps the Latest developments up to date. It never offers the model a tool, so it never
/// asks for an Approval and never acts.
pub struct RoundService {
    vault: Arc<VaultService>,
    tasks: Arc<dyn NoteTaskSource>,
    mail: Arc<MailService>,
    replies: Arc<ReplyService>,
    model: Arc<dyn ModelGateway>,
    rounds: Arc<dyn RoundStore>,
    briefs: Arc<dyn BriefStore>,
    calendar: Arc<dyn Calendar>,
    mail_assist: Arc<dyn MailAssistStore>,
    sessions: Arc<dyn SessionRepository>,
    transactions: Arc<dyn Transactions>,
    clock: Arc<dyn Clock>,
    settings: LiveSettings,
    memory: Arc<MemoryWatch>,
    turns: watch::Receiver<usize>,
    running: Mutex<()>,
}

impl RoundService {
    pub fn new(
        ports: &Ports,
        vault: Arc<VaultService>,
        tasks: Arc<dyn NoteTaskSource>,
        mail: Arc<MailService>,
        replies: Arc<ReplyService>,
        settings: LiveSettings,
        memory: Arc<MemoryWatch>,
    ) -> Self {
        Self {
            vault,
            tasks,
            mail,
            turns: replies.turns(),
            replies,
            model: ports.model.clone(),
            rounds: ports.rounds.clone(),
            briefs: ports.briefs.clone(),
            calendar: ports.calendar.clone(),
            mail_assist: ports.mail_assist.clone(),
            sessions: ports.sessions.clone(),
            transactions: ports.transactions.clone(),
            clock: ports.clock.clone(),
            settings,
            memory,
            running: Mutex::new(()),
        }
    }

    /// Waits for the Round under way and keeps the next from starting while the guard lives: a Round that read
    /// today's focus or a mail summary before Erase Everything writes no Latest developments after it (ADR 0041).
    pub async fn hold(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.running.lock().await
    }

    /// One wake of the background task: a Round, when the gate lets one start.
    pub async fn wake(&self) {
        match self.round(false).await {
            Ok(RoundRun::Ran(round)) => tracing::info!(
                outcome = round.outcome.name(),
                notes = round.notes,
                tasks = round.tasks,
                events = round.events,
                mails = round.mails,
                "a round ran"
            ),
            Ok(RoundRun::Skipped(skip)) => tracing::debug!(reason = skip.name(), "no round"),
            Err(error) => tracing::warn!(error = kind(&error), "the round failed"),
        }
    }

    fn is_quiet(&self, settings: &RoundSettings, now: DateTime<Utc>) -> bool {
        let hour = now.with_timezone(&self.settings.get().place.zone).hour();
        is_quiet(hour, settings.quiet_start, settings.quiet_end)
    }

    fn next_due(&self, settings: &RoundSettings) -> Result<Option<DateTime<Utc>>, StoreError> {
        Ok(self
            .rounds
            .last_counted()?
            .map(|last| last.started_at + Duration::minutes(i64::from(settings.interval_minutes))))
    }

    fn is_idle(&self, settings: &RoundSettings, now: DateTime<Utc>) -> Result<bool, StoreError> {
        let idle = Duration::minutes(i64::from(settings.idle_minutes));
        Ok(self.sessions.last_user_message_at()?.is_none_or(|at| now - at >= idle))
    }

    fn turn_running(&self) -> bool {
        *self.turns.borrow() > 0
    }

    fn reads_vault(&self, settings: &RoundSettings) -> bool {
        settings.sources.vault && self.vault.in_use().is_some()
    }

    fn reads_tasks(&self, settings: &RoundSettings) -> bool {
        settings.sources.note_tasks && self.tasks.available()
    }

    fn reads_calendar(&self, settings: &RoundSettings) -> bool {
        settings.sources.calendar && self.calendar.enabled()
    }

    fn reads_mail(&self, settings: &RoundSettings) -> bool {
        settings.sources.mail && self.mail.configured()
    }

    async fn round(&self, manual: bool) -> Result<RoundRun, StoreError> {
        let Ok(_running) = self.running.try_lock() else { return Ok(RoundRun::Skipped(Skip::Running)) };
        let settings = self.settings.get().rounds;
        let now = self.clock.now();
        let last = self.rounds.last_counted()?;
        let checked = Gate {
            manual,
            enabled: settings.enabled,
            quiet: self.is_quiet(&settings, now),
            turns: *self.turns.borrow(),
            idle: self.is_idle(&settings, now)?,
            memory_refused: self.memory.refused(),
            due: is_due(last.map(|r| r.started_at), now, settings.interval_minutes),
            source: self.reads_vault(&settings)
                || self.reads_tasks(&settings)
                || self.reads_calendar(&settings)
                || self.reads_mail(&settings),
        };
        if let Some(skip) = gate(&checked) {
            return Ok(RoundRun::Skipped(skip));
        }
        self.run_round(&settings, now).await.map(RoundRun::Ran)
    }

    /// What each source holds now, or None when a turn started in between. A source that cannot be read adds
    /// nothing. Mail goes no further than the headers, the snippet and a stored summary.
    async fn read(&self, settings: &RoundSettings, now: DateTime<Utc>) -> Result<Option<Read>, StoreError> {
        let since = now - Duration::hours(i64::from(settings.lookback_hours));
        let mut read = Read::default();
        if self.reads_vault(settings)
            && let (Some(vault), Some(recent)) = (self.vault.in_use(), self.vault.recent(RECENT_NOTES))
        {
            read.notes = changed_notes(&recent, since, &vault.writable_folder).into_iter().cloned().collect();
        }
        if self.turn_running() {
            return Ok(None);
        }
        if self.reads_tasks(settings) {
            read.tasks = self.tasks.changed_since(since, MAX_TASKS).await;
        }
        if self.turn_running() {
            return Ok(None);
        }
        if self.reads_calendar(settings) {
            let until = now + Duration::hours(CALENDAR_HOURS);
            read.events = self.calendar.between(now, now, until).await.unwrap_or_default();
            read.events.truncate(MAX_EVENTS);
        }
        if self.turn_running() {
            return Ok(None);
        }
        if self.reads_mail(settings) {
            read.mails = self.inbox().await?;
        }
        if self.turn_running() {
            return Ok(None);
        }
        Ok(Some(read))
    }

    async fn inbox(&self) -> Result<Vec<RoundMail>, StoreError> {
        let found = match self.mail.search(INBOX, None).await {
            Ok(found) => found.messages,
            Err(_) => {
                tracing::warn!("the round could not read the inbox");
                return Ok(Vec::new());
            }
        };
        let mut mails = Vec::new();
        for mail in found.into_iter().take(MAX_MAILS) {
            let summary = self.mail_assist.find(&mail.id, MailAssistKind::Summary)?.map(|row| row.body);
            mails.push(RoundMail {
                gist: summary.unwrap_or(mail.snippet),
                id: mail.id,
                from: mail.from,
                subject: mail.subject,
                date: mail.date,
            });
        }
        Ok(mails)
    }

    async fn run_round(
        &self,
        settings: &RoundSettings,
        started_at: DateTime<Utc>,
    ) -> Result<Round, StoreError> {
        let mut round = Round {
            id: RoundId::mint(),
            started_at,
            ended_at: started_at,
            outcome: RoundOutcome::Unchanged,
            notes: 0,
            tasks: 0,
            events: 0,
            mails: 0,
            model: None,
        };
        let Some(read) = self.read(settings, started_at).await? else {
            return self.end(round, RoundOutcome::Yielded);
        };
        round.notes = read.notes.len();
        round.tasks = read.tasks.len();
        round.events = read.events.len();
        round.mails = read.mails.len();
        let focus = self.replies.todays_focus()?;
        let place = self.settings.get().place;
        let input = RoundInput {
            now: started_at,
            place: &place,
            focus: focus.as_deref(),
            notes: &read.notes,
            notes_mark: self.rounds.watermark(VAULT_WATERMARK)?,
            tasks: &read.tasks,
            tasks_mark: self.rounds.watermark(NOTE_TASKS_WATERMARK)?,
            events: &read.events,
            mails: &read.mails,
        };
        let fingerprint = input.fingerprint();
        let same = self
            .briefs
            .latest_brief()?
            .is_some_and(|brief| brief.fingerprint == fingerprint && brief.is_current(started_at, &place));
        if input.is_empty() || same {
            return self.end(round, RoundOutcome::Unchanged);
        }
        let prompt = round_prompt(&input);
        let reply = match self.ask(&prompt, settings).await {
            Asked::Replied(reply) => reply,
            Asked::Yielded => return self.end(round, RoundOutcome::Yielded),
            Asked::Expired => return self.end(round, RoundOutcome::Expired),
            Asked::Failed => return self.end(round, RoundOutcome::Failed),
        };
        round.model = self.model.models().await.ok().and_then(|served| served.current);
        round.ended_at = self.clock.now();
        let Some(text) = capped_brief(&reply) else { return self.end(round, RoundOutcome::Nothing) };
        round.outcome = RoundOutcome::Briefed;
        let brief = RoundBrief {
            round_id: round.id,
            written_at: round.ended_at,
            text,
            fingerprint,
            from_mail: !read.mails.is_empty(),
            model: round.model.clone(),
        };
        let notes_mark = read.notes.iter().map(|n| n.modified).max();
        let tasks_mark = read.tasks.iter().map(|t| t.changed).max();
        in_transaction(&*self.transactions, || {
            self.briefs.save_brief(&brief, BRIEFS_KEPT)?;
            if let Some(mark) = notes_mark {
                self.rounds.set_watermark(VAULT_WATERMARK, mark)?;
            }
            if let Some(mark) = tasks_mark {
                self.rounds.set_watermark(NOTE_TASKS_WATERMARK, mark)?;
            }
            self.rounds.record(&round, ROUNDS_KEPT)
        })?;
        Ok(round)
    }

    /// Records a Round that kept nothing and moved no Watermark.
    fn end(&self, mut round: Round, outcome: RoundOutcome) -> Result<Round, StoreError> {
        round.outcome = outcome;
        round.ended_at = self.clock.now();
        self.rounds.record(&round, ROUNDS_KEPT)?;
        Ok(round)
    }

    /// Asks the model, until a turn starts or the time is up. A dropped call stores nothing.
    async fn ask(&self, prompt: &RoundPrompt, settings: &RoundSettings) -> Asked {
        let mut turns = self.turns.clone();
        if *turns.borrow() > 0 {
            return Asked::Yielded;
        }
        let limit = std::time::Duration::from_secs(u64::from(settings.max_round_seconds.max(1)));
        match tokio::time::timeout(limit, until_turn(&mut turns, self.model.summarize_round(prompt))).await {
            Err(_) => Asked::Expired,
            Ok(None) => Asked::Yielded,
            Ok(Some(Ok(reply))) => Asked::Replied(reply),
            Ok(Some(Err(error))) => {
                tracing::warn!(error = kind(&error), "the round's model call failed");
                Asked::Failed
            }
        }
    }
}

enum Asked {
    Replied(BriefReply),
    Yielded,
    Expired,
    Failed,
}

#[async_trait]
impl Rounds for RoundService {
    async fn status(&self) -> Result<RoundStatus, StoreError> {
        let settings = self.settings.get().rounds;
        let now = self.clock.now();
        let brief = self.briefs.latest_brief()?;
        Ok(RoundStatus {
            enabled: settings.enabled,
            last: self.rounds.latest(1)?.into_iter().next(),
            next_due_at: if settings.enabled { self.next_due(&settings)?.or(Some(now)) } else { None },
            quiet: self.is_quiet(&settings, now),
            brief_current: brief.as_ref().is_some_and(|b| b.is_current(now, &self.settings.get().place)),
            brief,
        })
    }

    async fn run(&self) -> Result<RoundRun, StoreError> {
        self.round(true).await
    }
}
