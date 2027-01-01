//! Scheduled tasks as a Feature (ADR 0040, ADR 0069, ADR 0080): the built-in Round, which writes the assistant a brief
//! while the user is idle, and the tasks the user writes. The switch and the Round's settings are Harness Settings;
//! this adds when the last Round ran, its brief, "Run now", and the user's tasks: a form for a new one, a line for
//! each with its last run, and "Run now" and Delete for each.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::NaiveDateTime;
use pa_application::feature::{
    Action, ActionPlace, Applies, Feature, FeatureDescription, FeatureDetail, FeatureGroup, Field,
    FieldInput, FieldKind, FieldOption, HarnessFeature, Media, Outcome, Reach, Refusal, Setting, Stage,
};
use pa_application::port::inbound::{
    HarnessSettings, NewScheduledTask, RoundRun, Rounds, TaskChange, TaskChanged, TaskSchedule, TaskStatus,
};
use pa_application::port::outbound::StoreError;
use pa_domain::round::{
    ASKS, GMAIL, MAX_TASK_NAME, MERGES, OFF_THE_LIST, RoundOutcome, Skip, TaskFailure, TaskRun, Trigger,
};

/// A part of a task: its key in the form for a new task, and the start of its key for a task that exists, which the
/// task's id follows.
#[derive(Clone, Copy)]
struct Part(&'static str, &'static str);

const NAME: Part = Part("task.name", "task-name:");
const PROMPT: Part = Part("task.prompt", "task:");
const TRIGGER: Part = Part("task.trigger", "task-trigger:");
const AT: Part = Part("task.at", "task-at:");
const QUERY: Part = Part("task.query", "task-query:");
const WAIT: Part = Part("task.wait_for_idle", "task-wait:");
const SCOPE: Part = Part("task.scope", "task-scope:");
const ACTS: Part = Part("task.acts", "task-acts:");
const SWITCH: &str = "task-on:";
const PARTS: [Part; 8] = [NAME, PROMPT, TRIGGER, AT, QUERY, WAIT, SCOPE, ACTS];

/// What a task may do beside writing a message, as the choice offers it, and what its scope then holds (ADR 0104).
const MAY_DO: [(&str, &str, &[&str]); 3] = [
    ("nothing", "Only write me a message", &[]),
    ("ask", "Ask me before each change", &[ASKS]),
    ("merge", "Merge safe sync conflicts itself, ask for the rest", &[ASKS, MERGES]),
];

impl Part {
    /// Its key in the form for a new task (`id` None) or for the task `id`.
    fn key(self, id: Option<&str>) -> String {
        id.map_or_else(|| self.0.to_string(), |id| format!("{}{id}", self.1))
    }
}

/// The task a key of a task that exists belongs to.
fn task_of(key: &str) -> Option<&str> {
    key.strip_prefix(SWITCH).or_else(|| PARTS.iter().find_map(|part| key.strip_prefix(part.1)))
}

pub const ID: &str = "rounds";

const QUIET: &str = "Quiet hours";
const DEVELOPMENTS: &str = "Latest developments · built-in task";
const NEW_TASK: &str = "New task";

pub struct RoundsFeature {
    settings: HarnessFeature,
    rounds: Arc<dyn Rounds>,
}

