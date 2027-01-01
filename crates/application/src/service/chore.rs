//! The Chore (ADR 0100): the user gives a question, and the assistant searches and reads the notes and mail in the
//! background and answers in the Session with quotes. The rules are in `pa_domain::chore`; here is the worker that
//! does one saved step at a time, and gives way to the user's turns.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::DateTime;
use pa_domain::chore::{
    Chore, ChorePrompt, ChoreReply, ChoreState, ChoreStep, HITS, MAX_QUESTION, NOTES, Next, Outcome, Room,
    Source, StepAction, StepState, answer, checked_points, erase_call, next, passages, points, points_prompt,
    quoted, read_prompt, search_steps, searches_prompt, summary_prompt, verified,
};
use pa_domain::connector::{Disclosure, ToolCall, ToolExchange, wrap_connector_content};
use pa_domain::context::TokenCounter;
use pa_domain::mail::sender_name;
use pa_domain::model::{ApprovalId, AssistantMessage, ChoreId, MessageId, Session, SessionId};
use serde_json::{Value, json};
use tokio::sync::{MutexGuard, Notify, watch};

use super::background::until_turn;
use super::mail_assist::room;
use super::{MailService, OutboundPort, Ports, VaultService, kind};
use crate::port::inbound::{ChorePlaces, ChoreRefusal, ChoreView, ChoreWait, Chores, Mail, NewChore};
use crate::port::outbound::{ChoreStore, ModelError, StoreError, in_transaction};
use crate::settings::LiveSettings;

/// How much of the question names a Session that has no other name.
const MAX_TITLE: usize = 60;

/// Whether a Chore waits or works: a run no user waits for then does not start (ADR 0100).
pub(super) fn chore_waits(store: &dyn ChoreStore, settings: &LiveSettings) -> Result<bool, StoreError> {
    Ok(settings.get().chore.enabled && store.chores()?.iter().any(|chore| chore.state.is_active()))
}

/// Takes what an erased Disclosure's call returned out of the steps of the Chore that made it.
pub(super) fn erase_chore_call(
    store: &dyn ChoreStore,
    reply_id: MessageId,
    erased: &Disclosure,
) -> Result<(), StoreError> {
    let Some(chore) = store.chores()?.into_iter().find(|chore| chore.reply_id == reply_id) else {
        return Ok(());
    };
    let mut steps = store.chore_steps(chore.id)?;
    let made = |action: &StepAction| {
        lookup(action).is_some_and(|(place, tool, arguments)| {
            (place, tool, &arguments) == (&erased.connector, erased.tool.as_str(), &erased.arguments)
        })
    };
    if erase_call(&mut steps, made) {
        store.save_steps(chore.id, &steps)?;
    }
    Ok(())
}

/// The call a step makes: the place, the tool and its arguments.
fn lookup(action: &StepAction) -> Option<(&String, &'static str, String)> {
    let (place, tool, arguments) = match action {
        StepAction::Search { place, phrase } if place == NOTES => (place, "search", json!({"query": phrase})),
        StepAction::Search { place, phrase } => {
            (place, "search_messages", json!({"max_results": HITS, "query": phrase}))
        }
        StepAction::Read(source) if source.place == NOTES => {
            (&source.place, "read", json!({"path": source.id}))
        }
        StepAction::Read(source) => (&source.place, "get_message", json!({"id": source.id})),
        _ => return None,
    };
    Some((place, tool, arguments.to_string()))
}

/// What a step came to.
enum Done {
    With(Outcome),
    /// The step gave searches: these are the steps that do them.
    Searches(Vec<StepAction>),
    /// It did not work. It is tried again, a few times.
    Failed,
    /// It was dropped or could not start; that is no try.
    Waits(ChoreWait),
    /// The user stopped the Chore or erased what the step was made from, or Erase Everything runs.
    Dropped,
}

/// What one round of the worker did.
enum Worked {
    Step,
    Waits(ChoreWait),
    Nothing,
}

/// A text the program fetched and the model has not read yet, so a step dropped for a turn does not fetch it again.
/// In memory only.
struct Fetched {
    step: (ChoreId, usize),
    text: String,
    truncated: bool,
}

/// While it lives, the worker drops the step it is in and starts none.
struct Interrupt<'a>(&'a watch::Sender<usize>);

