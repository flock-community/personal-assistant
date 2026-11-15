use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Duration, Timelike, Utc};
use pa_domain::model::{RoundId, SuggestionId};
use pa_domain::round::{
    DEFAULT_BRIEF, Gate, MAX_TASKS, Round, RoundInput, RoundOutcome, RoundPrompt, RoundReply, Skip,
    Suggestion, SuggestionStatus, Task, VAULT_WATERMARK, changed_notes, gate, is_due, is_quiet,
    kept_suggestions, round_prompt,
};
use pa_domain::vault::VaultNote;
use tokio::sync::{Mutex, watch};

use crate::port::inbound::{RoundRun, RoundStatus, Rounds, SuggestionAnswer};
use crate::port::outbound::{
    Clock, ModelGateway, RoundStore, SessionRepository, StoreError, SuggestionStore, TaskSource,
    Transactions, in_transaction,
};
use crate::service::background::until_turn;
use crate::service::{MemoryWatch, Ports, ReplyService, VaultService, kind};
use crate::settings::{LiveSettings, RoundSettings};

/// The Watermark of the Task source.
const TASKS_WATERMARK: &str = "tasks";
/// How many recently changed notes a Round looks through.
const RECENT_NOTES: usize = 50;
/// How many Rounds are kept.
const ROUNDS_KEPT: usize = 200;
const MAX_FEEDBACK: usize = 500;
const MAX_SNOOZE_HOURS: u32 = 24 * 30;

/// What a Round read before it asked the model.
struct Read {
    notes: Vec<VaultNote>,
    tasks: Vec<Task>,
}