impl RoundsFeature {
    pub fn new(harness: Arc<dyn HarnessSettings>, rounds: Arc<dyn Rounds>) -> Self {
        let description = FeatureDescription {
            id: ID.into(),
            name: "Scheduled tasks".into(),
            summary: "While you are idle, the assistant writes itself a brief of what changed, and runs the tasks you \
                      give it, such as a reminder. A task changes your notes or tasks only as far as you let it."
                .into(),
            group: FeatureGroup::Local,
            overview: include_str!("rounds/overview.md").into(),
            surfaces: vec![
                "The latest developments, read in your next conversation".into(),
                "A new conversation for each run of your own tasks".into(),
                "Scheduled tasks in the menu, to write and run your tasks, while it is on".into(),
            ],
            requires: Vec::new(),
            reach: vec![
                Reach::new(
                    "Local only",
                    "Your changed Vault notes, their open checkboxes and the next day's calendar go to the model on \
                     this laptop, in the background.",
                ),
                Reach::new(
                    "Reads mail",
                    "Only with Read the newest inbox mails on: it asks Gmail for the inbox, and only the sender, \
                     subject and snippet or stored summary reach the model.",
                ),
                Reach::new(
                    "Your tasks",
                    "A task reads what Latest developments reads. It asks Gmail only when you let it read Gmail, and \
                     then only for the inbox or the query you wrote.",
                ),
                Reach::new(
                    "Changes notes",
                    "Only for a task you let act. Each change waits for your approval in its conversation, except a \
                     merge of a Syncthing conflict in which no line is lost, when you let the task do that itself.",
                ),
            ],
            crosses: false,
            applies: Applies::Live,
            icon: Some(Media {
                name: "icon.svg",
                content_type: "image/svg+xml",
                bytes: include_bytes!("rounds/icon.svg"),
                caption: "",
            }),
            screenshots: Vec::new(),
        };
        let settings = HarnessFeature::new(description, harness, "rounds.enabled")
            .setting(Setting::new("rounds.quiet_start", "Quiet from").unit("h"))
            .setting(Setting::new("rounds.quiet_end", "Quiet until").unit("h"))
            .setting(Setting::new("rounds.developments", "On"))
            .setting(Setting::new("rounds.sources.vault", "Read changed notes"))
            .setting(Setting::new("rounds.sources.note_tasks", "Read open checkboxes in notes"))
            .setting(Setting::new("rounds.sources.calendar", "Read the calendar"))
            .setting(
                Setting::new("rounds.sources.mail", "Read the newest inbox mails")
                    .note("Asks Gmail for the inbox in the background."),
            )
            .setting(Setting::new("rounds.interval_minutes", "Every").unit("minutes"))
            .setting(
                Setting::new("rounds.idle_minutes", "After you are idle for")
                    .unit("minutes")
                    .note("Also how long a task that waits until you are idle waits."),
            )
            .setting(Setting::new("rounds.lookback_hours", "Read notes changed in the last").unit("hours"))
            .setting(Setting::new("rounds.max_round_seconds", "Stop a run after").unit("seconds"));
        Self { settings, rounds }
    }
}

/// Why a Round did not run, as the client words it.
fn skipped(skip: Skip) -> &'static str {
    match skip {
        Skip::Turn => "Latest developments did not run: a reply is running.",
        Skip::Memory => "Latest developments did not run: the model server is out of memory.",
        Skip::NoSource => {
            "Latest developments did not run: there is nothing to read, no Vault, calendar or mail."
        }
        Skip::Running => "Latest developments did not run: a task is already running.",
        Skip::Quiet => "Latest developments did not run: it is in the quiet hours.",
        Skip::Off | Skip::NotIdle | Skip::NotDue => "Latest developments did not run.",
    }
}

/// Why a task did not run now. Only a turn, the memory, a run under way and Gmail can stop a run now.
fn task_skipped(skip: Skip) -> &'static str {
    match skip {
        Skip::Turn => "The task did not run: a reply is running.",
        Skip::Memory => "The task did not run: the model server is out of memory.",
        Skip::NoSource => "The task did not run: Gmail is not connected.",
        Skip::Running => "The task did not run: another task is already running.",
        Skip::Off | Skip::Quiet | Skip::NotIdle | Skip::NotDue => "The task did not run.",
    }
}

/// Why a run now posted no Message.
fn ran_without_message(run: &TaskRun) -> String {
    match run.outcome {
        RoundOutcome::Unchanged => "The task ran: there is no new mail for its query.".into(),
        RoundOutcome::Nothing => "The task ran, and the model wrote nothing.".into(),
        RoundOutcome::Yielded => "The task stopped: a reply started.".into(),
        RoundOutcome::Expired | RoundOutcome::Failed | RoundOutcome::Briefed => {
            format!("The task failed: {}.", why(run))
        }
    }
}

/// Why a run failed, in words that name a cause and nothing the run read.
fn why(run: &TaskRun) -> &'static str {
    match (run.outcome, run.failure) {
        (RoundOutcome::Expired, _) => "it ran out of time",
        (_, Some(TaskFailure::GaveWay)) => "it gave way to a reply 10 times in a row",
        (_, Some(TaskFailure::Model)) => "the model could not be reached or gave no usable answer",
        _ => "the model gave no answer",
    }
}

