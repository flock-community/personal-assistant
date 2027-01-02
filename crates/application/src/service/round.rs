use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Duration, Timelike, Utc};
use pa_domain::calendar::CalendarEvent;
use pa_domain::connector::{PendingApproval, ToolCall, ToolExchange, wrap_connector_content};
use pa_domain::context::Context;
use pa_domain::mail::MailAssistKind;
use pa_domain::model::{
    AssistantMessage, Message, MessageId, RoundId, ScheduledTaskId, Session, SessionId, UserMessage,
};
use pa_domain::round::{
    BriefReply, CATCH_UP_IDLE_MINUTES, GMAIL, Gate, MAX_ATTEMPTS, MAX_EVENTS, MAX_MAILS, MAX_TASKS,
    MISSED_AFTER_MINUTES, NOTE_TASKS_WATERMARK, NoteTask, OFF_THE_LIST, Round, RoundBrief, RoundInput,
    RoundMail, RoundOutcome, RoundPrompt, ScheduledTask, Skip, TaskFailure, TaskRun, Trigger,
    VAULT_WATERMARK, act_prompt, capped_brief, changed_notes, first_after, gate, is_due, is_quiet,
    mail_content, merged_line, next_after, on_clock, round_prompt, task_prompt, told_by,
};
use pa_domain::vault::VaultNote;
use serde_json::json;
use tokio::sync::{Mutex, watch};

use crate::port::inbound::{
    Mail, NewScheduledTask, RoundRun, RoundStatus, Rounds, TaskChange, TaskChanged, TaskSchedule, TaskStatus,
};
use crate::port::outbound::{
    ApprovalStore, BriefStore, Calendar, Clock, MailAssistStore, ModelGateway, NoteTaskSource, RoundStore,
    SessionRepository, StoreError, Transactions, in_transaction,
};
use crate::service::background::until_turn;
use crate::service::task_acts::{TaskWorker, WorkError, Worked, merge_conflicts};
use crate::service::{MailService, MemoryWatch, Ports, ReplyService, VaultService, kind};
use crate::settings::{LiveSettings, RoundSettings, RoundSources};

/// How many recently changed notes a Round looks through.
const RECENT_NOTES: usize = 50;
/// How many Rounds and Latest developments are kept.
const ROUNDS_KEPT: usize = 200;
const BRIEFS_KEPT: usize = 20;
/// How many runs of the user's Scheduled Tasks are kept, of all tasks together.
const TASK_RUNS_KEPT: usize = 200;
/// A stretch of time in which no wake ran.
type Gap = (DateTime<Utc>, DateTime<Utc>);
/// The fixed query of the mail source: the inbox, newest first.
const INBOX: &str = "in:inbox";
/// The Message of a run whose model asked for changes and wrote nothing.
const ASKS_BELOW: &str = "I need your approval below.";
/// How far ahead the calendar source reads.
const CALENDAR_HOURS: i64 = 24;

/// What a Round read before it asked the model.
#[derive(Default)]
pub(super) struct Read {
    pub notes: Vec<VaultNote>,
    pub tasks: Vec<NoteTask>,
    pub events: Vec<CalendarEvent>,
    pub mails: Vec<RoundMail>,
}