impl<'a> Interrupt<'a> {
    fn new(interrupts: &'a watch::Sender<usize>) -> Self {
        interrupts.send_modify(|n| *n += 1);
        Self(interrupts)
    }
}

impl Drop for Interrupt<'_> {
    fn drop(&mut self) {
        self.0.send_modify(|n| *n -= 1);
    }
}

/// Keeps the worker from working for Erase Everything (ADR 0041).
pub struct ChoreHold<'a> {
    _interrupt: Interrupt<'a>,
    _working: MutexGuard<'a, ()>,
}

pub struct ChoreService {
    ports: Ports,
    mail: Arc<MailService>,
    vault: Arc<VaultService>,
    outbound: Arc<OutboundPort>,
    tokens: Arc<dyn TokenCounter>,
    settings: LiveSettings,
    turns: watch::Receiver<usize>,
    /// Held for each step, so one Chore works at a time and nothing changes under a step.
    working: tokio::sync::Mutex<()>,
    interrupts: watch::Sender<usize>,
    /// A Chore was started or stopped.
    changed: Notify,
    waiting: Mutex<Option<ChoreWait>>,
    fetched: Mutex<Option<Fetched>>,
}

impl ChoreService {
    pub fn new(
        ports: &Ports,
        mail: Arc<MailService>,
        vault: Arc<VaultService>,
        outbound: Arc<OutboundPort>,
        tokens: Arc<dyn TokenCounter>,
        settings: LiveSettings,
        turns: watch::Receiver<usize>,
    ) -> Self {
        Self {
            ports: ports.clone(),
            mail,
            vault,
            outbound,
            tokens,
            settings,
            turns,
            working: tokio::sync::Mutex::new(()),
            interrupts: watch::Sender::new(0),
            changed: Notify::new(),
            waiting: Mutex::new(None),
            fetched: Mutex::new(None),
        }
    }

    /// Works for as long as the backend runs. It starts with the Chore that was under way at the last stop.
    pub async fn run(&self) {
        loop {
            let wait = self.work().await;
            let mut turns = self.turns.clone();
            // A new or stopped Chore ends the wait, and so does the end of a reply; the rest is looked at again.
            let pause = Duration::from_secs(match wait {
                None => 3600,
                Some(ChoreWait::Memory) => 60,
                Some(ChoreWait::Retry) => 5,
                Some(_) => 15,
            });
            tokio::select! {
                () = self.changed.notified() => {}
                () = tokio::time::sleep(pause) => {}
                _ = turns.wait_for(|running| *running == 0), if wait == Some(ChoreWait::Reply) => {}
            }
        }
    }

    /// Does steps until no Chore is left, or until one must wait.
    pub async fn work(&self) -> Option<ChoreWait> {
        loop {
            let wait = match self.step().await {
                Ok(Worked::Step) => continue,
                Ok(Worked::Nothing) => None,
                Ok(Worked::Waits(wait)) => Some(wait),
                Err(error) => {
                    tracing::warn!(error = kind(&error), "a step of a chore could not be saved");
                    Some(ChoreWait::Retry)
                }
            };
            *self.waiting.lock().unwrap() = wait;
            return wait;
        }
    }