/// How the last run went, as the task's line ends: "failed: why" for a run that failed or ran out of time.
fn last_run(run: &TaskRun) -> String {
    match run.outcome {
        RoundOutcome::Failed | RoundOutcome::Expired => format!("last run: failed: {}", why(run)),
        outcome => format!("last run: {}", outcome.name()),
    }
}

fn busy() -> Outcome {
    Err(Refusal::Conflict {
        code: "task-running".into(),
        reason: "A task is running. Try again when it is done.".into(),
    })
}

const TRIGGERS: [(&str, &str); 6] = [
    ("once", "Once"),
    ("hourly", "Every hour"),
    ("daily", "Every day"),
    ("weekly", "Every week"),
    ("mail", "On a new mail"),
    ("developments", "On new Latest developments"),
];

/// The fields of a task: the form for a new one (`id` None), which starts empty each time, or those of the task `id`
/// with its values.
fn task_fields(id: Option<&str>, form: &TaskForm) -> Vec<Field> {
    let at = ["once", "hourly", "daily", "weekly"];
    let trigger = TRIGGER.key(id);
    vec![
        Field::new(&NAME.key(id), "Name (optional)", FieldKind::Text)
            .value(&form.name)
            .note("A few words to know it by. Without one, it goes by the start of what it does."),
        Field::new(&PROMPT.key(id), "What it does", FieldKind::LongText)
            .value(&form.prompt)
            .note("In your words, such as: Remind me to call the garage."),
        Field::new(&trigger, "Runs", FieldKind::Choice)
            .value(&form.trigger)
            .options(TRIGGERS.iter().map(|(value, label)| FieldOption::new(*value, *label)).collect()),
        Field::new(&AT.key(id), "At", FieldKind::Text)
            .value(&form.at)
            .note("Your time, as 2026-12-17 09:00. Without one, it first runs an hour, day or week from now.")
            .shown_when(&trigger, &at),
        Field::new(&QUERY.key(id), "Mail query", FieldKind::Text)
            .value(&form.query)
            .note("The Gmail query, such as from:school.nl.")
            .shown_when(&trigger, &["mail"]),
        Field::new(&WAIT.key(id), "Wait until you are idle", FieldKind::Switch)
            .value(form.wait.to_string())
            .note("Runs once you have been away for a while."),
        Field::new(&SCOPE.key(id), "May read", FieldKind::Multi).values(form.scope.clone()).options(vec![
            FieldOption::new(GMAIL, "Gmail").note(
                "The inbox, or the query you wrote: senders, subjects and snippets. Nothing else is sent to Gmail.",
            ),
        ]),
        Field::new(&ACTS.key(id), "May change", FieldKind::Choice)
            .value(&form.acts)
            .options(MAY_DO.iter().map(|(value, label, _)| FieldOption::new(*value, *label)).collect())
            .note(
                "Your notes and tasks. A safe merge keeps every line of both versions and moves the copy to .trash; \
                 a conflict with two versions of one line is not safe, so it asks.",
            ),
    ]
}

fn invalid(key: &str, reason: &str) -> Refusal {
    Refusal::Invalid { key: key.into(), reason: reason.into() }
}

/// A task as its fields hold it, before it is checked.
#[derive(Clone, PartialEq, Eq)]
struct TaskForm {
    name: String,
    prompt: String,
    trigger: String,
    at: String,
    query: String,
    wait: bool,
    /// The Connectors it may read.
    scope: Vec<String>,
    /// One of [`MAY_DO`].
    acts: String,
}

/// What a task form says, checked.
struct Checked {
    name: Option<String>,
    prompt: String,
    schedule: TaskSchedule,
    wait_for_idle: bool,
    scope: Vec<String>,
}

impl TaskForm {
    fn empty() -> Self {
        Self {
            name: String::new(),
            prompt: String::new(),
            trigger: "once".into(),
            at: String::new(),
            query: String::new(),
            wait: true,
            scope: Vec::new(),
            acts: MAY_DO[0].0.into(),
        }
    }

