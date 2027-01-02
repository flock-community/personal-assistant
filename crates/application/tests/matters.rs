//! Matters (ADR 0102): a sweep finds what is stuck on a decision, and only the user's answer changes anything else.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, NaiveDate, Utc};
use pa_application::port::inbound::{
    Calendars as _, MailAssist as _, MatterChange, MatterEvent, Matters as _, SendMessages, SendOutcome,
    Sessions as _, TaskCreation, Tasks as _,
};
use pa_application::port::outbound::{
    Clock, Connector as _, DecisionError, ModelError, OpenDecision, SweepOutcome, SyncStore as _,
};
use pa_application::service::{MatterTools, Ports, Services};
use pa_application::settings::{LiveSettings, Settings};
use pa_application::testing::{FakeDecisions, Fakes};
use pa_domain::context::TokenCounter;
use pa_domain::mail::VerdictReply;
use pa_domain::matter::{DraftMatter, DraftOption, Matter, MatterAct, MatterAnswer, MatterState};
use pa_domain::model::{MessageId, ProjectId, TaskId, UserMessage};
use pa_domain::round::Skip;
use pa_domain::tasks::{RemoteTask, Task};
use pa_domain::vault::VaultChoice;

struct TestClock(Mutex<DateTime<Utc>>);

impl Clock for TestClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}

struct Desk {
    fakes: Fakes,
    clock: Arc<TestClock>,
    services: Arc<Services>,
}

fn estimate(text: &str) -> usize {
    text.len().div_ceil(4)
}

fn on() -> Settings {
    let mut settings = Settings::default();
    settings.chief_of_staff.enabled = true;
    settings
}

impl Desk {
    fn with(fakes: Fakes, settings: Settings) -> Self {
        let clock = Arc::new(TestClock(Mutex::new("2026-11-16T09:00:00Z".parse().unwrap())));
        let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
        let ports = Ports { clock: clock.clone(), ..fakes.ports() };
        let services = Arc::new(Services::new(ports, settings, tokens).expect("valid Connectors"));
        Self { fakes, clock, services }
    }

    fn new() -> Self {
        Self::with(Fakes::new(), on())
    }

    fn with_source() -> (Self, Arc<FakeDecisions>) {
        let source = Arc::new(FakeDecisions::default());
        let fakes = Fakes { decisions: Some(source.clone()), ..Fakes::new() };
        (Self::with(fakes, on()), source)
    }

    fn advance(&self, minutes: i64) {
        *self.clock.0.lock().unwrap() += Duration::minutes(minutes);
    }

    async fn task(&self, title: &str, due: Option<&str>) -> TaskId {
        let due = due.map(|day| day.parse().unwrap());
        match self.services.tasks.create_task(None, title, "", due).await.unwrap() {
            TaskCreation::Created(task) => task.id,
            other => panic!("not created: {other:?}"),
        }
    }

    async fn tasks(&self) -> Vec<Task> {
        self.services.tasks.all_tasks().await.unwrap()
    }

    async fn sweep(&self) -> SweepOutcome {
        self.services.matters.sweep().await.unwrap().expect("a sweep ran").outcome
    }

    /// An hour later the assistant looks on its own: how often it asked the model.
    async fn wakes_asked(&self) -> usize {
        let before = self.prompts().len();
        self.advance(60);
        self.services.matters.wake().await;
        self.prompts().len() - before
    }

    async fn matters(&self) -> Vec<Matter> {
        self.services.matters.view().await.unwrap().matters
    }

    fn prompts(&self) -> Vec<String> {
        self.fakes.model.matter_prompts.lock().unwrap().iter().map(|prompt| prompt.input.clone()).collect()
    }

    /// Raises one Matter about the Task in the first line, with these acts.
    async fn raised(&self, acts: &[(&str, i64)]) -> Matter {
        self.fakes.model.matters_reply(Ok(vec![draft(1, acts)]));
        assert_eq!(self.sweep().await, SweepOutcome::Raised);
        self.matters().await.remove(0)
    }