    /// Drops the step under way and keeps the next from starting while the hold lives.
    pub async fn hold(&self) -> ChoreHold<'_> {
        let interrupt = Interrupt::new(&self.interrupts);
        let working = self.working.lock().await;
        self.fetched.lock().unwrap().take();
        ChoreHold { _interrupt: interrupt, _working: working }
    }

    fn store(&self) -> &dyn ChoreStore {
        &*self.ports.chores
    }

    fn find(&self, id: ChoreId) -> Result<Option<Chore>, StoreError> {
        // shortcut: reads every Chore to find one; add a query by id when a user has thousands.
        Ok(self.store().chores()?.into_iter().find(|chore| chore.id == id))
    }

    /// The Chore that works, else the one that waits longest.
    fn active(&self) -> Result<Option<Chore>, StoreError> {
        let chores = self.store().chores()?;
        let first = |state| chores.iter().find(|chore| chore.state == state);
        Ok(first(ChoreState::Working).or_else(|| first(ChoreState::Waiting)).cloned())
    }

    async fn step(&self) -> Result<Worked, StoreError> {
        let _working = self.working.lock().await;
        let Some(mut chore) = self.active()? else { return Ok(Worked::Nothing) };
        if !self.settings.get().chore.enabled {
            return Ok(Worked::Waits(ChoreWait::Off));
        }
        if *self.turns.borrow() > 0 {
            return Ok(Worked::Waits(ChoreWait::Reply));
        }
        // It works again, so the card no longer says what it waited for.
        *self.waiting.lock().unwrap() = None;
        if chore.state == ChoreState::Waiting {
            chore.state = ChoreState::Working;
            // Read again: a Chore that waits is stopped without the `working` lock.
            let waits = in_transaction(self.ports.transactions.as_ref(), || {
                let waits = self.find(chore.id)?.is_some_and(|stored| stored.state == ChoreState::Waiting);
                if waits {
                    self.store().save_chore(&chore)?;
                }
                Ok(waits)
            })?;
            if !waits {
                return Ok(Worked::Step);
            }
        }
        let mut steps = self.store().chore_steps(chore.id)?;
        match next(&steps, chore.worked_ms) {
            Next::Do(at) => return self.perform(chore, steps, at).await,
            Next::Close(closed, state) => {
                closed.into_iter().for_each(|at| steps[at].state = state);
                self.store().save_steps(chore.id, &steps)?;
            }
            Next::Plan(actions) => self.store().save_steps(chore.id, &planned(steps.len(), actions))?,
            Next::End(state) => self.end(chore, state)?,
        }
        Ok(Worked::Step)
    }

    /// Does one step. The try is saved before it starts and what came out after it ends, with the steps it leads to
    /// in the same write, so a restart in between does this step again and no other.
    async fn perform(
        &self,
        mut chore: Chore,
        mut steps: Vec<ChoreStep>,
        at: usize,
    ) -> Result<Worked, StoreError> {
        steps[at].tries += 1;
        self.store().save_steps(chore.id, &steps[at..=at])?;
        let started = Instant::now();
        let done = self.outcome(&chore, &steps, at).await?;
        let ports = &self.ports;
        let done = in_transaction(ports.transactions.as_ref(), || {
            // Read again: the user may have erased a Disclosure meanwhile. That closed the step that made its call, and
            // what the model wrote from its passages is dropped and written again without them.
            let stored = self.store().chore_steps(chore.id)?;
            let writes = lookup(&steps[at].action).is_none();
            let done = if writes && passages(&stored) != passages(&steps) { Done::Dropped } else { done };
            let Some(mut step) = stored.get(at).filter(|step| step.state == StepState::Open).cloned() else {
                return Ok(done);
            };
            let mut changed = Vec::new();
            match &done {
                Done::With(outcome) => {
                    step.state = StepState::Done;
                    step.outcome = outcome.clone();
                }
                Done::Searches(actions) => {
                    step.state = StepState::Done;
                    changed = planned(stored.len(), actions.clone());
                }
                Done::Failed => {}
                Done::Waits(_) | Done::Dropped => step.tries -= 1,
            }
            changed.push(step);
            self.store().save_steps(chore.id, &changed)?;
            if !matches!(done, Done::Waits(_) | Done::Dropped) {
                // This clock stands still while the machine sleeps.
                chore.worked_ms += u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                self.store().save_chore(&chore)?;
            }
            Ok(done)
        })?;
        if !matches!(done, Done::Waits(_) | Done::Dropped) {
            self.fetched.lock().unwrap().take();
        }
        Ok(match done {
            Done::Failed => Worked::Waits(ChoreWait::Retry),
            Done::Waits(wait) => Worked::Waits(wait),
            _ => Worked::Step,
        })
    }

    async fn outcome(&self, chore: &Chore, steps: &[ChoreStep], at: usize) -> Result<Done, StoreError> {
        let room = Room { tokens: room(&self.settings), counter: &*self.tokens };
        let with = |outcome| Ok(Done::With(outcome));
        let action = &steps[at].action;
        match action {
            StepAction::Choose | StepAction::LookAgain => {
                let asked = match self.ask(&searches_prompt(&chore.question, steps, room)).await {
                    Ok(ChoreReply::Searches(asked)) => asked,
                    other => return Ok(not_done(other)),
                };
                let found = search_steps(chore, steps, &asked);
                if found.is_empty() && *action == StepAction::Choose {
                    return Ok(Done::Failed);
                }
                Ok(Done::Searches(found))
            }
            StepAction::Search { place, phrase } => match self.search(chore, action, place, phrase).await? {
                Some(hits) => with(Outcome { hits, ..Outcome::default() }),
                None => Ok(Done::Failed),
            },
            StepAction::Read(source) => {
                let step = (chore.id, at);
                let kept = self.fetched.lock().unwrap().take().filter(|fetched| fetched.step == step);
                let read = match kept {
                    Some(read) => read,
                    None => match self.fetch(chore, action, source).await? {
                        Some((text, truncated)) => Fetched { step, text, truncated },
                        None => return Ok(Done::Failed),
                    },
                };
                let (prompt, cut) = read_prompt(&chore.question, source, &read.text, room);
                match self.ask(&prompt).await {
                    Ok(ChoreReply::Passages(copied)) => with(Outcome {
                        passages: verified(&read.text, &copied),
                        cut: cut || read.truncated,
                        ..Outcome::default()
                    }),
                    other => {
                        *self.fetched.lock().unwrap() = Some(read);
                        Ok(not_done(other))
                    }
                }
            }
            StepAction::Points => {
                let (prompt, left_out) = points_prompt(&chore.question, steps, room);
                match self.ask(&prompt).await {
                    Ok(ChoreReply::Points(written)) => with(Outcome {
                        points: checked_points(steps, &written),
                        left_out,
                        ..Outcome::default()
                    }),
                    other => Ok(not_done(other)),
                }
            }
            StepAction::Summary => match self.ask(&summary_prompt(&chore.question, &points(steps))).await {
                Ok(ChoreReply::Summary(text)) if !text.trim().is_empty() => {
                    with(Outcome { summary: Some(text.trim().into()), ..Outcome::default() })
                }
                other => Ok(not_done(other)),
            },
        }
    }

    /// Asks the model, unless a turn or a stop comes first. Err: what the step came to instead.
    async fn ask(&self, prompt: &ChorePrompt) -> Result<ChoreReply, Done> {
        let (mut interrupts, mut turns) = (self.interrupts.subscribe(), self.turns.clone());
        let call = until_turn(&mut turns, self.ports.model.chore_step(prompt));
        match until_turn(&mut interrupts, call).await {
            None => Err(Done::Dropped),
            Some(None) => Err(Done::Waits(ChoreWait::Reply)),
            Some(Some(Ok(reply))) => Ok(reply),
            Some(Some(Err(ModelError::OutOfMemory { .. }))) => Err(Done::Waits(ChoreWait::Memory)),
            Some(Some(Err(error))) => {
                tracing::warn!(error = kind(&error), "the model did not do a step of a chore");
                // A model server that is down fails every step the same way, so the Chore waits for it.
                let down = self.ports.model.models().await.is_err();
                Err(if down { Done::Waits(ChoreWait::Model) } else { Done::Failed })
            }
        }
    }

    async fn search(
        &self,
        chore: &Chore,
        action: &StepAction,
        place: &str,
        phrase: &str,
    ) -> Result<Option<Vec<Source>>, StoreError> {
        if place == NOTES {
            return Ok(self.vault.search(phrase, HITS).map(|notes| {
                let source = |path: String| Source {
                    place: place.into(),
                    title: path.clone(),
                    id: path,
                    ..Source::default()
                };
                notes.into_iter().map(|note| source(note.path)).collect()
            }));
        }
        let Some(Value::Array(mails)) = self.send(chore, action).await? else { return Ok(None) };
        let hits = mails.iter().filter(|mail| !text_of(mail, "id").is_empty()).take(HITS);
        Ok(Some(
            hits.map(|mail| Source {
                place: place.into(),
                id: text_of(mail, "id"),
                title: text_of(mail, "subject"),
                from: sender_name(&text_of(mail, "from")),
                day: DateTime::parse_from_rfc2822(&text_of(mail, "date")).ok().map(|at| at.date_naive()),
            })
            .collect(),
        ))
    }

    /// The text of a note or a mail, and whether it was cut before it got here.
    async fn fetch(
        &self,
        chore: &Chore,
        action: &StepAction,
        source: &Source,
    ) -> Result<Option<(String, bool)>, StoreError> {
        if source.place == NOTES {
            let note = self.vault.read_text(&source.id);
            return Ok(note.map(|note| (format!("Note: {}\n\n{}", source.id, note.text), note.truncated)));
        }
        Ok(self.send(chore, action).await?.filter(Value::is_object).map(|mail| {
            let text = format!(
                "From: {}\nTo: {}\nDate: {}\nSubject: {}\n\n{}",
                text_of(&mail, "from"),
                text_of(&mail, "to"),
                text_of(&mail, "date"),
                text_of(&mail, "subject"),
                text_of(&mail, "body")
            );
            (text, mail["truncated"].as_bool().unwrap_or(false))
        }))
    }

    async fn send(&self, chore: &Chore, action: &StepAction) -> Result<Option<Value>, StoreError> {
        let Some((account, tool, arguments)) = lookup(action) else { return Ok(None) };
        let answered = self.outbound.send_chore_lookup(chore, account, tool, &arguments).await?;
        Ok(answered.and_then(|answered| serde_json::from_str(&answered).ok()))
    }

    /// Posts the answer in the Session and ends the Chore, in one write. The passages it quotes hang on the answer as
    /// Connector content (ADR 0020). No Extraction runs over it: it holds other people's words, not the user's.
    fn end(&self, mut chore: Chore, state: ChoreState) -> Result<(), StoreError> {
        let ports = &self.ports;
        in_transaction(ports.transactions.as_ref(), || {
            let steps = self.store().chore_steps(chore.id)?;
            let now = ports.clock.now();
            let accounts = self.mail.accounts();
            let name = |id: &str| {
                accounts.iter().find(|account| account.id == id).map_or(id.into(), |a| a.name.clone())
            };
            let reply = AssistantMessage {
                id: chore.reply_id,
                authored_at: now,
                text: answer(&chore, &steps, state, &name),
                answers: Vec::new(),
                recalled: Vec::new(),
            };
            ports.sessions.append_reply(&chore.session_id, &reply, &exchanges(&steps, state))?;
            ports.sessions.extraction_done(reply.id)?;
            chore.state = state;
            chore.ended_at = Some(now);
            self.store().save_chore(&chore)
        })?;
        self.fetched.lock().unwrap().take_if(|fetched| fetched.step.0 == chore.id);
        tracing::info!(chore = %chore.id, state = state.name(), "a chore ended");
        Ok(())
    }

    fn view(&self, chore: Chore) -> Result<ChoreView, StoreError> {
        let waiting = match self.active()? {
            _ if !chore.state.is_active() => None,
            Some(active) if active.id != chore.id => Some(ChoreWait::Queue),
            _ => *self.waiting.lock().unwrap(),
        };
        Ok(ChoreView { steps: self.store().chore_steps(chore.id)?, chore, waiting })
    }

    /// The Session the answer goes to, a new one when none is named. One without a name or a Message of the user gets
    /// the question as its name, so the list of Sessions shows it.
    fn session(&self, new: &NewChore) -> Result<Result<SessionId, ChoreRefusal>, StoreError> {
        let sessions = &self.ports.sessions;
        let id = match &new.session_id {
            Some(id) => id.clone(),
            None => sessions.open(&Session::new(SessionId::mint(), self.ports.clock.now(), None))?,
        };
        let Some(session) = sessions.find(&id)? else { return Ok(Err(ChoreRefusal::UnknownSession)) };
        if session.is_closed() {
            return Ok(Err(ChoreRefusal::ClosedSession));
        }
        if session.title.is_none() && session.user_messages().next().is_none() {
            let title = pa_domain::vault::text(&new.question, MAX_TITLE);
            sessions.update(&id, &mut |session| session.title = Some(title.clone()))?;
        }
        Ok(Ok(id))
    }
}

