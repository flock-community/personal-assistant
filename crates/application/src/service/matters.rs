use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use pa_domain::mail::MailPrompt;
use pa_domain::matter::{
    CLOSED_KEPT, DraftMatter, Item, ItemKind, MAX_ANSWER, MAX_MESSAGE, Matter, MatterAct, MatterAnswer,
    MatterOption, MatterPrompt, MatterSource, MatterState, SeenItem, TOP_TASKS, accepted, candidates,
    candidates_again, decided, decision_line, event_items, mail_items, matter_prompt, message_prompt,
    note_items, reply_request, settled, source_key, task_content, task_items, task_key, without_repeats,
};
use pa_domain::model::{MatterId, TaskId};
use pa_domain::round::{Gate, Skip, gate, is_due};
use pa_domain::tasks::Task;
use tokio::sync::{Mutex, watch};

use super::round::Read;
use crate::port::inbound::{
    CalendarRefusal, Calendars, EventInput, MailAssist, MailAssistError, MailAssistUnavailable, MatterChange,
    MatterEvent, Matters, MattersView, TaskCreation, TaskEdit, TaskError, Tasks,
};
use crate::port::outbound::{
    Clock, DecisionError, DecisionSource, MatterStore, MatterSweep, ModelGateway, OpenDecision, StoreError,
    SweepOutcome, Transactions, in_transaction,
};
use crate::service::background::until_turn;
use crate::service::{
    CalendarEditor, MailAssistService, MemoryWatch, Ports, ReplyService, RoundService, TaskService, kind,
};
use crate::settings::{LiveSettings, RoundSettings, RoundSources};

/// How long what was seen of a note, an event or a mail is remembered.
const SEEN_DAYS: i64 = 90;
const NO_MESSAGE: &str = "The model wrote no message. Try again.";

/// The chief of staff (ADR 0102). A sweep reads what a Round reads and the Tasks, and asks the model once which of it is
/// stuck on a decision of the user. It writes only its own list. What an option does happens when the user picks it.
pub struct MatterService {
    tasks: Arc<TaskService>,
    mail: Arc<MailAssistService>,
    calendars: Arc<CalendarEditor>,
    rounds: Arc<RoundService>,
    replies: Arc<ReplyService>,
    model: Arc<dyn ModelGateway>,
    store: Arc<dyn MatterStore>,
    sources: Vec<Arc<dyn DecisionSource>>,
    transactions: Arc<dyn Transactions>,
    clock: Arc<dyn Clock>,
    settings: LiveSettings,
    memory: Arc<MemoryWatch>,
    turns: watch::Receiver<usize>,
    /// Held while the list changes, so two presses of the same answer act once.
    changing: Mutex<()>,
}

enum Asked {
    Replied(Vec<DraftMatter>),
    Ended(SweepOutcome),
}