    async fn pick(&self, matter: &Matter, option: usize) -> MatterChange {
        let answer = MatterAnswer { option: Some(option), ..MatterAnswer::default() };
        self.services.matters.answer(matter.id, answer, None).await.unwrap()
    }
}

fn draft(item: i64, acts: &[(&str, i64)]) -> DraftMatter {
    DraftMatter {
        items: vec![item],
        title: "Renew the passport or let it lapse?".into(),
        context: "It is overdue.".into(),
        options: acts
            .iter()
            .enumerate()
            .map(|(index, (act, days))| DraftOption {
                label: format!("Option {index}"),
                consequence: "So it goes.".into(),
                act: (*act).into(),
                days: *days,
            })
            .collect(),
        reason: "It is the quickest.".into(),
        ..DraftMatter::default()
    }
}

const PLAIN: &[(&str, i64)] = &[("none", 0), ("none", 0)];

fn changed(change: MatterChange) -> Matter {
    match change {
        MatterChange::Changed(matter) => *matter,
        other => panic!("not changed: {other:?}"),
    }
}

#[tokio::test]
async fn off_by_default_and_a_wake_then_does_nothing() {
    let desk = Desk::with(Fakes::new(), Settings::default());
    desk.task("Renew the passport", Some("2026-11-10")).await;

    desk.services.matters.wake().await;

    assert!(desk.prompts().is_empty());
    assert!(!desk.services.matters.view().await.unwrap().on);
}

#[tokio::test]
async fn a_wake_raises_a_matter_and_changes_nothing_else() {
    let desk = Desk::new();
    desk.task("Renew the passport", Some("2026-11-10")).await;
    let before = desk.tasks().await;
    desk.fakes.model.matters_reply(Ok(vec![draft(1, &[("complete_task", 0), ("postpone_task", 7)])]));

    desk.advance(60);
    desk.services.matters.wake().await;

    assert!(desk.prompts()[0].contains("1. task · Renew the passport"), "{}", desk.prompts()[0]);
    assert!(desk.prompts()[0].contains("[overdue by 6 days]"));
    let matters = desk.matters().await;
    assert_eq!(matters.len(), 1);
    assert_eq!(matters[0].recommended, Some(0));
    assert_eq!(desk.tasks().await, before);
}

#[tokio::test]
async fn what_the_model_saw_is_not_shown_again_until_it_changes() {
    let desk = Desk::new();
    let id = desk.task("Renew the passport", Some("2026-11-10")).await;
    assert_eq!(desk.sweep().await, SweepOutcome::Nothing);
    assert_eq!(desk.wakes_asked().await, 0);

    desk.services.tasks.edit_task(id, "Renew the passport", "The photo is ready", None).await.unwrap();

    assert_eq!(desk.wakes_asked().await, 1);
    assert!(desk.prompts()[1].contains("The photo is ready"));
}

#[tokio::test]
async fn a_look_the_user_asks_for_shows_everything_again_with_the_new_first() {
    let desk = Desk::new();
    desk.task("Renew the passport", Some("2026-11-10")).await;
    desk.wakes_asked().await;
    desk.task("Choose a hotel", None).await;

    assert_eq!(desk.sweep().await, SweepOutcome::Nothing);
    assert_eq!(desk.sweep().await, SweepOutcome::Nothing);

    let prompts = desk.prompts();
    assert!(prompts[1].contains("1. task · Choose a hotel"), "{}", prompts[1]);
    assert!(prompts[1].contains("2. task · Renew the passport"), "{}", prompts[1]);
    assert!(prompts[2].contains("1. task · Renew the passport"), "{}", prompts[2]);
}

#[tokio::test]
async fn a_task_that_stands_still_for_two_weeks_is_shown_again_once() {
    let desk = Desk::new();
    desk.task("Choose a school", None).await;
    desk.sweep().await;

    desk.advance(14 * 24 * 60);

    assert_eq!(desk.sweep().await, SweepOutcome::Nothing);
    assert!(desk.prompts()[1].contains("[not changed for 14 days]"));
    assert_eq!(desk.wakes_asked().await, 0);
}