/// Rounds (ADR 0040): a background pass, outside any Session, over what changed in the Vault and in Tasks, which may
/// leave Suggestions. It never offers the model a tool, so it never asks for an Approval and never acts.
pub struct RoundService {
    vault: Arc<VaultService>,
    tasks: Arc<dyn TaskSource>,
    replies: Arc<ReplyService>,
    model: Arc<dyn ModelGateway>,
    rounds: Arc<dyn RoundStore>,
    suggestions: Arc<dyn SuggestionStore>,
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
        tasks: Arc<dyn TaskSource>,
        replies: Arc<ReplyService>,
        settings: LiveSettings,
        memory: Arc<MemoryWatch>,
    ) -> Self {
        Self {
            vault,
            tasks,
            turns: replies.turns(),
            replies,
            model: ports.model.clone(),
            rounds: ports.rounds.clone(),
            suggestions: ports.suggestions.clone(),
            sessions: ports.sessions.clone(),
            transactions: ports.transactions.clone(),
            clock: ports.clock.clone(),
            settings,
            memory,
            running: Mutex::new(()),
        }
    }

    /// One wake of the background task: a Round, when the gate lets one start.
    pub async fn wake(&self) {
        match self.round(false).await {
            Ok(RoundRun::Ran(round)) => tracing::info!(
                outcome = round.outcome.name(),
                notes = round.notes,
                tasks = round.tasks,
                suggestions = round.suggestions,
                "a round ran"
            ),
            Ok(RoundRun::Skipped(skip)) => tracing::debug!(reason = skip.name(), "no round"),
            Err(error) => tracing::warn!(error = kind(&error), "the round failed"),
        }
    }

    fn open_suggestions(&self, now: DateTime<Utc>) -> Result<Vec<Suggestion>, StoreError> {
        Ok(self.suggestions.unanswered()?.into_iter().filter(|s| s.is_open_at(now)).collect())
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

    async fn round(&self, manual: bool) -> Result<RoundRun, StoreError> {
        let Ok(_running) = self.running.try_lock() else { return Ok(RoundRun::Skipped(Skip::Running)) };
        let settings = self.settings.get().rounds;
        let now = self.clock.now();
        let open = self.open_suggestions(now)?;
        let last = self.rounds.last_counted()?;
        let checked = Gate {
            manual,
            enabled: settings.enabled,
            quiet: self.is_quiet(&settings, now),
            turns: *self.turns.borrow(),
            idle: self.is_idle(&settings, now)?,
            memory_refused: self.memory.refused(),
            open: open.len(),
            max_open: settings.max_open as usize,
            due: is_due(last.map(|r| r.started_at), now, settings.interval_minutes),
            source: (settings.sources.vault && self.vault.in_use().is_some())
                || (settings.sources.tasks && self.tasks.available()),
        };
        if let Some(skip) = gate(&checked) {
            return Ok(RoundRun::Skipped(skip));
        }
        self.run_round(&settings, now, &open).await.map(RoundRun::Ran)
    }

    /// The Watermark of `source`, but no further back than the lookback.
    fn since(
        &self,
        source: &str,
        settings: &RoundSettings,
        now: DateTime<Utc>,
    ) -> Result<DateTime<Utc>, StoreError> {
        let lookback = now - Duration::hours(i64::from(settings.lookback_hours));
        Ok(self.rounds.watermark(source)?.map_or(lookback, |mark| mark.max(lookback)))
    }

    async fn read(&self, settings: &RoundSettings, now: DateTime<Utc>) -> Result<Option<Read>, StoreError> {
        let mut notes = Vec::new();
        if settings.sources.vault
            && let (Some(vault), Some(recent)) = (self.vault.in_use(), self.vault.recent(RECENT_NOTES))
        {
            let since = self.since(VAULT_WATERMARK, settings, now)?;
            notes = changed_notes(&recent, since, &vault.writable_folder).into_iter().cloned().collect();
        }
        if self.turn_running() {
            return Ok(None);
        }
        let mut tasks = Vec::new();
        if settings.sources.tasks && self.tasks.available() {
            let since = self.since(TASKS_WATERMARK, settings, now)?;
            tasks = self.tasks.changed_since(since, MAX_TASKS).await;
        }
        if self.turn_running() {
            return Ok(None);
        }
        Ok(Some(Read { notes, tasks }))
    }

    async fn run_round(
        &self,
        settings: &RoundSettings,
        started_at: DateTime<Utc>,
        open: &[Suggestion],
    ) -> Result<Round, StoreError> {
        let mut round = Round {
            id: RoundId::mint(),
            started_at,
            ended_at: started_at,
            outcome: RoundOutcome::Unchanged,
            notes: 0,
            tasks: 0,
            suggestions: 0,
            model: None,
        };
        let Some(read) = self.read(settings, started_at).await? else {
            return self.end(round, RoundOutcome::Yielded);
        };
        round.notes = read.notes.len();
        round.tasks = read.tasks.len();
        if read.notes.is_empty() && read.tasks.is_empty() {
            return self.end(round, RoundOutcome::Unchanged);
        }
        let focus = self.replies.todays_focus()?;
        let place = self.settings.get().place;
        let notes: Vec<&VaultNote> = read.notes.iter().collect();
        let prompt = round_prompt(&RoundInput {
            now: started_at,
            place: &place,
            focus: focus.as_deref(),
            brief: DEFAULT_BRIEF,
            max_suggestions: settings.max_suggestions as usize,
            notes: &notes,
            tasks: &read.tasks,
            open,
        });
        let outcome = self.ask(&prompt, settings).await;
        let reply = match outcome {
            Asked::Replied(reply) => reply,
            Asked::Yielded => return self.end(round, RoundOutcome::Yielded),
            Asked::Expired => return self.end(round, RoundOutcome::Expired),
            Asked::Failed => return self.end(round, RoundOutcome::Failed),
        };
        round.model = self.model.models().await.ok().and_then(|served| served.current);
        let kept = kept_suggestions(&reply, &prompt, open);
        round.suggestions = kept.len();
        round.outcome = if kept.is_empty() { RoundOutcome::Nothing } else { RoundOutcome::Suggested };
        round.ended_at = self.clock.now();
        let suggestions: Vec<Suggestion> =
            kept.into_iter().map(|k| k.into_suggestion(round.id, round.ended_at)).collect();
        let notes_mark = read.notes.iter().map(|n| n.modified).max();
        let tasks_mark = read.tasks.iter().map(|t| t.changed).max();
        in_transaction(&*self.transactions, || {
            for suggestion in &suggestions {
                self.suggestions.save(suggestion)?;
            }
            if let Some(mark) = notes_mark {
                self.rounds.set_watermark(VAULT_WATERMARK, mark)?;
            }
            if let Some(mark) = tasks_mark {
                self.rounds.set_watermark(TASKS_WATERMARK, mark)?;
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
        match tokio::time::timeout(limit, until_turn(&mut turns, self.model.suggest(prompt))).await {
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
    Replied(RoundReply),
    Yielded,
    Expired,
    Failed,
}

fn feedback_of(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().chars().take(MAX_FEEDBACK).collect::<String>()).filter(|t| !t.is_empty())
}

#[async_trait]
impl Rounds for RoundService {
    async fn status(&self) -> Result<RoundStatus, StoreError> {
        let settings = self.settings.get().rounds;
        let now = self.clock.now();
        Ok(RoundStatus {
            enabled: settings.enabled,
            last: self.rounds.latest(1)?.into_iter().next(),
            next_due_at: if settings.enabled { self.next_due(&settings)?.or(Some(now)) } else { None },
            quiet: self.is_quiet(&settings, now),
            open: self.open_suggestions(now)?.len(),
        })
    }

    async fn run(&self) -> Result<RoundRun, StoreError> {
        self.round(true).await
    }

    async fn suggestions(&self, all: bool) -> Result<Vec<Suggestion>, StoreError> {
        if all { self.suggestions.all() } else { self.open_suggestions(self.clock.now()) }
    }

    async fn answer(
        &self,
        id: SuggestionId,
        answer: SuggestionAnswer,
    ) -> Result<Option<Suggestion>, StoreError> {
        let Some(mut suggestion) = self.suggestions.find(id)? else { return Ok(None) };
        let now = self.clock.now();
        let (status, feedback, until) = match answer {
            SuggestionAnswer::Accept { feedback } => (SuggestionStatus::Accepted, feedback, None),
            SuggestionAnswer::Dismiss { feedback } => (SuggestionStatus::Dismissed, feedback, None),
            SuggestionAnswer::Snooze { hours, feedback } => (
                SuggestionStatus::Snoozed,
                feedback,
                Some(now + Duration::hours(i64::from(hours.clamp(1, MAX_SNOOZE_HOURS)))),
            ),
        };
        suggestion.status = status;
        suggestion.status_at = Some(now);
        suggestion.feedback = feedback_of(feedback);
        suggestion.snooze_until = until;
        self.suggestions.save(&suggestion)?;
        tracing::info!(status = status.name(), "a suggestion was answered");
        Ok(Some(suggestion))
    }
}