impl MatterService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        ports: &Ports,
        tasks: Arc<TaskService>,
        mail: Arc<MailAssistService>,
        calendars: Arc<CalendarEditor>,
        rounds: Arc<RoundService>,
        replies: Arc<ReplyService>,
        settings: LiveSettings,
        memory: Arc<MemoryWatch>,
    ) -> Self {
        Self {
            tasks,
            mail,
            calendars,
            rounds,
            turns: replies.turns(),
            replies,
            model: ports.model.clone(),
            store: ports.matters.clone(),
            sources: ports.decision_sources.clone(),
            transactions: ports.transactions.clone(),
            clock: ports.clock.clone(),
            settings,
            memory,
            changing: Mutex::new(()),
        }
    }

    /// One wake of the background task: what the sources wait for, then a sweep when the gate lets one start.
    pub async fn wake(&self) {
        if !self.settings.get().chief_of_staff.enabled {
            return;
        }
        if let Err(error) = self.read_sources().await {
            tracing::warn!(error = kind(&error), "the decisions of the sources could not be stored");
        }
        match self.run(false).await {
            Ok(Ok(sweep)) => tracing::info!(
                outcome = sweep.outcome.name(),
                read = sweep.read,
                raised = sweep.raised,
                "a sweep for matters ran"
            ),
            Ok(Err(skip)) => tracing::debug!(reason = skip.name(), "no sweep for matters"),
            Err(error) => tracing::warn!(error = kind(&error), "the sweep for matters failed"),
        }
    }

    fn today(&self) -> NaiveDate {
        self.clock.now().with_timezone(&self.settings.get().place.zone).date_naive()
    }

    fn open(&self) -> Result<Vec<Matter>, StoreError> {
        Ok(self.store.matters()?.into_iter().filter(|matter| matter.state == MatterState::Open).collect())
    }

    fn close(&self, mut matter: Matter, state: MatterState, outcome: &str) -> Result<Matter, StoreError> {
        matter.state = state;
        matter.closed_at = Some(self.clock.now());
        matter.outcome = Some(outcome.into());
        self.store.save_matter(&matter, CLOSED_KEPT)?;
        Ok(matter)
    }

    /// Puts what each `DecisionSource` waits for on the list as it is, and settles what it no longer waits for.
    async fn read_sources(&self) -> Result<(), StoreError> {
        for source in &self.sources {
            let waiting = match source.open().await {
                Ok(waiting) => waiting,
                Err(_) => {
                    tracing::warn!(source = source.id(), "the decisions of a source could not be read");
                    continue;
                }
            };
            let _changing = self.changing.lock().await;
            let known = self.store.matters()?;
            let about = |matter: &Matter, key: &str| matter.from_source() == Some((source.id(), key));
            for decision in &waiting {
                if !known.iter().any(|matter| about(matter, &decision.key)) {
                    let matter = from_source(&**source, decision, self.clock.now());
                    self.store.save_matter(&matter, CLOSED_KEPT)?;
                }
            }
            for matter in known {
                let gone = matter.state == MatterState::Open
                    && matter.from_source().is_some_and(|(id, _)| id == source.id())
                    && !waiting.iter().any(|decision| about(&matter, &decision.key));
                if gone {
                    self.close(matter, MatterState::Settled, "It no longer waits for an answer.")?;
                }
            }
        }
        Ok(())
    }

    /// Settles the open Matters whose Task is done or whose event is over.
    async fn settle(&self) -> Result<Vec<Task>, StoreError> {
        let _changing = self.changing.lock().await;
        let tasks: Vec<Task> = self.tasks.all_tasks().await?.into_iter().filter(|task| !task.done).collect();
        let ids: HashSet<TaskId> = tasks.iter().map(|task| task.id).collect();
        for matter in self.open()? {
            if let Some(why) = settled(&matter, &ids, self.clock.now()) {
                self.close(matter, MatterState::Settled, why)?;
            }
        }
        Ok(tasks)
    }

    async fn run(&self, manual: bool) -> Result<Result<MatterSweep, Skip>, StoreError> {
        let Some(_running) = self.rounds.try_hold() else { return Ok(Err(Skip::Running)) };
        let all = self.settings.get();
        let (settings, rounds) = (all.chief_of_staff, all.rounds);
        let now = self.clock.now();
        let last = self.store.last_sweep()?.filter(|sweep| sweep.outcome != SweepOutcome::Yielded);
        let checked = Gate {
            manual,
            enabled: settings.enabled,
            quiet: self.rounds.is_quiet(&rounds, now),
            turns: *self.turns.borrow(),
            idle: self.rounds.is_idle(&rounds, now)?,
            memory_refused: self.memory.refused(),
            due: is_due(last.map(|sweep| sweep.at), now, settings.interval_minutes),
            // The Tasks are always there to read.
            source: true,
        };
        if let Some(skip) = gate(&checked) {
            return Ok(Err(skip));
        }
        let end = |outcome, read, raised| -> Result<_, StoreError> {
            let sweep = MatterSweep { at: now, outcome, read, raised };
            self.store.record_sweep(&sweep)?;
            Ok(Ok(sweep))
        };
        let tasks = self.settle().await?;
        let reads = RoundSettings {
            sources: RoundSources { vault: true, note_tasks: true, calendar: true, mail: settings.mail },
            ..rounds
        };
        let Some(read) = self.rounds.read(&reads, now).await? else {
            return end(SweepOutcome::Yielded, 0, 0);
        };
        let mut items = self.items(&tasks, read, now, manual)?;
        for index in (0..items.len()).rev() {
            if self.known_bad(&items[index].source)? {
                items.remove(index);
            }
        }
        if items.is_empty() {
            return end(SweepOutcome::Unchanged, 0, 0);
        }
        // What a source asks does not take a place: an agent that waits is stuck whatever else is open.
        let found = self.open()?.iter().filter(|matter| matter.from_source().is_none()).count();
        let room = (settings.max_open as usize).saturating_sub(found);
        if room == 0 {
            return end(SweepOutcome::Full, 0, 0);
        }
        let focus = self.replies.todays_focus()?;
        let decided = decided(&self.store.matters()?, &items);
        let prompt = matter_prompt(now, &all.place, focus.as_deref(), &items, &self.open()?, &decided, room);
        let drafts = match self.ask(&prompt, &rounds).await {
            Asked::Replied(drafts) => drafts,
            Asked::Ended(outcome) => return end(outcome, items.len(), 0),
        };
        let named = named_items(&drafts);
        // The model lists no more than there is room for, so with a full answer it may have left some out.
        let full = drafts.len() >= room;
        let drafts = without_repeats(drafts, &decided, all.place.zone);
        let kept = named_items(&drafts);
        let drafted = drafts.len();
        let matters = accepted(drafts, &items, room, now, self.today());
        tracing::info!(drafted, accepted = matters.len(), "the model answered a sweep for matters");
        if drafted > 0 && matters.is_empty() {
            return end(SweepOutcome::Unusable, items.len(), 0);
        }
        let filled = matters.len() == room;
        let Some((matters, again)) = self.vetted(matters).await? else {
            return end(SweepOutcome::Yielded, items.len(), 0);
        };
        let _changing = self.changing.lock().await;
        in_transaction(&*self.transactions, || {
            for matter in &matters {
                self.store.save_matter(matter, CLOSED_KEPT)?;
            }
            let known = self.seen()?;
            for (number, item) in (1..).zip(&items) {
                let raised = matters.iter().any(|matter| matter.sources.contains(&item.source));
                // Left out for room, or not judged at all: a later sweep shows it again.
                let waits = !named.contains(&number) || (kept.contains(&number) && filled);
                if !raised && ((full && waits) || again.contains(&item.source.key)) {
                    continue;
                }
                if let Some(seen) = known.get(&item.source.key) {
                    self.store.save_seen(&SeenItem { asked: Some(item.print()), ..seen.clone() })?;
                }
            }
            Ok(())
        })?;
        let outcome = if matters.is_empty() { SweepOutcome::Nothing } else { SweepOutcome::Raised };
        end(outcome, items.len(), matters.len())
    }

    fn known_bad(&self, source: &MatterSource) -> Result<bool, StoreError> {
        let Some(mail) = source.target.as_deref().filter(|_| source.kind == ItemKind::Mail) else {
            return Ok(false);
        };
        match self.mail.stored_verdict(mail) {
            Ok(verdict) => Ok(verdict.is_some_and(|verdict| verdict.flags())),
            Err(MailAssistError::Store(error)) => Err(error),
            Err(_) => Ok(false),
        }
    }

    /// The Matters whose mails pass the check, and the keys of the items to show again: what a dropped Matter held
    /// besides the mail that failed, and a mail that could not be checked now. None when a turn started.
    async fn vetted(
        &self,
        matters: Vec<Matter>,
    ) -> Result<Option<(Vec<Matter>, HashSet<String>)>, StoreError> {
        let mut turns = self.turns.clone();
        let (mut passed, mut again) = (Vec::new(), HashSet::new());
        for matter in matters {
            let mut failed = HashSet::new();
            let mut later = false;
            for source in matter.sources.iter().filter(|source| source.kind == ItemKind::Mail) {
                let Some(mail) = source.target.as_deref() else { continue };
                let Some(checked) = until_turn(&mut turns, self.mail.vet(mail)).await else {
                    return Ok(None);
                };
                match checked {
                    Ok(Some(verdict)) if !verdict.flags() => {}
                    Err(MailAssistError::Store(error)) => return Err(error),
                    Err(MailAssistError::Unavailable(
                        MailAssistUnavailable::Mailbox | MailAssistUnavailable::Model,
                    )) => later = true,
                    // Flagged, gone, or too long to check.
                    _ => {
                        failed.insert(source.key.clone());
                    }
                }
            }
            if failed.is_empty() && !later {
                passed.push(matter);
                continue;
            }
            tracing::info!(flagged = failed.len(), later, "a matter was dropped after the check of its mail");
            let keys = matter.sources.into_iter().map(|source| source.key);
            again.extend(keys.filter(|key| !failed.contains(key)));
        }
        Ok(Some((passed, again)))
    }

    fn seen(&self) -> Result<HashMap<String, SeenItem>, StoreError> {
        Ok(self.store.seen_items()?.into_iter().map(|seen| (seen.key.clone(), seen)).collect())
    }

    /// The items the model has not seen as they are now, and with `again` also those it saw. Notes what every item and every open Task holds today, which is
    /// how a later sweep knows that one stands still.
    fn items(
        &self,
        tasks: &[Task],
        read: Read,
        now: DateTime<Utc>,
        again: bool,
    ) -> Result<Vec<Item>, StoreError> {
        let today = self.today();
        let place = self.settings.get().place;
        let seen = self.seen()?;
        let still = |key: &str, content: &str| {
            seen.get(key).filter(|seen| seen.content == content).map(|seen| (now - seen.since).num_days())
        };
        let mut items = task_items(tasks, today, still);
        let lower = items.split_off(items.len().min(TOP_TASKS));
        items.extend(note_items(&read.notes, &read.tasks, today));
        items.extend(event_items(&read.events, &place));
        items.extend(mail_items(&read.mails));
        items.extend(lower);
        let contents: HashMap<String, String> = tasks
            .iter()
            .map(|task| (task_key(task.id), task_content(task)))
            .chain(items.iter().map(|item| (item.source.key.clone(), item.content.clone())))
            .collect();
        in_transaction(&*self.transactions, || {
            for (key, content) in &contents {
                if seen.get(key).is_none_or(|seen| seen.content != *content) {
                    self.store.save_seen(&SeenItem {
                        key: key.clone(),
                        content: content.clone(),
                        since: now,
                        asked: None,
                        muted: false,
                    })?;
                }
            }
            for (key, old) in &seen {
                let task = key.starts_with("task:");
                if !contents.contains_key(key) && (task || now - old.since > Duration::days(SEEN_DAYS)) {
                    self.store.forget_seen(key)?;
                }
            }
            Ok(())
        })?;
        let seen = |key: &str| seen.get(key).cloned();
        Ok(if again {
            candidates_again(items, seen, &self.store.matters()?)
        } else {
            candidates(items, seen, &self.open()?)
        })
    }

    /// Asks the model, until a turn starts or the time is up. A dropped call stores nothing.
    async fn ask(&self, prompt: &MatterPrompt, settings: &RoundSettings) -> Asked {
        let mut turns = self.turns.clone();
        if *turns.borrow() > 0 {
            return Asked::Ended(SweepOutcome::Yielded);
        }
        let limit = std::time::Duration::from_secs(u64::from(settings.max_round_seconds.max(1)));
        match tokio::time::timeout(limit, until_turn(&mut turns, self.model.find_matters(prompt))).await {
            Err(_) => Asked::Ended(SweepOutcome::Expired),
            Ok(None) => Asked::Ended(SweepOutcome::Yielded),
            Ok(Some(Ok(drafts))) => Asked::Replied(drafts),
            Ok(Some(Err(error))) => {
                tracing::warn!(error = kind(&error), "the model call of a sweep for matters failed");
                Asked::Ended(SweepOutcome::Failed)
            }
        }
    }

    fn find(&self, id: MatterId) -> Result<Option<Matter>, StoreError> {
        Ok(self.store.matters()?.into_iter().find(|matter| matter.id == id))
    }

    /// Does what the answer asks for and says what came of it, or why not, in words for the user.
    async fn carry_out(
        &self,
        matter: &Matter,
        answer: &MatterAnswer,
        event: Option<MatterEvent>,
    ) -> Result<Result<String, String>, StoreError> {
        if let Some((id, key)) = matter.from_source() {
            let Some(source) = self.sources.iter().find(|source| source.id() == id) else {
                return Ok(Err("What asked this is switched off.".into()));
            };
            return Ok(match source.answer(key, answer).await {
                Ok(()) => Ok(format!("Passed on to {}.", source.name())),
                Err(DecisionError::Gone) => Err("It is not waiting for an answer any more.".into()),
                Err(DecisionError::Failed(why)) => Err(why),
            });
        }
        let line = decision_line(matter, answer, self.today());
        let option = answer.option.and_then(|index| matter.options.get(index));
        match (option, option.map_or(MatterAct::None, |option| option.act)) {
            (Some(option), MatterAct::CreateTask) => {
                created_task(self.tasks.create_task(None, &option.label, &line, None).await)
            }
            (Some(option), MatterAct::WriteMessage) => {
                let message = answer.message.as_deref().unwrap_or_default();
                self.keep_message(matter, option, message, &line).await
            }
            (Some(option), MatterAct::PlanEvent) => match event {
                Some(event) => self.plan(matter, option, event, &line).await,
                None => Ok(Err("Choose a day first.".into())),
            },
            (_, act) => self.change_task(matter, act, &line).await,
        }
    }

    /// Writes the line in the one Task the Matter is about, and completes or moves it when the act says so.
    async fn change_task(
        &self,
        matter: &Matter,
        act: MatterAct,
        line: &str,
    ) -> Result<Result<String, String>, StoreError> {
        let Some(id) = matter.task() else { return Ok(Ok("Recorded here. Nothing else changed.".into())) };
        let Some(task) = self.task(id).await? else { return Ok(Err("The task is gone.".into())) };
        let due = match act {
            MatterAct::PostponeTask(days) => Some(self.today() + Duration::days(days)),
            _ => task.due,
        };
        // The line can hold what a mail or a note says, and a Sync would send it to the Connector of a Linked Task.
        let noted = task.link.is_none();
        let description = match task.description.trim() {
            before if !noted || before.contains(line) => before.to_string(),
            "" => line.to_string(),
            before => format!("{before}\n\n{line}"),
        };
        match self.tasks.edit_task(id, &task.title, &description, due).await {
            Ok(TaskEdit::Edited(_)) => {}
            Ok(TaskEdit::Unknown | TaskEdit::Blank) => return Ok(Err("The task is gone.".into())),
            Err(error) => return refused(error),
        }
        if act == MatterAct::CompleteTask {
            return match self.tasks.set_task_done(id, true).await {
                Ok(Some(_)) => Ok(Ok("Marked the task as done.".into())),
                Ok(None) => Ok(Err("The task is gone.".into())),
                Err(error) => refused(error),
            };
        }
        Ok(Ok(match (act, due) {
            (MatterAct::PostponeTask(_), Some(due)) => format!("Moved the task to {due}."),
            _ if noted => "Noted in the task.".into(),
            _ => "Recorded here. The task is kept in another app, so it did not change.".into(),
        }))
    }

    async fn task(&self, id: TaskId) -> Result<Option<Task>, StoreError> {
        Ok(self.tasks.all_tasks().await?.into_iter().find(|task| task.id == id))
    }

    /// Keeps the message where the user can send it from: as the draft reply of its mail, in the Task it is about, or in
    /// a new Task. What can refuse comes last, so a second try does not do the first part twice.
    async fn keep_message(
        &self,
        matter: &Matter,
        option: &MatterOption,
        message: &str,
        line: &str,
    ) -> Result<Result<String, String>, StoreError> {
        if let Some(mail) = matter.mail() {
            if let Err(why) = self.note(matter, line).await? {
                return Ok(Err(why));
            }
            return match self.mail.create_draft(mail, message).await {
                Ok(Some(_)) => Ok(Ok("Saved the reply as a draft with the mail. Nothing was sent.".into())),
                Ok(None) => Ok(Err("The mail is gone.".into())),
                Err(error) => mail_refused(error),
            };
        }
        let text = format!("{message}\n\n{line}");
        // A Linked Task would send the text to its Connector.
        if let Some(id) = matter.task()
            && self.task(id).await?.is_some_and(|task| task.link.is_none())
        {
            let noted = self.change_task(matter, MatterAct::None, &text).await?;
            return Ok(noted.map(|_| "Put the message in the task. Nothing was sent.".into()));
        }
        let created = created_task(self.tasks.create_task(None, &option.label, &text, None).await)?;
        Ok(created.map(|said| format!("{said} The message is in it. Nothing was sent.")))
    }

    async fn plan(
        &self,
        matter: &Matter,
        option: &MatterOption,
        event: MatterEvent,
        line: &str,
    ) -> Result<Result<String, String>, StoreError> {
        let Some(calendar) = self
            .calendars
            .calendars()?
            .into_iter()
            .find(|calendar| calendar.link.is_none() && calendar.writable)
        else {
            return Ok(Err("There is no calendar here to put it in.".into()));
        };
        if let Err(why) = self.note(matter, line).await? {
            return Ok(Err(why));
        }
        let day = event.start.replace('T', " ");
        let input = EventInput {
            calendar_id: calendar.id,
            title: option.label.clone(),
            start: event.start,
            end: event.end,
            all_day: event.all_day,
            location: None,
            notes: line.into(),
        };
        match self.calendars.create_event(&input) {
            Ok(_) => Ok(Ok(format!("Put \"{}\" in {} on {day}.", option.label, calendar.name))),
            Err(CalendarRefusal::Store(error)) => Err(error),
            Err(_) => Ok(Err("This day or time cannot be used.".into())),
        }
    }

    /// Notes the decision in its Task, if it is about one.
    async fn note(&self, matter: &Matter, line: &str) -> Result<Result<(), String>, StoreError> {
        Ok(self.change_task(matter, MatterAct::None, line).await?.map(drop))
    }

    /// A reply to the one mail, by the rules of the reading pane: not for a mail the check flags, and not over a draft the
    /// user has.
    async fn reply(&self, mail: &str, request: &str) -> Result<Result<String, String>, StoreError> {
        let drafted = async {
            if self.mail.stored(mail).await?.draft.is_some() {
                return Err(MailAssistError::DraftExists);
            }
            if self.mail.verdict(mail).await?.is_some_and(|verdict| verdict.flags()) {
                return Err(MailAssistError::Flagged);
            }
            self.mail.draft_revision(mail, None, Some(request)).await
        };
        match drafted.await {
            Ok(Some(text)) => Ok(Ok(text)),
            Ok(None) => Ok(Err("The mail is gone.".into())),
            Err(error) => mail_refused(error),
        }
    }

    /// After an answer the items count as shown as they are now, so the answer itself does not raise them again.
    async fn note_shown(&self, matter: &Matter) -> Result<(), StoreError> {
        let today = self.today();
        let seen = self.seen()?;
        for source in matter.sources.iter().filter(|source| source.kind == ItemKind::Task) {
            let tasks: Vec<Task> =
                self.tasks.all_tasks().await?.into_iter().filter(|t| task_key(t.id) == source.key).collect();
            let still = |key: &str, content: &str| {
                seen.get(key)
                    .filter(|seen| seen.content == content)
                    .map(|seen| (self.clock.now() - seen.since).num_days())
            };
            for item in task_items(&tasks, today, still) {
                let since = seen
                    .get(&source.key)
                    .filter(|seen| seen.content == item.content)
                    .map_or_else(|| self.clock.now(), |seen| seen.since);
                self.store.save_seen(&SeenItem {
                    key: source.key.clone(),
                    asked: Some(item.print()),
                    content: item.content,
                    since,
                    muted: false,
                })?;
            }
        }
        Ok(())
    }

    fn mute(&self, matter: &Matter, muted: bool) -> Result<(), StoreError> {
        let seen = self.seen()?;
        for known in matter.sources.iter().filter_map(|source| seen.get(&source.key)) {
            self.store.save_seen(&SeenItem { muted, ..known.clone() })?;
        }
        Ok(())
    }
}