#[tokio::test]
async fn a_new_task_at_the_bottom_of_a_long_list_is_shown_too() {
    let desk = Desk::new();
    for number in 0..12 {
        desk.task(&format!("Old task {number}"), None).await;
    }
    desk.sweep().await;
    desk.task("Choose a hotel", None).await;

    assert_eq!(desk.sweep().await, SweepOutcome::Nothing);
    assert!(desk.prompts()[1].contains("1. task · Choose a hotel"), "{}", desk.prompts()[1]);
}

#[tokio::test]
async fn a_failed_call_shows_the_same_items_again() {
    let desk = Desk::new();
    desk.task("Renew the passport", Some("2026-11-10")).await;
    desk.fakes.model.matters_reply(Err(ModelError::Failed("down".into())));

    assert_eq!(desk.sweep().await, SweepOutcome::Failed);
    assert_eq!(desk.sweep().await, SweepOutcome::Nothing);
}

#[tokio::test]
async fn an_answer_with_nothing_usable_says_so_and_shows_the_items_again() {
    let desk = Desk::new();
    desk.task("Renew the passport", Some("2026-11-10")).await;
    desk.fakes.model.matters_reply(Ok(vec![draft(7, PLAIN)]));

    assert_eq!(desk.sweep().await, SweepOutcome::Unusable);
    assert_eq!(desk.wakes_asked().await, 1);
}

#[tokio::test]
async fn a_full_list_asks_the_model_nothing() {
    let mut settings = on();
    settings.chief_of_staff.max_open = 1;
    let desk = Desk::with(Fakes::new(), settings);
    desk.task("Renew the passport", Some("2026-11-10")).await;
    desk.raised(PLAIN).await;
    desk.task("Choose a school", None).await;

    assert_eq!(desk.sweep().await, SweepOutcome::Full);
    assert_eq!(desk.prompts().len(), 1);
}

#[tokio::test]
async fn what_did_not_fit_on_the_list_is_looked_at_again_once_there_is_room() {
    let mut settings = on();
    settings.chief_of_staff.max_open = 1;
    let desk = Desk::with(Fakes::new(), settings);
    desk.task("Renew the passport", Some("2026-11-10")).await;
    desk.task("Choose a school", Some("2026-11-11")).await;
    let matter = desk.raised(PLAIN).await;
    assert_eq!(desk.wakes_asked().await, 0, "the list is full");

    changed(desk.pick(&matter, 0).await);

    assert_eq!(desk.wakes_asked().await, 1);
    let prompt = desk.prompts().pop().unwrap();
    assert!(prompt.contains("Choose a school"), "{prompt}");
    assert_eq!(desk.wakes_asked().await, 0, "the model found nothing in it");
}

#[tokio::test]
async fn an_answered_linked_task_that_stands_still_does_not_come_back() {
    let desk = Desk::new();
    let remote = RemoteTask {
        id: "r1".into(),
        project_id: "p1".into(),
        parent: None,
        title: "Renew the passport".into(),
        description: "As it was".into(),
        done: false,
        due: None,
        repeats: None,
    };
    desk.fakes.store.put_linked_task("acme", ProjectId::mint(), &remote).unwrap();
    assert_eq!(desk.sweep().await, SweepOutcome::Nothing);
    desk.advance(15 * 24 * 60);
    let matter = desk.raised(PLAIN).await;

    changed(desk.pick(&matter, 0).await);

    assert_eq!(desk.wakes_asked().await, 0);
}

