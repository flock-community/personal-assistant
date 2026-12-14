//! Scheduled tasks as a Feature (ADR 0040, ADR 0069, ADR 0079): the built-in Round, which writes the assistant a brief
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
use pa_application::port::inbound::{HarnessSettings, NewScheduledTask, RoundRun, Rounds};
use pa_application::port::outbound::StoreError;
use pa_domain::round::{GMAIL, OFF_THE_LIST, RoundOutcome, Skip, Trigger};

/// The keys of a task's prompt and switch, followed by its id.
const PROMPT: &str = "task:";
const SWITCH: &str = "task-on:";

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
                      give it, such as a reminder. A task never acts."
                .into(),
            group: FeatureGroup::Local,
            overview: include_str!("rounds/overview.md").into(),
            surfaces: vec![
                "The latest developments, read in your next conversation".into(),
                "A new conversation for each run of your own tasks".into(),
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
                    "A task reads what a Round reads. It asks Gmail only when you let it read Gmail, and then only \
                     for the inbox or the query you wrote.",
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
            .setting(Setting::new("rounds.max_round_seconds", "Stop a Round after").unit("seconds"));
        Self { settings, rounds }
    }
}

/// Why a Round did not run, as the client words it.
fn skipped(skip: Skip) -> &'static str {
    match skip {
        Skip::Turn => "No Round ran: a reply is running.",
        Skip::Memory => "No Round ran: the model server is out of memory.",
        Skip::NoSource => "No Round ran: there is nothing to read, no Vault, calendar or mail.",
        Skip::Running => "No Round ran: a Round is already running.",
        Skip::Quiet => "No Round ran: it is in the quiet hours.",
        Skip::Off | Skip::NotIdle | Skip::NotDue => "No Round ran.",
    }
}

/// Why a task did not run now. Only a turn, the memory, a run under way and Gmail can stop a run now.
fn task_skipped(skip: Skip) -> &'static str {
    match skip {
        Skip::Turn => "The task did not run: a reply is running.",
        Skip::Memory => "The task did not run: the model server is out of memory.",
        Skip::NoSource => "The task did not run: Gmail is not connected.",
        Skip::Running => "The task did not run: a Round or a task is already running.",
        Skip::Off | Skip::Quiet | Skip::NotIdle | Skip::NotDue => "The task did not run.",
    }
}

/// Why a run now posted no Message.
fn ran_without_message(outcome: RoundOutcome) -> &'static str {
    match outcome {
        RoundOutcome::Unchanged => "The task ran: there is no new mail for its query.",
        RoundOutcome::Nothing => "The task ran, and the model wrote nothing.",
        RoundOutcome::Yielded => "The task stopped: a reply started.",
        RoundOutcome::Expired => "The task stopped: it ran out of time.",
        RoundOutcome::Failed | RoundOutcome::Briefed => "The task failed.",
    }
}