    fn of(status: &TaskStatus) -> Self {
        let task = &status.task;
        Self {
            name: task.name.clone().unwrap_or_default(),
            prompt: task.prompt.clone(),
            trigger: task.trigger.name().into(),
            at: status.next_local.map(|at| at.format(TIME).to_string()).unwrap_or_default(),
            query: match &task.trigger {
                Trigger::Mail(query) => query.clone(),
                _ => String::new(),
            },
            wait: task.wait_for_idle,
            scope: task
                .scope
                .iter()
                .filter(|held| ![ASKS, MERGES].contains(&held.as_str()))
                .cloned()
                .collect(),
            acts: if task.merges() {
                "merge"
            } else if task.asks() {
                "ask"
            } else {
                "nothing"
            }
            .into(),
        }
    }

    /// This form with what `inputs` say about the task `id` (or a new task, `id` None).
    fn with(mut self, inputs: &[FieldInput], id: Option<&str>) -> Self {
        for input in inputs {
            let value = input.value.as_deref().map(str::trim).unwrap_or("").to_string();
            match input.key.as_str() {
                key if key == NAME.key(id) => self.name = value,
                key if key == PROMPT.key(id) => self.prompt = value,
                key if key == TRIGGER.key(id) => self.trigger = value,
                key if key == AT.key(id) => self.at = value,
                key if key == QUERY.key(id) => self.query = value,
                key if key == WAIT.key(id) => self.wait = value != "false",
                key if key == ACTS.key(id) => self.acts = value,
                key if key == SCOPE.key(id) => self.scope = input.values.clone().unwrap_or_default(),
                _ => {}
            }
        }
        self
    }

    fn schedule_differs(&self, other: &Self) -> bool {
        (&self.trigger, &self.at, &self.query) != (&other.trigger, &other.at, &other.query)
    }

    /// The task the form describes, or why it does not describe one, keyed to the field to blame.
    fn check(&self, id: Option<&str>) -> Result<Checked, Refusal> {
        if self.name.chars().count() > MAX_TASK_NAME {
            return Err(invalid(&NAME.key(id), &format!("A name of at most {MAX_TASK_NAME} characters.")));
        }
        if self.prompt.is_empty() {
            return Err(invalid(&PROMPT.key(id), "Say what the task does."));
        }
        let query = Some(self.query.as_str()).filter(|query| !query.is_empty());
        let trigger = match self.trigger.as_str() {
            "" => Trigger::Once,
            "mail" if query.is_none() => {
                return Err(invalid(&QUERY.key(id), "Write the Gmail query to wait for."));
            }
            name => {
                Trigger::from_name(name, query).ok_or_else(|| invalid(&TRIGGER.key(id), "Not a trigger."))?
            }
        };
        let at = match self.at.as_str() {
            _ if matches!(trigger, Trigger::Mail(_) | Trigger::Developments) => None,
            "" if trigger == Trigger::Once => return Err(invalid(&AT.key(id), "Say when the task runs.")),
            "" => None,
            at => Some(
                NaiveDateTime::parse_from_str(at, TIME)
                    .map_err(|_| invalid(&AT.key(id), "A time as 2026-12-17 09:00."))?,
            ),
        };
        if self.scope.iter().any(|connector| connector != GMAIL) {
            return Err(invalid(&SCOPE.key(id), "A task may read Gmail only."));
        }
        let Some((_, _, acts)) = MAY_DO.iter().find(|(value, _, _)| *value == self.acts) else {
            return Err(invalid(&ACTS.key(id), "Not something a task may do."));
        };
        Ok(Checked {
            name: Some(self.name.clone()).filter(|name| !name.is_empty()),
            prompt: self.prompt.clone(),
            schedule: TaskSchedule { trigger, at },
            wait_for_idle: self.wait,
            scope: self.scope.iter().cloned().chain(acts.iter().map(|part| part.to_string())).collect(),
        })
    }
}

/// How a time on the user's clock is written in a task's fields.
const TIME: &str = "%Y-%m-%d %H:%M";