fn text_of(mail: &Value, key: &str) -> String {
    mail[key].as_str().unwrap_or_default().to_string()
}

/// What a step came to when the model did not answer it. An answer in another shape than asked counts as failed.
fn not_done(answered: Result<ChoreReply, Done>) -> Done {
    answered.err().unwrap_or(Done::Failed)
}

fn planned(from: usize, actions: Vec<StepAction>) -> Vec<ChoreStep> {
    let step = |(n, action)| ChoreStep {
        position: from + n,
        action,
        state: StepState::Open,
        tries: 0,
        outcome: Outcome::default(),
    };
    actions.into_iter().enumerate().map(step).collect()
}

/// The passages the answer quotes, as the calls that read them: one for each note or mail.
fn exchanges(steps: &[ChoreStep], state: ChoreState) -> Vec<ToolExchange> {
    let saved = passages(steps);
    let mut read: Vec<(&Source, Vec<&str>)> = Vec::new();
    for at in quoted(steps, state) {
        let (source, passage) = saved[at];
        match read.iter_mut().find(|(seen, _)| *seen == source) {
            Some((_, texts)) => texts.push(passage),
            None => read.push((source, vec![passage])),
        }
    }
    read.into_iter()
        .enumerate()
        .filter_map(|(n, (source, texts))| {
            let action = StepAction::Read(source.clone());
            let (place, tool, arguments) = lookup(&action)?;
            Some(ToolExchange {
                call: ToolCall { id: format!("chore-{}", n + 1), name: format!("{place}_{tool}"), arguments },
                result: wrap_connector_content(place, tool, &texts.join("\n\n")),
                connector_content: true,
                links: Vec::new(),
            })
        })
        .collect()
}