fn busy() -> Outcome {
    Err(Refusal::Conflict {
        code: "task-running".into(),
        reason: "A Round or a task is running. Try again when it is done.".into(),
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

/// The form for a new task. It starts empty each time: a save that holds a prompt creates the task.
fn task_form() -> Vec<Field> {
    let at = ["once", "hourly", "daily", "weekly"];
    vec![
        Field::new("task.prompt", "What it does", FieldKind::LongText)
            .value("")
            .note("In your words, such as: Remind me to call the garage."),
        Field::new("task.trigger", "Runs", FieldKind::Choice)
            .value("once")
            .options(TRIGGERS.iter().map(|(value, label)| FieldOption::new(*value, *label)).collect()),
        Field::new("task.at", "At", FieldKind::Text)
            .value("")
            .note("Your time, as 2026-12-17 09:00. A repeating task without one runs first now.")
            .shown_when("task.trigger", &at),
        Field::new("task.query", "Mail query", FieldKind::Text)
            .value("")
            .note("The Gmail query, such as from:school.nl.")
            .shown_when("task.trigger", &["mail"]),
        Field::new("task.wait_for_idle", "Wait until you are idle", FieldKind::Switch).value("true"),
        Field::new("task.scope", "May read", FieldKind::Multi).options(vec![
            FieldOption::new(GMAIL, "Gmail").note(
                "The inbox, or the query you wrote: senders, subjects and snippets. Nothing else is sent to Gmail.",
            ),
        ]),
    ]
    .into_iter()
    .map(|field| field.section(NEW_TASK))
    .collect()
}

fn invalid(key: &str, reason: &str) -> Refusal {
    Refusal::Invalid { key: key.into(), reason: reason.into() }
}

/// The new task the inputs describe, or why they do not.
fn new_task(inputs: &[&FieldInput]) -> Result<NewScheduledTask, Refusal> {
    let value = |key: &str| {
        inputs
            .iter()
            .find(|input| input.key == key)
            .and_then(|input| input.value.as_deref())
            .unwrap_or("")
            .trim()
    };
    let prompt = value("task.prompt");
    if prompt.is_empty() {
        return Err(invalid("task.prompt", "Say what the task does."));
    }
    let query = Some(value("task.query")).filter(|query| !query.is_empty());
    let trigger = match value("task.trigger") {
        "" => Trigger::Once,
        "mail" if query.is_none() => return Err(invalid("task.query", "Write the Gmail query to wait for.")),
        name => Trigger::from_name(name, query).ok_or_else(|| invalid("task.trigger", "Not a trigger."))?,
    };
    let at = match value("task.at") {
        "" if trigger == Trigger::Once => return Err(invalid("task.at", "Say when the task runs.")),
        "" => None,
        at => Some(
            NaiveDateTime::parse_from_str(at, "%Y-%m-%d %H:%M")
                .map_err(|_| invalid("task.at", "A time as 2026-12-17 09:00."))?,
        ),
    };
    let scope = inputs
        .iter()
        .find(|input| input.key == "task.scope")
        .and_then(|input| input.values.clone())
        .unwrap_or_default();
    if scope.iter().any(|connector| connector != GMAIL) {
        return Err(invalid("task.scope", "A task may read Gmail only."));
    }
    Ok(NewScheduledTask {
        prompt: prompt.into(),
        trigger,
        at,
        wait_for_idle: value("task.wait_for_idle") != "false",
        scope,
    })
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
                state.status = Some("Quiet hours now: no Round runs.".into());
            } else if let Some(last) = &status.last {
                state.status = Some("Last Round".into());
                state.status_at = Some(last.ended_at);
            } else {
                state.status = Some("No Round yet.".into());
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
            Action::new("run", "Run a Round now", ActionPlace::Settings)
                .note("Runs one now, also while Rounds are off or in the quiet hours. It still gives way to a reply.")
                .section(DEVELOPMENTS),
        );
        detail.fields.extend(task_form());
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
            let mut line = status.line;
            if let Some(last) = &status.last {
                line.push_str(&format!(" · last run: {}", last.outcome.name()));
            }
            detail.fields.push(
                Field::new(&format!("{SWITCH}{id}"), "On", FieldKind::Switch)
                    .value(status.task.enabled.to_string())
                    .note(line)
                    .section(&name),
            );
            detail.fields.push(
                Field::new(&format!("{PROMPT}{id}"), "What it does", FieldKind::LongText)
                    .value(&status.task.prompt)
                    .section(&name),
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
        let (edits, inputs): (Vec<&FieldInput>, Vec<&FieldInput>) =
            inputs.iter().partition(|input| input.key.starts_with(PROMPT) || input.key.starts_with(SWITCH));
        let (task, settings): (Vec<&FieldInput>, Vec<&FieldInput>) =
            inputs.into_iter().partition(|input| input.key.starts_with("task."));
        let tasks = self.rounds.tasks().await?;
        let mut changes = Vec::new();
        for edit in edits {
            let (id, prompt, on) = match (edit.key.strip_prefix(PROMPT), edit.key.strip_prefix(SWITCH)) {
                (Some(id), _) => (id, edit.value.as_deref().map(str::trim), None),
                (_, Some(id)) => (id, None, edit.value.as_deref().map(|on| on == "true")),
                _ => continue,
            };
            let Some(status) = tasks.iter().find(|status| status.task.id.to_string() == id) else {
                return Ok(Err(Refusal::UnknownField(edit.key.clone())));
            };
            if prompt == Some("") {
                return Ok(Err(invalid(&edit.key, "Say what the task does.")));
            }
            changes.push((status.task.id, prompt.map(String::from), on));
        }
        let task = if task.is_empty() {
            None
        } else {
            match new_task(&task) {
                Ok(task) => Some(task),
                Err(refusal) => return Ok(Err(refusal)),
            }
        };
        if !settings.is_empty() {
            let settings: Vec<FieldInput> = settings.into_iter().cloned().collect();
            if let Err(refusal) = self.settings.save(&settings).await? {
                return Ok(Err(refusal));
            }
        }
        for (id, prompt, on) in changes {
            if !self.rounds.edit_task(id, prompt, on).await? {
                return Ok(busy());
            }
        }
        if let Some(task) = task
            && self.rounds.add_task(task).await?.is_none()
        {
            return Ok(Err(invalid("task.at", "That time has passed.")));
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
                    reason: ran_without_message(run.outcome).into(),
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