/// The change the inputs make to a task that exists, or why they do not make one. A built-in task changes only its
/// prompt and its switch.
fn task_change(status: &TaskStatus, inputs: &[FieldInput]) -> Result<TaskChange, Refusal> {
    let id = status.task.id.to_string();
    let id = Some(id.as_str());
    let enabled = inputs
        .iter()
        .find(|input| input.key == format!("{SWITCH}{}", status.task.id))
        .and_then(|input| input.value.as_deref())
        .map(|on| on == "true");
    let built_in = status.task.id == OFF_THE_LIST;
    if let Some(input) = inputs.iter().find(|input| {
        built_in
            && task_of(&input.key) == id
            && !input.key.starts_with(SWITCH)
            && !input.key.starts_with(PROMPT.1)
    }) {
        return Err(Refusal::UnknownField(input.key.clone()));
    }
    let before = TaskForm::of(status);
    let after = before.clone().with(inputs, id);
    let mut change =
        TaskChange { name: None, prompt: None, enabled, schedule: None, wait_for_idle: None, scope: None };
    if after == before {
        return Ok(change);
    }
    if after.prompt.is_empty() {
        return Err(invalid(&PROMPT.key(id), "Say what the task does."));
    }
    let checked = if built_in {
        return Ok(TaskChange { prompt: Some(after.prompt), ..change });
    } else if after.schedule_differs(&before) {
        after.check(id)?
    } else {
        // An unchanged schedule is not checked again: a one-off that ran has no time left to check.
        TaskForm { trigger: "daily".into(), at: String::new(), ..after.clone() }.check(id)?
    };
    change.name = (after.name != before.name).then_some(checked.name);
    change.prompt = (after.prompt != before.prompt).then_some(checked.prompt);
    change.schedule = after.schedule_differs(&before).then_some(checked.schedule);
    change.wait_for_idle = (after.wait != before.wait).then_some(checked.wait_for_idle);
    change.scope = ((&after.scope, &after.acts) != (&before.scope, &before.acts)).then_some(checked.scope);
    Ok(change)
}

#[async_trait]
impl Feature for RoundsFeature {
    fn description(&self) -> &FeatureDescription {
        self.settings.description()
    }

    async fn detail(&self) -> Result<FeatureDetail, StoreError> {
        let mut detail = self.settings.detail().await?;
        let status = self.rounds.status().await?;
        let state = &mut detail.state;
        if state.stage == Stage::Ready && state.status.is_none() {
            if state.on && status.quiet {
                state.status = Some("Quiet hours now: no task runs.".into());
            } else if let Some(last) = &status.last {
                state.status = Some("Latest developments last looked".into());
                state.status_at = Some(last.ended_at);
            } else {
                state.status = Some("No Latest developments yet.".into());
            }
        }
        for field in &mut detail.fields {
            field.section =
                Some(if field.key.starts_with("rounds.quiet_") { QUIET } else { DEVELOPMENTS }.into());
        }
        if let Some(brief) = &status.brief {
            let note = if status.brief_current {
                "The assistant reads this in your next conversation."
            } else {
                "Written on an earlier day: the assistant no longer reads it."
            };
            detail.fields.push(
                Field::new("brief", "Latest brief", FieldKind::Prose)
                    .value(brief.text.clone())
                    .note(note)
                    .section(DEVELOPMENTS),
            );
        }
        detail.actions.insert(
            0,
            Action::new("run", "Run now", ActionPlace::Settings)
                .note(
                    "Runs it now, also while Scheduled tasks are off or in the quiet hours. It still gives way to a \
                     reply.",
                )
                .section(DEVELOPMENTS),
        );
        detail
            .fields
            .extend(task_fields(None, &TaskForm::empty()).into_iter().map(|field| field.section(NEW_TASK)));
        let mut sections = vec![QUIET.to_string(), DEVELOPMENTS.into(), NEW_TASK.into()];
        for status in self.rounds.tasks().await? {
            let id = status.task.id.to_string();
            let mut name = status.task.title();
            if status.task.id == OFF_THE_LIST {
                name.push_str(" · built-in task");
            }
            // A section is saved on its own, so two tasks that start alike each keep theirs.
            let title = name.clone();
            for n in 2.. {
                if !sections.contains(&name) {
                    break;
                }
                name = format!("{title} ({n})");
            }
            sections.push(name.clone());
            let mut line = status.line.clone();
            if let Some(last) = &status.last {
                line.push_str(&format!(" · {}", last_run(last)));
            }
            detail.fields.push(
                Field::new(&format!("{SWITCH}{id}"), "On", FieldKind::Switch)
                    .value(status.task.enabled.to_string())
                    .note(line)
                    .section(&name),
            );
            let fields = task_fields(Some(&id), &TaskForm::of(&status));
            let built_in = status.task.id == OFF_THE_LIST;
            detail.fields.extend(
                fields
                    .into_iter()
                    .filter(|field| !built_in || field.key.starts_with(PROMPT.1))
                    .map(|field| field.section(&name)),
            );
            detail
                .actions
                .push(Action::new("run-task", "Run now", ActionPlace::Settings).argument(&id).section(&name));
            if status.task.id != OFF_THE_LIST {
                detail.actions.push(
                    Action::new("delete-task", "Delete", ActionPlace::Settings)
                        .argument(&id)
                        .confirm(format!(
                            "Delete \"{}\" and its runs? The conversations it wrote stay.",
                            status.task.title()
                        ))
                        .section(&name),
                );
            }
        }
        Ok(detail)
    }