#[async_trait]
impl Chores for ChoreService {
    async fn places(&self) -> ChorePlaces {
        ChorePlaces {
            on: self.settings.get().chore.enabled,
            notes: self.vault.in_use().is_some(),
            accounts: self.mail.accounts().into_iter().map(|account| (account.id, account.name)).collect(),
        }
    }

    async fn start(&self, new: NewChore) -> Result<Result<ChoreView, ChoreRefusal>, StoreError> {
        let places = self.places().await;
        if !places.on {
            return Ok(Err(ChoreRefusal::Off));
        }
        let question = new.question.trim().to_string();
        if question.is_empty() || question.chars().count() > MAX_QUESTION {
            return Ok(Err(ChoreRefusal::Question));
        }
        let mut accounts = new.accounts.clone();
        accounts.sort();
        accounts.dedup();
        let connected = accounts.iter().all(|account| places.accounts.iter().any(|(id, _)| id == account));
        if (!new.notes && accounts.is_empty()) || (new.notes && !places.notes) || !connected {
            return Ok(Err(ChoreRefusal::Places));
        }
        let chore = in_transaction(self.ports.transactions.as_ref(), || {
            let session_id = match self.session(&new)? {
                Ok(id) => id,
                Err(refusal) => return Ok(Err(refusal)),
            };
            let chore = Chore {
                id: ChoreId::mint(),
                session_id,
                reply_id: MessageId::mint(),
                approval_id: ApprovalId::mint(),
                question,
                notes: new.notes,
                accounts,
                state: ChoreState::Waiting,
                worked_ms: 0,
                created_at: self.ports.clock.now(),
                ended_at: None,
            };
            self.store().save_chore(&chore)?;
            Ok(Ok(chore))
        })?;
        let chore = match chore {
            Ok(chore) => chore,
            Err(refusal) => return Ok(Err(refusal)),
        };
        tracing::info!(chore = %chore.id, session = %chore.session_id, "a chore was started");
        self.changed.notify_one();
        self.view(chore).map(Ok)
    }