/// The numbers of the items these are about, as the model saw them.
fn named_items(drafts: &[DraftMatter]) -> HashSet<i64> {
    drafts.iter().flat_map(|draft| draft.items.iter().copied()).collect()
}

fn from_source(source: &dyn DecisionSource, decision: &OpenDecision, now: DateTime<Utc>) -> Matter {
    Matter {
        id: MatterId::mint(),
        title: decision.title.clone(),
        context: decision.context.clone(),
        sources: vec![MatterSource {
            kind: ItemKind::Source,
            key: source_key(source.id(), &decision.key),
            label: source.name().into(),
            target: decision.link.clone(),
        }],
        waiting_for: None,
        options: decision
            .options
            .iter()
            .map(|(label, consequence)| MatterOption {
                label: label.clone(),
                consequence: consequence.clone(),
                act: MatterAct::None,
            })
            .collect(),
        recommended: decision.recommended.filter(|index| *index < decision.options.len()),
        reason: decision.reason.clone(),
        due: None,
        ends: None,
        state: MatterState::Open,
        opened_at: now,
        closed_at: None,
        answer: None,
        outcome: None,
    }
}

fn created_task(created: Result<TaskCreation, TaskError>) -> Result<Result<String, String>, StoreError> {
    match created {
        Ok(TaskCreation::Created(task)) => Ok(Ok(format!("Added the task \"{}\".", task.title))),
        Ok(TaskCreation::UnknownProject | TaskCreation::Blank) => {
            Ok(Err("The task could not be added.".into()))
        }
        Err(error) => refused(error),
    }
}