    async fn switch(&self, on: bool) -> Result<Outcome, StoreError> {
        self.settings.switch(on).await
    }

    async fn save(&self, inputs: &[FieldInput]) -> Result<Outcome, StoreError> {
        let (edits, inputs): (Vec<FieldInput>, Vec<FieldInput>) =
            inputs.iter().cloned().partition(|input| task_of(&input.key).is_some());
        let (task, settings): (Vec<FieldInput>, Vec<FieldInput>) =
            inputs.into_iter().partition(|input| input.key.starts_with("task."));
        let tasks = self.rounds.tasks().await?;
        let mut changes = Vec::new();
        for edit in &edits {
            let Some(status) =
                task_of(&edit.key).and_then(|id| tasks.iter().find(|s| s.task.id.to_string() == id))
            else {
                return Ok(Err(Refusal::UnknownField(edit.key.clone())));
            };
            if changes.iter().any(|(id, _)| *id == status.task.id) {
                continue;
            }
            match task_change(status, &edits) {
                Ok(change) => changes.push((status.task.id, change)),
                Err(refusal) => return Ok(Err(refusal)),
            }
        }
        let task = if task.is_empty() {
            None
        } else {
            match TaskForm::empty().with(&task, None).check(None) {
                Ok(task) => Some(task),
                Err(refusal) => return Ok(Err(refusal)),
            }
        };
        if !settings.is_empty()
            && let Err(refusal) = self.settings.save(&settings).await?
        {
            return Ok(Err(refusal));
        }
        for (id, change) in changes {
            match self.rounds.change_task(id, change).await? {
                TaskChanged::Changed => {}
                TaskChanged::Busy => return Ok(busy()),
                TaskChanged::Passed => {
                    return Ok(Err(invalid(&AT.key(Some(&id.to_string())), "That time has passed.")));
                }
            }
        }
        if let Some(task) = task {
            let new = NewScheduledTask {
                name: task.name,
                prompt: task.prompt,
                trigger: task.schedule.trigger,
                at: task.schedule.at,
                wait_for_idle: task.wait_for_idle,
                scope: task.scope,
            };
            if self.rounds.add_task(new).await?.is_none() {
                return Ok(Err(invalid(&AT.key(None), "That time has passed.")));
            }
        }
        Ok(Ok(()))
    }

    async fn set_secret(&self, key: &str, value: &str) -> Result<Outcome, StoreError> {
        self.settings.set_secret(key, value).await
    }

    async fn remove_secret(&self, key: &str) -> Result<Outcome, StoreError> {
        self.settings.remove_secret(key).await
    }