/// The scheduler (ADR 0080). Its built-in task is the Round (ADR 0040): a background pass, outside any Session, over
/// the user's notes, Tasks, calendar and, when switched on, inbox, which keeps the Latest developments up to date. The
/// user's own Scheduled Tasks run under the same gate and give way to a turn the same way; each posts a Message in a
/// new Session. A task acts only when its scope says so (ADR 0104): it merges the sync conflicts in which no line is
/// lost, and its model may ask for changes, which wait for the user's Approval in that Session.
pub struct RoundService {
    vault: Arc<VaultService>,
    tasks: Arc<dyn NoteTaskSource>,
    mail: Arc<MailService>,
    replies: Arc<ReplyService>,
    model: Arc<dyn ModelGateway>,
    worker: TaskWorker,
    approvals: Arc<dyn ApprovalStore>,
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
    /// When the last wake ended, and the times in the latest gap between wakes, as while the laptop slept: a run due
    /// in that gap was missed.
    wakes: std::sync::Mutex<(Option<DateTime<Utc>>, Option<Gap>)>,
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
        let (outbound, task_list) = replies.acts();
        Self {
            worker: TaskWorker {
                model: ports.model.clone(),
                outbound,
                tasks: task_list,
                replies: replies.clone(),
                approvals: ports.approvals.clone(),
            },
            approvals: ports.approvals.clone(),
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
            wakes: std::sync::Mutex::new((None, None)),
        }
    }

    /// Waits for the Round under way and keeps the next from starting while the guard lives: a Round that read
    /// today's focus or a mail summary before Erase Everything writes no Latest developments after it (ADR 0041).
    pub async fn hold(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.running.lock().await
    }

    /// The hold, or None while a Round or a Scheduled Task runs. The chief of staff sweeps under it (ADR 0102), so one
    /// background pass asks the model at a time and Erase Everything waits for it too.
    pub(super) fn try_hold(&self) -> Option<tokio::sync::MutexGuard<'_, ()>> {
        self.running.try_lock().ok()
    }

    /// One wake of the background task: a Round, then each Scheduled Task, when the gate lets one start.
    pub async fn wake(&self) {
        let missed = {
            let mut wakes = self.wakes.lock().expect("the wakes lock is never poisoned");
            let late = self.clock.now() - Duration::minutes(MISSED_AFTER_MINUTES);
            let ended = wakes.0.unwrap_or(DateTime::<Utc>::MIN_UTC);
            if late > ended {
                wakes.1 = Some((ended, late));
            }
            wakes.1
        };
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
        let tasks = self.scheduled_tasks().unwrap_or_else(|error| {
            tracing::warn!(error = kind(&error), "the scheduled tasks could not be read");
            Vec::new()
        });
        for task in tasks {
            match self.task(task.id, false, missed).await {
                Ok(Some(Ok(run))) => tracing::info!(outcome = run.outcome.name(), "a scheduled task ran"),
                Ok(Some(Err(skip))) => tracing::debug!(reason = skip.name(), "no scheduled task"),
                Ok(None) => {}
                Err(error) => tracing::warn!(error = kind(&error), "the scheduled task failed"),
            }
        }
        self.wakes.lock().expect("the wakes lock is never poisoned").0 = Some(self.clock.now());
    }

    /// When a task on `schedule` is due first, as [`first_after`] says, and not before a brief for a developments
    /// trigger. None for a one-off whose time has passed.
    fn first_time(&self, schedule: &TaskSchedule) -> Option<Option<DateTime<Utc>>> {
        let now = self.clock.now();
        let zone = self.settings.get().place.zone;
        let at = schedule.at.and_then(|at| on_clock(at, zone));
        match schedule.trigger {
            Trigger::Once if at.is_none_or(|at| at < now) => None,
            Trigger::Developments => Some(None),
            _ => Some(first_after(&schedule.trigger, at, now, zone)),
        }
    }

    pub(super) fn is_quiet(&self, settings: &RoundSettings, now: DateTime<Utc>) -> bool {
        let hour = now.with_timezone(&self.settings.get().place.zone).hour();
        is_quiet(hour, settings.quiet_start, settings.quiet_end)
    }

    fn next_due(&self, settings: &RoundSettings) -> Result<Option<DateTime<Utc>>, StoreError> {
        Ok(self
            .rounds
            .last_counted()?
            .map(|last| last.started_at + Duration::minutes(i64::from(settings.interval_minutes))))
    }

    pub(super) fn is_idle(&self, settings: &RoundSettings, now: DateTime<Utc>) -> Result<bool, StoreError> {
        self.idle_for(i64::from(settings.idle_minutes), now)
    }

    fn idle_for(&self, minutes: i64, now: DateTime<Utc>) -> Result<bool, StoreError> {
        Ok(self.sessions.last_user_message_at()?.is_none_or(|at| now - at >= Duration::minutes(minutes)))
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

    /// Rounds run while Latest developments is on, and also while it is off for a task the user switched on that waits
    /// for new Latest developments: only a Round gives it any.
    fn rounds_run(&self, settings: &RoundSettings) -> Result<bool, StoreError> {
        Ok(settings.enabled
            && (settings.developments
                || self
                    .rounds
                    .scheduled_tasks()?
                    .iter()
                    .any(|task| task.enabled && task.trigger == Trigger::Developments)))
    }

    async fn round(&self, manual: bool) -> Result<RoundRun, StoreError> {
        let Ok(_running) = self.running.try_lock() else { return Ok(RoundRun::Skipped(Skip::Running)) };
        let settings = self.settings.get().rounds;
        let now = self.clock.now();
        let last = self.rounds.last_counted()?;
        let checked = Gate {
            manual,
            enabled: self.rounds_run(&settings)?,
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
    pub(super) async fn read(
        &self,
        settings: &RoundSettings,
        now: DateTime<Utc>,
    ) -> Result<Option<Read>, StoreError> {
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
            read.mails = self.inbox(INBOX).await?;
        }
        if self.turn_running() {
            return Ok(None);
        }
        Ok(Some(read))
    }

    async fn inbox(&self, query: &str) -> Result<Vec<RoundMail>, StoreError> {
        let found = match self.mail.search(query, None).await {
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
            for mut task in self.rounds.scheduled_tasks()? {
                if task.trigger == Trigger::Developments && task.enabled {
                    task.next_at = Some(round.ended_at);
                    self.rounds.save_task(&task)?;
                }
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

    /// The stored tasks, with the built-in "One thing off the list" stored first when it is missing, as after Erase
    /// Everything.
    fn scheduled_tasks(&self) -> Result<Vec<ScheduledTask>, StoreError> {
        let mut tasks = self.rounds.scheduled_tasks()?;
        if !tasks.iter().any(|task| task.id == OFF_THE_LIST) {
            let built_in = ScheduledTask::off_the_list(self.clock.now());
            self.rounds.save_task(&built_in)?;
            tasks.push(built_in);
        }
        tasks.sort_by_key(|task| task.id != OFF_THE_LIST);
        Ok(tasks)
    }

    /// One Scheduled Task, read again under the lock: a run now and a wake never run it twice, and a deleted task does
    /// not come back. None when there is no such task.
    async fn task(
        &self,
        id: ScheduledTaskId,
        manual: bool,
        missed: Option<Gap>,
    ) -> Result<Option<Result<TaskRun, Skip>>, StoreError> {
        let Ok(_running) = self.running.try_lock() else { return Ok(Some(Err(Skip::Running))) };
        let Some(mut task) = self.scheduled_tasks()?.into_iter().find(|t| t.id == id) else {
            return Ok(None);
        };
        let settings = self.settings.get().rounds;
        let now = self.clock.now();
        let (due, missed) = task.due(now, missed);
        let wait = if task.wait_for_idle { i64::from(settings.idle_minutes) } else { 0 };
        let wait = if missed { wait.max(CATCH_UP_IDLE_MINUTES) } else { wait };
        let checked = Gate {
            manual,
            enabled: settings.enabled && task.enabled,
            quiet: self.is_quiet(&settings, now),
            turns: *self.turns.borrow(),
            idle: self.idle_for(wait, now)?,
            memory_refused: self.memory.refused(),
            due,
            source: !matches!(task.trigger, Trigger::Mail(_)) || self.mail.configured(),
        };
        if let Some(skip) = gate(&checked) {
            return Ok(Some(Err(skip)));
        }
        self.run_task(&mut task, &settings, now, manual).await.map(|run| Some(Ok(run)))
    }

    /// A run reads what a Round reads, all local sources on, and Gmail only when the task's scope holds it. A mail
    /// trigger asks for its query and goes on only with mail newer than the last it saw.
    async fn run_task(
        &self,
        task: &mut ScheduledTask,
        settings: &RoundSettings,
        started_at: DateTime<Utc>,
        manual: bool,
    ) -> Result<TaskRun, StoreError> {
        let run = TaskRun {
            id: RoundId::mint(),
            task_id: task.id,
            started_at,
            ended_at: started_at,
            outcome: RoundOutcome::Unchanged,
            failure: None,
            session_id: None,
            model: None,
        };
        let local = RoundSettings {
            sources: RoundSources { vault: true, note_tasks: true, calendar: true, mail: false },
            ..*settings
        };
        let Some(mut read) = self.read(&local, started_at).await? else {
            return self.finish(task, run, RoundOutcome::Yielded, manual, None);
        };
        let query = match &task.trigger {
            Trigger::Mail(query) => Some(query.clone()),
            _ => task.reads_mail().then(|| INBOX.to_string()),
        };
        if let Some(query) = &query
            && self.mail.configured()
        {
            read.mails = self.inbox(query).await?;
            if self.turn_running() {
                return self.finish(task, run, RoundOutcome::Yielded, manual, None);
            }
        }
        let mut mark = task.mark.clone();
        if matches!(task.trigger, Trigger::Mail(_)) {
            // The mark holds the ids of the mails the last look found, one a line, so a seen mail that left the
            // results, as one the user archived, hides no newer one. The first look only remembers.
            let found: Vec<String> = read.mails.iter().map(|mail| mail.id.clone()).collect();
            match &mark {
                Some(seen) => read.mails.retain(|mail| !seen.lines().any(|id| id == mail.id)),
                None => read.mails.clear(),
            }
            if !found.is_empty() {
                mark = Some(found.join("\n"));
            }
            if read.mails.is_empty() {
                task.mark = mark;
                return self.finish(task, run, RoundOutcome::Unchanged, manual, None);
            }
        }
        let place = self.settings.get().place;
        let brief = match task.trigger {
            Trigger::Developments => self.briefs.latest_brief()?.filter(|b| b.is_current(started_at, &place)),
            _ => None,
        };
        let focus = self.replies.todays_focus()?;
        let input = RoundInput {
            now: started_at,
            place: &place,
            focus: focus.as_deref(),
            notes: &read.notes,
            notes_mark: Some(started_at),
            tasks: &read.tasks,
            tasks_mark: Some(started_at),
            events: &read.events,
            mails: &read.mails,
        };
        let merged = if task.merges() {
            merge_conflicts(&self.vault, &self.worker.outbound, task.id).await?
        } else {
            Vec::new()
        };
        let merged = merged_line(&merged);
        let prompt = task_prompt(task, &input, brief.as_ref().map(|b| b.text.as_str()));
        let session_id = SessionId::mint();
        let (told, asked, looked) = if task.asks() {
            let prompt = act_prompt(prompt, merged.as_deref());
            match self.work(&prompt, settings, &session_id).await? {
                Asked::Replied(worked) => (told_by(worked.text), worked.asked, worked.read),
                unanswered => return self.unanswered(task, run, &unanswered, manual, merged),
            }
        } else {
            match self.ask(&prompt, settings).await {
                Asked::Replied(reply) => (capped_brief(&reply), Vec::new(), None),
                unanswered => return self.unanswered(task, run, &unanswered, manual, merged),
            }
        };
        task.mark = mark;
        let model = self.model.models().await.ok().and_then(|served| served.current);
        let run = TaskRun { model, ..run };
        let told = told.or_else(|| (!asked.is_empty()).then(|| ASKS_BELOW.to_string()));
        let text: Vec<String> = merged.into_iter().chain(told).collect();
        if text.is_empty() {
            return self.finish(task, run, RoundOutcome::Nothing, manual, None);
        }
        let connector = match (&query, &brief) {
            (Some(query), _) if !read.mails.is_empty() => Some(searched(query, mail_content(&read.mails))),
            (_, Some(brief)) if brief.from_mail => {
                Some(searched(INBOX, wrap_connector_content(GMAIL, "search_messages", &brief.text)))
            }
            _ => looked,
        };
        let post = Post { session_id, text: text.join("\n\n"), connector, asked };
        self.finish(task, run, RoundOutcome::Briefed, manual, Some(post))
    }

    /// Ends a run whose model call gave no answer. What the run merged before is done, so the user is told of it.
    fn unanswered<T>(
        &self,
        task: &mut ScheduledTask,
        run: TaskRun,
        asked: &Asked<T>,
        manual: bool,
        merged: Option<String>,
    ) -> Result<TaskRun, StoreError> {
        let (outcome, failure) = match asked {
            Asked::Yielded => (RoundOutcome::Yielded, None),
            Asked::Expired => (RoundOutcome::Expired, None),
            Asked::Replied(_) | Asked::Failed => (RoundOutcome::Failed, Some(TaskFailure::Model)),
        };
        let post = merged.map(|text| Post {
            session_id: SessionId::mint(),
            text,
            connector: None,
            asked: Vec::new(),
        });
        self.finish(task, TaskRun { failure, ..run }, outcome, manual, post)
    }

    /// Lets the model of a task that may ask work with its tools, until a turn starts. A dropped run stores no request.
    async fn work(
        &self,
        prompt: &RoundPrompt,
        settings: &RoundSettings,
        session_id: &SessionId,
    ) -> Result<Asked<Worked>, StoreError> {
        let context = Context {
            system: prompt.instruction.clone(),
            messages: vec![Message::User(UserMessage::new(
                MessageId::mint(),
                self.clock.now(),
                prompt.input.as_str(),
            ))],
            ..Context::default()
        };
        let mut turns = self.turns.clone();
        if *turns.borrow() > 0 {
            return Ok(Asked::Yielded);
        }
        let worked = self.worker.work(&context, session_id, time_limit(settings));
        Ok(match until_turn(&mut turns, worked).await {
            None => Asked::Yielded,
            Some(Ok(None)) => Asked::Expired,
            Some(Ok(Some(worked))) => Asked::Replied(worked),
            Some(Err(WorkError::Store(error))) => return Err(error),
            Some(Err(WorkError::Model(error))) => {
                tracing::warn!(error = kind(&error), "the model call of a scheduled task failed");
                Asked::Failed
            }
        })
    }

    /// Stores the run and the task's new state, and the Message it wrote in a new Session, in one transaction. A
    /// scheduled run moves the task on to its next time; one a turn interrupted stays due, up to [`MAX_ATTEMPTS`]
    /// times in a row, and then fails. A run now leaves the schedule as it is.
    fn finish(
        &self,
        task: &mut ScheduledTask,
        mut run: TaskRun,
        outcome: RoundOutcome,
        manual: bool,
        post: Option<Post>,
    ) -> Result<TaskRun, StoreError> {
        run.ended_at = self.clock.now();
        run.outcome = outcome;
        if !manual {
            task.attempts = if outcome == RoundOutcome::Yielded { task.attempts + 1 } else { 0 };
            if task.attempts >= MAX_ATTEMPTS {
                run.outcome = RoundOutcome::Failed;
                run.failure = Some(TaskFailure::GaveWay);
                task.attempts = 0;
            }
            if task.attempts == 0 {
                let zone = self.settings.get().place.zone;
                task.next_at = task.next_at.and_then(|at| next_after(&task.trigger, at, run.ended_at, zone));
            }
        }
        run.session_id = post.as_ref().map(|post| post.session_id.clone());
        // A mail trigger that found no new mail keeps no run: its polls would push out the runs of every other task.
        let poll = matches!(task.trigger, Trigger::Mail(_)) && run.outcome == RoundOutcome::Unchanged;
        in_transaction(&*self.transactions, || {
            if let Some(post) = post {
                self.post(task, post, run.ended_at)?;
            }
            self.rounds.save_task(task)?;
            if poll { Ok(()) } else { self.rounds.record_task_run(&run, TASK_RUNS_KEPT) }
        })?;
        Ok(run)
    }

    /// Opens a Session named after the task with the run's Message. What the run read from a Connector is stored as
    /// one exchange on that Message, as a mail attached with Discuss in chat is (ADR 0058), so a turn in the Session
    /// reads it as Connector content and is tainted (ADR 0048). No Extraction is recorded. The changes the run asked for
    /// wait in the Session.
    fn post(&self, task: &ScheduledTask, post: Post, at: DateTime<Utc>) -> Result<(), StoreError> {
        let Post { session_id: id, text, connector, asked } = post;
        let session = Session::new(id.clone(), at, None);
        let message = AssistantMessage {
            id: MessageId::mint(),
            authored_at: at,
            text,
            answers: Vec::new(),
            recalled: Vec::new(),
        };
        match connector {
            Some(mut exchange) => {
                exchange.call.id = format!("call_{}", message.id);
                self.sessions.open_with_exchange(&session, &message, &exchange)?;
            }
            None => {
                self.sessions.open(&session)?;
                self.sessions.append(&id, &[Message::Assistant(message)])?;
            }
        }
        for request in &asked {
            self.approvals.save(request)?;
        }
        let title = task.title();
        self.sessions.update(&id, &mut |session| session.title = Some(title.clone()))?;
        Ok(())
    }

    /// Asks the model, until a turn starts or the time is up. A dropped call stores nothing.
    async fn ask(&self, prompt: &RoundPrompt, settings: &RoundSettings) -> Asked<BriefReply> {
        let mut turns = self.turns.clone();
        if *turns.borrow() > 0 {
            return Asked::Yielded;
        }
        match tokio::time::timeout(
            time_limit(settings),
            until_turn(&mut turns, self.model.summarize_round(prompt)),
        )
        .await
        {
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

/// A task that reads mail on a trigger needs Gmail in its scope: the trigger puts it there.
fn with_mail(trigger: &Trigger, mut scope: Vec<String>) -> Vec<String> {
    if matches!(trigger, Trigger::Mail(_)) && !scope.iter().any(|c| c == GMAIL) {
        scope.push(GMAIL.into());
    }
    scope
}

/// How long one model call of a run may take.
fn time_limit(settings: &RoundSettings) -> std::time::Duration {
    std::time::Duration::from_secs(u64::from(settings.max_round_seconds.max(1)))
}

/// The mail a run read for `query`, as the search that read it.
fn searched(query: &str, result: String) -> ToolExchange {
    let call = ToolCall {
        id: String::new(),
        name: "gmail_search_messages".into(),
        arguments: json!({ "query": query }).to_string(),
    };
    ToolExchange { connector_content: true, ..ToolExchange::told(call, result) }
}

/// What a run leaves the user: a new Session with its Message, what it read from a Connector, and the changes it asked
/// for.
struct Post {
    session_id: SessionId,
    text: String,
    connector: Option<ToolExchange>,
    asked: Vec<PendingApproval>,
}

enum Asked<T> {
    Replied(T),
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
        let enabled = self.rounds_run(&settings)?;
        Ok(RoundStatus {
            enabled,
            last: self.rounds.latest(1)?.into_iter().next(),
            next_due_at: if enabled { self.next_due(&settings)?.or(Some(now)) } else { None },
            quiet: self.is_quiet(&settings, now),
            brief_current: brief.as_ref().is_some_and(|b| b.is_current(now, &self.settings.get().place)),
            brief,
        })
    }

    async fn run(&self) -> Result<RoundRun, StoreError> {
        self.round(true).await
    }

    async fn tasks(&self) -> Result<Vec<TaskStatus>, StoreError> {
        let zone = self.settings.get().place.zone;
        let runs = self.rounds.task_runs()?;
        Ok(self
            .scheduled_tasks()?
            .into_iter()
            .map(|task| TaskStatus {
                line: task.describe(zone),
                next_local: task.next_at.map(|at| at.with_timezone(&zone).naive_local()),
                last: runs.iter().find(|run| run.task_id == task.id).cloned(),
                task,
            })
            .collect())
    }

    async fn add_task(&self, new: NewScheduledTask) -> Result<Option<ScheduledTask>, StoreError> {
        let Some(next_at) = self.first_time(&TaskSchedule { trigger: new.trigger.clone(), at: new.at })
        else {
            return Ok(None);
        };
        let task = ScheduledTask {
            id: ScheduledTaskId::mint(),
            name: new.name,
            prompt: new.prompt,
            next_at,
            scope: with_mail(&new.trigger, new.scope),
            trigger: new.trigger,
            wait_for_idle: new.wait_for_idle,
            enabled: true,
            mark: None,
            attempts: 0,
            created_at: self.clock.now(),
        };
        self.rounds.save_task(&task)?;
        Ok(Some(task))
    }

    async fn delete_task(&self, id: ScheduledTaskId) -> Result<bool, StoreError> {
        let Ok(_running) = self.running.try_lock() else { return Ok(false) };
        self.rounds.delete_task(id)?;
        Ok(true)
    }

    async fn change_task(&self, id: ScheduledTaskId, change: TaskChange) -> Result<TaskChanged, StoreError> {
        let Ok(_running) = self.running.try_lock() else { return Ok(TaskChanged::Busy) };
        let Some(mut task) = self.scheduled_tasks()?.into_iter().find(|t| t.id == id) else {
            return Ok(TaskChanged::Changed);
        };
        if let Some(schedule) = change.schedule {
            let Some(next_at) = self.first_time(&schedule) else { return Ok(TaskChanged::Passed) };
            if task.trigger != schedule.trigger
                && (matches!(task.trigger, Trigger::Mail(_)) || matches!(schedule.trigger, Trigger::Mail(_)))
            {
                task.mark = None;
            }
            task.next_at = next_at;
            task.attempts = 0;
            task.trigger = schedule.trigger;
        }
        if let Some(scope) = change.scope {
            task.scope = scope;
        }
        task.scope = with_mail(&task.trigger, std::mem::take(&mut task.scope));
        if let Some(wait_for_idle) = change.wait_for_idle {
            task.wait_for_idle = wait_for_idle;
        }
        if let Some(name) = change.name {
            task.name = name;
        }
        if let Some(prompt) = change.prompt {
            task.prompt = prompt;
        }
        if let Some(enabled) = change.enabled {
            let now = self.clock.now();
            if enabled && !task.enabled && task.trigger == Trigger::Developments {
                task.next_at = None;
            }
            if enabled && !task.enabled && task.trigger.repeats() {
                task.next_at = first_after(&task.trigger, task.next_at, now, self.settings.get().place.zone);
            }
            task.enabled = enabled;
        }
        self.rounds.save_task(&task)?;
        Ok(TaskChanged::Changed)
    }

    async fn run_task(&self, id: ScheduledTaskId) -> Result<Option<Result<TaskRun, Skip>>, StoreError> {
        self.task(id, true, None).await
    }
}