/// A refusal of the mail in words for the user; only a failure of the store is an error.
fn mail_refused(error: MailAssistError) -> Result<Result<String, String>, StoreError> {
    Ok(Err(match error {
        MailAssistError::Store(error) => return Err(error),
        MailAssistError::DraftExists => "This mail has a draft reply already. Open the mail to change it.",
        MailAssistError::DraftsFull => "There are too many draft replies. Discard one first.",
        MailAssistError::Flagged => {
            "The check flagged this mail, so no reply is written. Open the mail to see why."
        }
        MailAssistError::Unavailable(MailAssistUnavailable::Off) => {
            "Help with mail is off. Switch it on under Features."
        }
        MailAssistError::Unavailable(MailAssistUnavailable::NoRoom) => "The mail is too long for the model.",
        MailAssistError::Unavailable(MailAssistUnavailable::Mailbox) => {
            "The mailbox did not answer. Try again."
        }
        MailAssistError::Unavailable(MailAssistUnavailable::Model) => NO_MESSAGE,
    }
    .into()))
}

/// A refusal of the Tasks in words for the user; only a failure of the store is an error.
fn refused(error: TaskError) -> Result<Result<String, String>, StoreError> {
    match error {
        TaskError::Store(error) => Err(error),
        refusal => Ok(Err(format!("The task did not change: {refusal}."))),
    }
}