    async fn act(&self, action: &str, argument: Option<&str>) -> Result<Outcome, StoreError> {
        if action == "run-task" || action == "delete-task" {
            let tasks = self.rounds.tasks().await?;
            let Some(task) =
                tasks.iter().find(|status| Some(status.task.id.to_string().as_str()) == argument)
            else {
                return Ok(Err(Refusal::Conflict {
                    code: "task-gone".into(),
                    reason: "The task is gone.".into(),
                }));
            };
            if action == "delete-task" {
                if task.task.id == OFF_THE_LIST {
                    return Ok(Err(Refusal::Conflict {
                        code: "task-built-in".into(),
                        reason: "The built-in task cannot be deleted. Switch it off instead.".into(),
                    }));
                }
                return Ok(if self.rounds.delete_task(task.task.id).await? { Ok(()) } else { busy() });
            }
            return Ok(match self.rounds.run_task(task.task.id).await? {
                None => {
                    Err(Refusal::Conflict { code: "task-gone".into(), reason: "The task is gone.".into() })
                }
                Some(Ok(run)) if run.outcome == RoundOutcome::Briefed => Ok(()),
                Some(Ok(run)) => Err(Refusal::Conflict {
                    code: format!("task-{}", run.outcome.name()),
                    reason: ran_without_message(&run),
                }),
                Some(Err(skip)) => Err(Refusal::Conflict {
                    code: format!("task-{}", skip.name()),
                    reason: task_skipped(skip).into(),
                }),
            });
        }
        if action != "run" {
            return self.settings.act(action, argument).await;
        }
        Ok(match self.rounds.run().await? {
            RoundRun::Ran(_) => Ok(()),
            RoundRun::Skipped(skip) => Err(Refusal::Conflict {
                code: format!("round-{}", skip.name()),
                reason: skipped(skip).into(),
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Utc};
    use pa_domain::model::ScheduledTaskId;
    use pa_domain::round::ScheduledTask;

    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn status(task: ScheduledTask) -> TaskStatus {
        TaskStatus {
            next_local: task.next_at.map(|at| at.naive_utc()),
            task,
            line: String::new(),
            last: None,
        }
    }

    fn daily() -> TaskStatus {
        status(ScheduledTask {
            id: ScheduledTaskId::mint(),
            prompt: "Call the garage".into(),
            enabled: true,
            next_at: Some(at("2026-12-15T07:30:00Z")),
            ..ScheduledTask::off_the_list(at("2026-12-14T09:00:00Z"))
        })
    }

    fn input(part: Part, status: &TaskStatus, value: &str) -> FieldInput {
        FieldInput {
            key: part.key(Some(&status.task.id.to_string())),
            value: Some(value.into()),
            values: None,
        }
    }

    #[test]
    fn a_task_changes_only_what_its_inputs_change() {
        let task = daily();

        let change = task_change(&task, &[input(NAME, &task, "Garage"), input(WAIT, &task, "true")]).unwrap();

        assert_eq!(change.name, Some(Some("Garage".into())));
        assert_eq!((change.prompt, change.schedule, change.wait_for_idle), (None, None, None));
    }

    #[test]
    fn a_new_schedule_is_checked_and_keyed_to_the_field_to_blame() {
        let task = daily();

        let schedule = task_change(&task, &[input(TRIGGER, &task, "weekly")]).unwrap().schedule.unwrap();
        assert_eq!(schedule.trigger, Trigger::Weekly);
        assert_eq!(schedule.at.map(|at| at.format(TIME).to_string()).as_deref(), Some("2026-12-15 07:30"));

        let refused = task_change(&task, &[input(TRIGGER, &task, "mail")]).unwrap_err();
        assert_eq!(
            refused,
            invalid(&QUERY.key(Some(&task.task.id.to_string())), "Write the Gmail query to wait for.")
        );
        let long = "x".repeat(MAX_TASK_NAME + 1);
        assert!(matches!(task_change(&task, &[input(NAME, &task, &long)]), Err(Refusal::Invalid { key, .. })
            if key == NAME.key(Some(&task.task.id.to_string()))));
    }

    #[test]
    fn a_one_off_that_ran_can_still_be_renamed() {
        let done = status(ScheduledTask { trigger: Trigger::Once, next_at: None, ..daily().task });

        let change = task_change(&done, &[input(NAME, &done, "Garage")]).unwrap();

        assert_eq!((change.name, change.schedule), (Some(Some("Garage".into())), None));
    }

    #[test]
    fn the_built_in_task_changes_only_its_prompt_and_its_switch() {
        let built_in = status(ScheduledTask::off_the_list(at("2026-12-14T09:00:00Z")));

        assert!(task_change(&built_in, &[input(PROMPT, &built_in, "Pick one")]).unwrap().prompt.is_some());
        assert!(matches!(
            task_change(&built_in, &[input(TRIGGER, &built_in, "weekly")]),
            Err(Refusal::UnknownField(_))
        ));
    }
}