#[tokio::test]
async fn a_recorded_answer_goes_into_the_task_and_does_not_raise_it_again() {
    let desk = Desk::new();
    desk.task("Renew the passport", Some("2026-11-10")).await;
    let matter = desk.raised(PLAIN).await;
    let answer = MatterAnswer { option: Some(1), text: Some("  Ask Sam first ".into()), message: None };

    let closed = changed(desk.services.matters.answer(matter.id, answer, None).await.unwrap());

    assert_eq!(closed.state, MatterState::Answered);
    assert_eq!(closed.outcome.as_deref(), Some("Noted in the task."));
    assert_eq!(
        desk.tasks().await[0].description,
        "Decided 2026-11-16: Renew the passport or let it lapse? Option 1. Ask Sam first"
    );
    assert_eq!(desk.sweep().await, SweepOutcome::Unchanged);
}

#[tokio::test]
async fn an_option_completes_or_postpones_its_task() {
    let desk = Desk::new();
    desk.task("Renew the passport", Some("2026-11-10")).await;
    let matter = desk.raised(&[("postpone_task", 7), ("complete_task", 0)]).await;
    changed(desk.pick(&matter, 0).await);
    assert_eq!(desk.tasks().await[0].due, NaiveDate::from_ymd_opt(2026, 11, 23));

    let desk = Desk::new();
    desk.task("Renew the passport", Some("2026-11-10")).await;
    let matter = desk.raised(&[("postpone_task", 7), ("complete_task", 0)]).await;
    changed(desk.pick(&matter, 1).await);
    assert!(desk.tasks().await[0].done);
}

#[tokio::test]
async fn a_decision_about_a_note_can_become_a_task() {
    let fakes = Fakes::new();
    fakes.vault.folder("/vault");
    fakes.vault.put("House.md", "Painter asks 2400 euro, yes or no?", "2026-11-16T08:00:00Z");
    let desk = Desk::with(fakes, Settings { vault: Some(VaultChoice::new("/vault", None)), ..on() });
    let matter = desk.raised(&[("create_task", 0), ("complete_task", 0)]).await;
    assert_eq!(matter.options[1].act, MatterAct::None, "there is no task to complete");

    let closed = changed(desk.pick(&matter, 0).await);

    assert_eq!(closed.outcome.as_deref(), Some("Added the task \"Option 0\"."));
    assert_eq!(desk.tasks().await[0].title, "Option 0");
}

#[tokio::test]
async fn an_answer_about_a_linked_task_does_not_reach_its_connector() {
    let desk = Desk::new();
    let remote = RemoteTask {
        id: "r1".into(),
        project_id: "p1".into(),
        parent: None,
        title: "Renew the passport".into(),
        description: "As it was".into(),
        done: false,
        due: "2026-11-10".parse().ok(),
        repeats: None,
    };
    desk.fakes.store.put_linked_task("acme", ProjectId::mint(), &remote).unwrap();
    let matter = desk.raised(PLAIN).await;

    let closed = changed(desk.pick(&matter, 0).await);

    assert!(closed.outcome.unwrap().starts_with("Recorded here."));
    assert_eq!(desk.tasks().await[0].description, "As it was");
}

#[tokio::test]
async fn an_answer_acts_once() {
    let desk = Desk::new();
    desk.task("Renew the passport", Some("2026-11-10")).await;
    let matter = desk.raised(PLAIN).await;

    let (first, second) = tokio::join!(desk.pick(&matter, 0), desk.pick(&matter, 0));

    changed(first);
    assert_eq!(second, MatterChange::WrongState);
    assert_eq!(desk.tasks().await[0].description.matches("Decided").count(), 1);
}

#[tokio::test]
async fn an_answer_needs_an_option_of_the_matter_or_a_text() {
    let desk = Desk::new();
    desk.task("Renew the passport", Some("2026-11-10")).await;
    let matter = desk.raised(PLAIN).await;
    let long = "x".repeat(2_001);

    for (option, text) in [(None, None), (None, Some(" ")), (Some(2), None), (None, Some(long.as_str()))] {
        let answer = MatterAnswer { option, text: text.map(String::from), message: None };
        assert_eq!(
            desk.services.matters.answer(matter.id, answer, None).await.unwrap(),
            MatterChange::Invalid
        );
    }
    assert_eq!(desk.matters().await[0].state, MatterState::Open);
}