#[async_trait]
impl Matters for MatterService {
    async fn view(&self) -> Result<MattersView, StoreError> {
        let (mut open, mut closed): (Vec<Matter>, Vec<Matter>) =
            self.store.matters()?.into_iter().partition(|matter| matter.state == MatterState::Open);
        open.sort_by_key(Matter::order);
        closed.sort_by_key(|matter| std::cmp::Reverse(matter.closed_at));
        open.extend(closed);
        Ok(MattersView {
            on: self.settings.get().chief_of_staff.enabled,
            matters: open,
            last: self.store.last_sweep()?,
        })
    }

    async fn answer(
        &self,
        id: MatterId,
        answer: MatterAnswer,
        event: Option<MatterEvent>,
    ) -> Result<MatterChange, StoreError> {
        let _changing = self.changing.lock().await;
        let Some(mut matter) = self.find(id)? else { return Ok(MatterChange::Unknown) };
        if matter.state != MatterState::Open {
            return Ok(MatterChange::WrongState);
        }
        let trimmed =
            |text: Option<String>| text.map(|text| text.trim().to_string()).filter(|text| !text.is_empty());
        let act = answer.option.and_then(|index| matter.options.get(index)).map(|option| option.act);
        let writes = act == Some(MatterAct::WriteMessage);
        let answer = MatterAnswer {
            option: answer.option,
            text: trimmed(answer.text),
            message: trimmed(answer.message).filter(|_| writes),
        };
        let valid = match (answer.option, &answer.text) {
            (None, None) => false,
            (Some(option), _) if option >= matter.options.len() => false,
            (_, Some(text)) => text.chars().count() <= MAX_ANSWER,
            _ => true,
        } && match &answer.message {
            Some(message) => message.chars().count() <= MAX_MESSAGE,
            None => !writes,
        } && (event.is_some() || act != Some(MatterAct::PlanEvent));
        if !valid {
            return Ok(MatterChange::Invalid);
        }
        let outcome = match self.carry_out(&matter, &answer, event).await? {
            Ok(outcome) => outcome,
            Err(why) => return Ok(MatterChange::Refused(why)),
        };
        matter.answer = Some(answer);
        let matter = self.close(matter, MatterState::Answered, &outcome)?;
        self.note_shown(&matter).await?;
        Ok(MatterChange::Changed(Box::new(matter)))
    }