    async fn of_session(&self, id: &SessionId) -> Result<Option<Vec<ChoreView>>, StoreError> {
        if self.ports.sessions.find(id)?.is_none() {
            return Ok(None);
        }
        let chores = self.store().chores()?.into_iter().filter(|chore| chore.session_id == *id);
        chores.map(|chore| self.view(chore)).collect::<Result<_, _>>().map(Some)
    }

    async fn stop(&self, id: ChoreId) -> Result<Option<ChoreView>, StoreError> {
        // Only the Chore that works has a step to drop. One that waits ends at once, and not after the other's step.
        let works = in_transaction(self.ports.transactions.as_ref(), || match self.find(id)? {
            Some(chore) if chore.state == ChoreState::Waiting => {
                self.end(chore, ChoreState::Stopped)?;
                Ok(false)
            }
            found => Ok(found.is_some_and(|chore| chore.state == ChoreState::Working)),
        })?;
        if works {
            let _interrupt = Interrupt::new(&self.interrupts);
            let _working = self.working.lock().await;
            if let Some(chore) = self.find(id)?.filter(|chore| chore.state.is_active()) {
                self.end(chore, ChoreState::Stopped)?;
            }
        }
        self.changed.notify_one();
        self.find(id)?.map(|chore| self.view(chore)).transpose()
    }
}