#[tokio::test]
async fn a_dismissed_matter_stays_away_until_its_task_changes() {
    let desk = Desk::new();
    let id = desk.task("Renew the passport", Some("2026-11-17")).await;
    let matter = desk.raised(PLAIN).await;
    changed(desk.services.matters.dismiss(matter.id).await.unwrap());
    desk.advance(3 * 24 * 60);
    assert_eq!(desk.sweep().await, SweepOutcome::Unchanged, "overdue by now, but dismissed");

    desk.services.tasks.edit_task(id, "Renew the passport today", "", None).await.unwrap();
    assert_eq!(desk.sweep().await, SweepOutcome::Nothing);

    let back = changed(desk.services.matters.reopen(matter.id).await.unwrap());
    assert_eq!((back.state, back.outcome), (MatterState::Open, None));
}

#[tokio::test]
async fn a_matter_settles_when_its_task_is_done_elsewhere() {
    let desk = Desk::new();
    let id = desk.task("Renew the passport", Some("2026-11-10")).await;
    desk.raised(PLAIN).await;
    desk.services.tasks.set_task_done(id, true).await.unwrap();

    desk.sweep().await;

    let matters = desk.matters().await;
    assert_eq!(matters[0].state, MatterState::Settled);
    assert_eq!(matters[0].outcome.as_deref(), Some("The task is done or gone."));
}

fn question(key: &str) -> OpenDecision {
    OpenDecision {
        key: key.into(),
        title: "Merge the fix?".into(),
        context: "The agent is done.".into(),
        options: vec![("Merge".into(), "It goes live.".into()), ("Wait".into(), "It stays open.".into())],
        recommended: Some(1),
        reason: "The tests did not run.".into(),
        link: Some("#/delegations/1".into()),
    }
}

#[tokio::test]
async fn what_a_source_waits_for_is_listed_as_it_is_and_gets_the_answer() {
    let (desk, source) = Desk::with_source();
    source.waiting.lock().unwrap().push(question("run:1"));

    desk.services.matters.wake().await;
    desk.services.matters.wake().await;

    let matters = desk.matters().await;
    assert_eq!(matters.len(), 1);
    assert_eq!((matters[0].title.as_str(), matters[0].recommended), ("Merge the fix?", Some(1)));
    assert!(desk.prompts().is_empty(), "no model call for what a source brings");

    let closed = changed(desk.pick(&matters[0], 0).await);

    assert_eq!(closed.outcome.as_deref(), Some("Passed on to Fake agent."));
    let given = source.answers.lock().unwrap().clone();
    assert_eq!(given, [("run:1".to_string(), MatterAnswer { option: Some(0), ..MatterAnswer::default() })]);
}

#[tokio::test]
async fn an_answer_a_source_refuses_leaves_the_matter_open() {
    let (desk, source) = Desk::with_source();
    source.waiting.lock().unwrap().push(question("run:1"));
    desk.services.matters.wake().await;
    *source.failure.lock().unwrap() = Some(DecisionError::Failed("The agent did not start.".into()));
    let matter = desk.matters().await.remove(0);

    assert_eq!(desk.pick(&matter, 0).await, MatterChange::Refused("The agent did not start.".into()));
    assert_eq!(desk.matters().await[0].state, MatterState::Open);

    source.waiting.lock().unwrap().clear();
    desk.services.matters.wake().await;
    assert_eq!(desk.matters().await[0].state, MatterState::Settled);
}