    async fn message(
        &self,
        id: MatterId,
        option: usize,
        words: Option<&str>,
    ) -> Result<Result<String, MatterChange>, StoreError> {
        let Some(matter) = self.find(id)? else { return Ok(Err(MatterChange::Unknown)) };
        if matter.state != MatterState::Open {
            return Ok(Err(MatterChange::WrongState));
        }
        let words = words.map(str::trim).filter(|words| !words.is_empty());
        let option = matter.options.get(option).filter(|option| option.act == MatterAct::WriteMessage);
        let Some(option) = option.filter(|_| words.is_none_or(|words| words.chars().count() <= MAX_ANSWER))
        else {
            return Ok(Err(MatterChange::Invalid));
        };
        let written = match matter.mail() {
            Some(mail) => self.reply(mail, &reply_request(option, words)).await?,
            None => {
                let MatterPrompt { instruction, input } = message_prompt(&matter, option, words);
                let prompt = MailPrompt { instruction, mail: input };
                self.model.draft_mail_reply(&prompt).await.map_err(|_| NO_MESSAGE.into())
            }
        };
        Ok(written
            .map(|text| text.trim().to_string())
            .and_then(|text| if text.is_empty() { Err(NO_MESSAGE.into()) } else { Ok(text) })
            .map_err(MatterChange::Refused))
    }

    async fn dismiss(&self, id: MatterId) -> Result<MatterChange, StoreError> {
        let _changing = self.changing.lock().await;
        let Some(matter) = self.find(id)? else { return Ok(MatterChange::Unknown) };
        if matter.state != MatterState::Open {
            return Ok(MatterChange::WrongState);
        }
        self.mute(&matter, true)?;
        let matter = self.close(matter, MatterState::Dismissed, "No decision needed.")?;
        Ok(MatterChange::Changed(Box::new(matter)))
    }

    async fn reopen(&self, id: MatterId) -> Result<MatterChange, StoreError> {
        let _changing = self.changing.lock().await;
        let Some(mut matter) = self.find(id)? else { return Ok(MatterChange::Unknown) };
        if matter.state != MatterState::Dismissed {
            return Ok(MatterChange::WrongState);
        }
        self.mute(&matter, false)?;
        matter.state = MatterState::Open;
        matter.closed_at = None;
        matter.outcome = None;
        self.store.save_matter(&matter, CLOSED_KEPT)?;
        Ok(MatterChange::Changed(Box::new(matter)))
    }

    async fn sweep(&self) -> Result<Result<MatterSweep, Skip>, StoreError> {
        self.read_sources().await?;
        self.run(true).await
    }
}