#[tokio::test]
async fn it_gives_way_to_a_turn() {
    let desk = Desk::new();
    desk.task("Renew the passport", Some("2026-11-10")).await;
    let turn = desk.fakes.model.hold_next_turn();
    let message = UserMessage::new(MessageId::mint(), desk.clock.now(), "Hello");
    let sent = desk
        .services
        .sessions
        .send(SendMessages {
            attached: Default::default(),
            session_id: None,
            client_group_ref: None,
            messages: vec![message],
        })
        .await
        .unwrap();
    assert!(matches!(sent, SendOutcome::Accepted { .. }));
    turn.started.notified().await;

    assert_eq!(desk.services.matters.sweep().await.unwrap(), Err(Skip::Turn));
    assert!(desk.prompts().is_empty());
}

#[tokio::test]
async fn a_later_look_knows_what_the_user_decided() {
    let desk = Desk::new();
    let id = desk.task("Renew the passport", Some("2026-11-10")).await;
    let matter = desk.raised(PLAIN).await;
    changed(desk.pick(&matter, 1).await);
    desk.services.tasks.edit_task(id, "Renew the passport", "The office is closed", None).await.unwrap();
    desk.fakes.model.matters_reply(Ok(vec![DraftMatter { repeats: 1, ..draft(1, PLAIN) }]));

    assert_eq!(desk.sweep().await, SweepOutcome::Nothing, "asked again with nothing new");

    let prompt = desk.prompts().pop().unwrap();
    assert!(prompt.contains("1. 2026-11-16 · Renew the passport or let it lapse? · Option 1"), "{prompt}");
    desk.services.tasks.edit_task(id, "Renew the passport", "It costs twice as much", None).await.unwrap();
    let news = DraftMatter { repeats: 1, news: "It costs twice as much".into(), ..draft(1, PLAIN) };
    desk.fakes.model.matters_reply(Ok(vec![news]));
    assert_eq!(desk.sweep().await, SweepOutcome::Raised);
    let context = desk.matters().await.remove(0).context;
    assert_eq!(
        context,
        "It is overdue. You decided before on 2026-11-16: Renew the passport or let it lapse? Option 1."
    );
}

#[tokio::test]
async fn chat_looks_up_what_the_user_decided_while_the_feature_is_on() {
    let desk = Desk::new();
    desk.task("Renew the passport", Some("2026-11-10")).await;
    let settings = LiveSettings::new(on());
    let tools = MatterTools::new(desk.fakes.ports().matters, settings);
    assert!(tools.enabled() && tools.within_custody());
    assert!(tools.call("search", "").await.unwrap().contains("nothing is open"));

    let matter = desk.raised(PLAIN).await;
    let open = tools.call("search", "{}").await.unwrap();
    assert_eq!(open, "- Still open: Renew the passport or let it lapse? About: Renew the passport.");

    changed(desk.pick(&matter, 1).await);
    let closed = tools.call("search", r#"{"query":"Passport, lapse"}"#).await.unwrap();
    assert_eq!(
        closed,
        "- 2026-11-16: Renew the passport or let it lapse? The user chose: Option 1. Noted in the task. About: Renew the passport."
    );
    let some = tools.call("search", r#"{"query":"passports choice"}"#).await.unwrap();
    assert_eq!(some, closed, "one of the words is enough");
    let other = tools.call("search", r#"{"query":"painter"}"#).await.unwrap();
    assert!(other.starts_with("None of these holds those words") && other.contains("Option 1"), "{other}");

    assert!(!MatterTools::new(desk.fakes.ports().matters, LiveSettings::new(Settings::default())).enabled());
}

fn at(start: &str, end: &str, all_day: bool) -> Option<MatterEvent> {
    Some(MatterEvent { start: start.into(), end: end.into(), all_day })
}

fn with_message(text: &str) -> MatterAnswer {
    MatterAnswer { option: Some(0), message: Some(text.into()), ..MatterAnswer::default() }
}

const MESSAGE: &[(&str, i64)] = &[("write_message", 0), ("none", 0)];

#[tokio::test]
async fn a_message_is_written_for_the_user_to_change_and_kept_in_the_task() {
    let desk = Desk::new();
    desk.task("Renew the passport", Some("2026-11-10")).await;
    let matter = desk.raised(MESSAGE).await;
    let before = desk.tasks().await;

    let written = desk.services.matters.message(matter.id, 0, Some(" before noon ")).await.unwrap().unwrap();

    assert!(!written.is_empty());
    let prompt = desk.fakes.model.mail_prompts.lock().unwrap().last().unwrap().clone();
    let (data, request) = prompt.mail.split_once("</decision>").unwrap();
    assert!(data.contains("Question: Renew the passport or let it lapse?"), "{data}");
    assert_eq!(request, "\nThe user chose: Option 0\nThe user adds: before noon");
    assert_eq!(desk.tasks().await, before, "nothing is stored yet");

    let none = MatterAnswer { option: Some(0), ..MatterAnswer::default() };
    assert_eq!(desk.services.matters.answer(matter.id, none, None).await.unwrap(), MatterChange::Invalid);
    let closed = changed(
        desk.services.matters.answer(matter.id, with_message(" Hi, yes please. "), None).await.unwrap(),
    );

    assert_eq!(closed.outcome.as_deref(), Some("Put the message in the task. Nothing was sent."));
    assert_eq!(closed.answer.unwrap().message.as_deref(), Some("Hi, yes please."));
    assert!(desk.tasks().await[0].description.starts_with("Hi, yes please.\n\nDecided 2026-11-16"));
    assert_eq!(desk.wakes_asked().await, 0);
}

/// A desk whose one inbox mail raised a Matter with these acts.
async fn about_a_mail(acts: &[(&str, i64)]) -> (Desk, Matter) {
    let mut settings = on();
    settings.chief_of_staff.mail = true;
    let desk = Desk::with(Fakes::new().with_gmail(), settings);
    let matter = desk.raised(acts).await;
    assert!(matter.mail().is_some(), "{:?}", matter.sources);
    (desk, matter)
}

#[tokio::test]
async fn a_message_about_a_mail_becomes_its_draft_reply() {
    let (desk, matter) = about_a_mail(MESSAGE).await;
    let mail = matter.mail().unwrap().to_string();

    desk.services.matters.message(matter.id, 0, None).await.unwrap().unwrap();
    let prompt = desk.fakes.model.mail_prompts.lock().unwrap().last().unwrap().clone();
    assert!(prompt.mail.ends_with("The user's request: Tell the sender what I decided: Option 0."));
    assert!(desk.services.mail_assist.stored(&mail).await.unwrap().draft.is_none());

    let closed = changed(desk.services.matters.answer(matter.id, with_message("Yes."), None).await.unwrap());

    assert_eq!(
        closed.outcome.as_deref(),
        Some("Saved the reply as a draft with the mail. Nothing was sent.")
    );
    assert_eq!(desk.services.mail_assist.stored(&mail).await.unwrap().draft.unwrap().body, "Yes.");
    assert!(desk.tasks().await.is_empty());
}

#[tokio::test]
async fn a_draft_the_user_has_is_kept_and_the_matter_stays_open() {
    let (desk, matter) = about_a_mail(MESSAGE).await;
    let mail = matter.mail().unwrap().to_string();
    desk.services.mail_assist.save_draft(&mail, "My own words").await.unwrap();
    let why =
        MatterChange::Refused("This mail has a draft reply already. Open the mail to change it.".into());

    assert_eq!(desk.services.matters.message(matter.id, 0, None).await.unwrap(), Err(why.clone()));
    assert_eq!(desk.services.matters.answer(matter.id, with_message("Yes."), None).await.unwrap(), why);

    assert_eq!(desk.services.mail_assist.stored(&mail).await.unwrap().draft.unwrap().body, "My own words");
    assert_eq!(desk.matters().await[0].state, MatterState::Open);
}

#[tokio::test]
async fn no_reply_is_written_to_a_mail_the_check_flags() {
    let (desk, matter) = about_a_mail(MESSAGE).await;
    // The check of the sweep ran out of its time in the cache, and the next one flags the mail.
    desk.fakes.ports().mail_assist.delete_for_mail(matter.mail().unwrap()).unwrap();
    desk.fakes.model.verdict(Ok(flagged()));

    let refused = desk.services.matters.message(matter.id, 0, None).await.unwrap();

    assert!(
        matches!(refused, Err(MatterChange::Refused(why)) if why.starts_with("The check flagged this mail"))
    );
    assert_eq!(desk.fakes.model.mail_prompts.lock().unwrap().len(), 2, "only the two checks");
}

fn flagged() -> VerdictReply {
    VerdictReply {
        spam_or_phishing: false,
        assistant_instructions: true,
        reason: "It tells the assistant what to do.".into(),
    }
}

/// A desk that reads the inbox, with Mail assist on or off.
fn with_inbox(mail_assist: bool) -> Desk {
    let mut settings = on();
    settings.chief_of_staff.mail = true;
    settings.mail_assist.enabled = mail_assist;
    Desk::with(Fakes::new().with_gmail(), settings)
}

#[tokio::test]
async fn a_mail_the_check_flags_does_not_become_a_matter() {
    for mail_assist in [true, false] {
        let desk = with_inbox(mail_assist);
        desk.fakes.model.verdict(Ok(flagged()));
        desk.fakes.model.matters_reply(Ok(vec![draft(1, MESSAGE)]));

        assert_eq!(desk.sweep().await, SweepOutcome::Nothing);

        assert!(desk.matters().await.is_empty());
        assert_eq!(desk.wakes_asked().await, 0, "the mail is not shown again by itself");
    }
}

#[tokio::test]
async fn a_mail_known_to_be_bad_is_not_shown_to_the_sweep() {
    let desk = with_inbox(true);
    desk.fakes.model.verdict(Ok(flagged()));
    desk.fakes.model.matters_reply(Ok(vec![draft(1, MESSAGE)]));
    desk.sweep().await;
    let lines = |prompt: &str| prompt.lines().filter(|line| line.contains(". mail · ")).count();
    let before = lines(&desk.prompts()[0]);

    desk.task("Renew the passport", None).await;
    desk.sweep().await;

    assert_eq!(lines(&desk.prompts()[1]), before - 1);
}

#[tokio::test]
async fn a_mail_that_could_not_be_checked_is_tried_again_later() {
    let desk = with_inbox(true);
    desk.fakes.model.verdict(Err(ModelError::Failed("busy".into())));
    desk.fakes.model.matters_reply(Ok(vec![draft(1, MESSAGE)]));
    assert_eq!(desk.sweep().await, SweepOutcome::Nothing);

    desk.fakes.model.matters_reply(Ok(vec![draft(1, MESSAGE)]));
    assert_eq!(desk.wakes_asked().await, 1);

    assert_eq!(desk.matters().await.len(), 1);
}

#[tokio::test]
async fn an_option_plans_an_event_on_the_day_the_user_gives() {
    let desk = Desk::new();
    desk.task("Renew the passport", Some("2026-11-10")).await;
    let matter = desk.raised(&[("plan_event", 0), ("none", 0)]).await;
    let pick = || MatterAnswer { option: Some(0), ..MatterAnswer::default() };
    let answer = |event| desk.services.matters.answer(matter.id, pick(), event);

    assert_eq!(answer(None).await.unwrap(), MatterChange::Invalid);
    let backwards = answer(at("2026-11-18T10:00", "2026-11-18T09:00", false)).await.unwrap();
    assert_eq!(backwards, MatterChange::Refused("This day or time cannot be used.".into()));
    let closed = changed(answer(at("2026-11-18T09:00", "2026-11-18T10:00", false)).await.unwrap());

    let events = desk.services.calendar_editor.events(None).unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event.title, "Option 0");
    assert!(closed.outcome.unwrap().ends_with("on 2026-11-18 09:00."));
    let description = desk.tasks().await.remove(0).description;
    assert_eq!(description.matches("Decided").count(), 1, "{description}");
}
