//! ADR 0100: Look into this. The user gives a question and ticks where to look; the program searches and reads in saved
//! steps, one model call at a time, and posts one answer with quotes that are in the sources.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use pa_application::port::inbound::{
    Approvals as _, ChoreRefusal, ChoreView, ChoreWait, Chores as _, ERASE_EVERYTHING_CONFIRMATION,
    Erase as _, HarnessSave, HarnessSettings as _, NewChore, SendMessages, Sessions as _, VaultSettings as _,
};
use pa_application::port::outbound::{
    ChoreStore, Connector, ConnectorError, DisclosureStore, ModelError, RoundStore as _,
};
use pa_application::service::Services;
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_domain::chore::{ChoreAsk, ChoreReply, ChoreState, Point, StepAction};
use pa_domain::connector::{ApprovalChoice, ConnectorTool, ToolKind};
use pa_domain::context::TokenCounter;
use pa_domain::model::{Message, MessageId, SessionId, UserMessage};
use serde_json::{Value, json};

const OAK: &str = "We go for the oak, as discussed.";
const WEEK: &str = "Installation starts Monday 8 February.";

/// A mail account that finds one mail with every search.
#[derive(Default)]
struct Mailbox {
    calls: Mutex<Vec<(String, String)>>,
    failing: AtomicBool,
}

impl Mailbox {
    fn made(&self, tool: &str) -> usize {
        self.calls.lock().unwrap().iter().filter(|(t, _)| t == tool).count()
    }
}

#[async_trait]
impl Connector for Mailbox {
    fn name(&self) -> &str {
        "gmail"
    }

    fn tools(&self) -> Vec<ConnectorTool> {
        ["search_messages", "get_message"]
            .map(|name| ConnectorTool {
                name: name.into(),
                description: String::new(),
                parameters_schema: "{}".into(),
                kind: ToolKind::Lookup,
                choices: vec![ApprovalChoice::Once],
            })
            .to_vec()
    }

    async fn call(&self, tool: &str, arguments: &str) -> Result<String, ConnectorError> {
        self.calls.lock().unwrap().push((tool.into(), arguments.into()));
        if self.failing.load(Ordering::SeqCst) {
            return Err(ConnectorError("fake failure".into()));
        }
        let mail = json!({"id": "m1", "from": "Peter <p@example.com>", "to": "me", "subject": "Kitchen",
            "date": "Thu, 12 Nov 2026 10:00:00 +0100", "body": format!("Hi,\n{OAK}"), "truncated": false});
        Ok(if tool == "search_messages" { Value::Array(vec![mail]) } else { mail }.to_string())
    }
}

struct Setup {
    fakes: Fakes,
    mailbox: Arc<Mailbox>,
    services: Arc<Services>,
}

/// The services as after a start of the backend, over what the fakes hold.
async fn started(fakes: &Fakes, mailbox: &Arc<Mailbox>) -> Arc<Services> {
    let tokens: Arc<dyn TokenCounter> = Arc::new(|text: &str| text.len() / 4);
    let mut ports = fakes.ports();
    ports.connectors.push(mailbox.clone());
    let services = Services::new(ports, Settings::default(), tokens).expect("valid Connectors");
    let on = [("chore.enabled".to_string(), "true".to_string())];
    assert!(matches!(services.harness.save(&on).await.unwrap(), HarnessSave::Saved(_)));
    services.vault.choose("/vault", None).await.unwrap();
    Arc::new(services)
}

async fn setup() -> Setup {
    let fakes = Fakes::new();
    fakes.vault.folder("/vault");
    fakes.vault.put("Projects/Kitchen.md", &format!("# Kitchen\n{WEEK}"), "2026-11-20T10:00:00Z");
    let mailbox = Arc::new(Mailbox::default());
    let services = started(&fakes, &mailbox).await;
    Setup { fakes, mailbox, services }
}

fn asked() -> NewChore {
    NewChore {
        session_id: None,
        question: "What did we agree about the kitchen?".into(),
        notes: true,
        accounts: vec!["gmail".into()],
    }
}

fn texts(texts: &[&str]) -> Vec<String> {
    texts.iter().map(ToString::to_string).collect()
}

/// The model's answers for one note and one mail, up to the points.
fn script_reading(fakes: &Fakes) {
    fakes.model.chore_reply(Ok(ChoreReply::Searches(texts(&["kitchen"]))));
    fakes.model.chore_reply(Ok(ChoreReply::Passages(texts(&[WEEK, "The sink is included."]))));
    fakes.model.chore_reply(Ok(ChoreReply::Passages(texts(&[OAK]))));
}

fn script_answer(fakes: &Fakes) {
    fakes.model.chore_reply(Ok(ChoreReply::Searches(Vec::new())));
    let point = |text: &str, n| Point { text: text.into(), passages: vec![n] };
    let points = vec![point("Delivery in week 6", 1), point("Oak worktops", 2), point("Made up", 7)];
    fakes.model.chore_reply(Ok(ChoreReply::Points(points)));
    fakes.model.chore_reply(Ok(ChoreReply::Summary("Oak, in week 6.".into())));
}

async fn start(services: &Services) -> ChoreView {
    services.chores.start(asked()).await.unwrap().expect("the chore started")
}

/// Works through the waits after a failed step, which take a few seconds in the backend.
async fn work(services: &Services) -> Option<ChoreWait> {
    loop {
        match services.chores.work().await {
            Some(ChoreWait::Retry) => {}
            other => return other,
        }
    }
}

async fn chore(services: &Services, id: &SessionId) -> ChoreView {
    services.chores.of_session(id).await.unwrap().expect("a session").remove(0)
}

async fn answer(services: &Services, id: &SessionId) -> String {
    let session = services.sessions.get(id).await.unwrap().unwrap().session;
    match session.messages.last() {
        Some(Message::Assistant(reply)) => reply.text.clone(),
        other => panic!("no answer: {other:?}"),
    }
}

#[tokio::test]
async fn a_question_gets_an_answer_with_quotes_from_the_notes_and_the_mail() {
    let Setup { fakes, services, .. } = setup().await;
    script_reading(&fakes);
    script_answer(&fakes);

    let view = start(&services).await;
    assert_eq!(view.chore.state, ChoreState::Waiting);
    assert_eq!(work(&services).await, None);

    let session = view.chore.session_id;
    assert_eq!(chore(&services, &session).await.chore.state, ChoreState::Finished);
    assert_eq!(
        answer(&services, &session).await,
        "You asked: What did we agree about the kitchen?\n\n\
         Oak, in week 6.\n\n\
         - Delivery in week 6: \"Installation starts Monday 8 February.\" (note Projects/Kitchen)\n\
         - Oak worktops: \"We go for the oak, as discussed.\" ([mail from Peter, 12 November 2026](#/mail/m1))\n\n\
         Searched the notes and Gmail with 1 search: \"kitchen\". Found 2, read 2."
    );
}

#[tokio::test]
async fn each_mail_call_is_disclosed_under_the_ticks_and_the_notes_are_not() {
    let Setup { fakes, services, .. } = setup().await;
    script_reading(&fakes);
    script_answer(&fakes);
    let view = start(&services).await;
    work(&services).await;

    let disclosures = DisclosureStore::all(&*fakes.store).unwrap();
    let mut tools: Vec<&str> = disclosures.iter().map(|d| d.tool.as_str()).collect();
    tools.sort_unstable();
    assert_eq!(tools, ["get_message", "search_messages"]);
    for disclosure in &disclosures {
        assert_eq!(disclosure.approval_id, view.chore.approval_id);
        assert_eq!(disclosure.reply_id, Some(view.chore.reply_id));
    }
}

#[tokio::test]
async fn the_answer_holds_its_passages_as_connector_content_and_no_extraction_runs_over_it() {
    let Setup { fakes, services, .. } = setup().await;
    script_reading(&fakes);
    script_answer(&fakes);
    start(&services).await;
    work(&services).await;

    let stored = fakes.store.stored_exchanges();
    assert_eq!(stored.len(), 2);
    assert!(stored.iter().all(|exchange| exchange.connector_content));
    assert_eq!(services.replies.resume_pending_extractions().unwrap(), 0);
}

#[tokio::test]
async fn the_session_is_listed_under_the_question() {
    let Setup { services, .. } = setup().await;
    start(&services).await;
    let listed = services.sessions.list().await.unwrap();
    assert_eq!(listed[0].title.as_deref(), Some("What did we agree about the kitchen?"));
}

#[tokio::test]
async fn after_a_restart_it_goes_on_and_does_no_finished_step_again() {
    let Setup { fakes, mailbox, services } = setup().await;
    script_reading(&fakes);
    let view = start(&services).await;
    fakes.model.chore_reply(Ok(ChoreReply::Searches(Vec::new())));
    // The backend stops while the model writes the points.
    let hold = fakes.model.hold_chore_step(ChoreAsk::Points);
    tokio::select! {
        _ = services.chores.work() => panic!("ended too early"),
        () = hold.started.notified() => {}
    }
    let before = fakes.store.chore_steps(view.chore.id).unwrap();
    assert_eq!(before.last().map(|s| (&s.action, s.tries)), Some((&StepAction::Points, 1)));
    let calls = mailbox.calls.lock().unwrap().len();
    let prompts = fakes.model.chore_prompts.lock().unwrap().len();

    let again = started(&fakes, &mailbox).await;
    let points = vec![Point { text: "Oak worktops".into(), passages: vec![2] }];
    fakes.model.chore_reply(Ok(ChoreReply::Points(points)));
    assert_eq!(work(&again).await, None);
    assert_eq!(mailbox.calls.lock().unwrap().len(), calls);
    let asks: Vec<ChoreAsk> =
        fakes.model.chore_prompts.lock().unwrap()[prompts..].iter().map(|prompt| prompt.ask).collect();
    assert_eq!(asks, [ChoreAsk::Points, ChoreAsk::Summary]);
    assert_eq!(chore(&again, &view.chore.session_id).await.chore.state, ChoreState::Finished);
}

#[tokio::test]
async fn a_step_that_keeps_failing_is_skipped_after_three_tries_and_named() {
    let Setup { fakes, mailbox, services } = setup().await;
    script_reading(&fakes);
    let view = services.chores.start(NewChore { notes: false, ..asked() }).await.unwrap().unwrap();
    mailbox.failing.store(true, Ordering::SeqCst);
    assert_eq!(work(&services).await, None);
    assert_eq!(mailbox.made("search_messages"), 3);
    // The one place the user ticked could not be searched.
    assert_eq!(chore(&services, &view.chore.session_id).await.chore.state, ChoreState::Failed);
    let answer = answer(&services, &view.chore.session_id).await;
    assert!(answer.contains("Could not search Gmail for \"kitchen\"."), "{answer}");
}

#[tokio::test]
async fn it_waits_without_using_a_try_while_the_model_server_is_down_or_full() {
    let Setup { fakes, services, .. } = setup().await;
    let view = start(&services).await;
    fakes.model.serve(Err("down".into()), false);
    for (error, wait) in [
        (ModelError::Failed("no answer".into()), ChoreWait::Model),
        (ModelError::OutOfMemory { model: None, model_gb: None, ceiling_gb: None }, ChoreWait::Memory),
    ] {
        fakes.model.chore_reply(Err(error));
        assert_eq!(work(&services).await, Some(wait));
        let now = chore(&services, &view.chore.session_id).await;
        assert_eq!((now.waiting, now.steps[0].tries), (Some(wait), 0));
    }

    let hold = fakes.model.hold_chore_step(ChoreAsk::Searches);
    let worker = tokio::spawn({
        let services = services.clone();
        async move { services.chores.work().await }
    });
    hold.started.notified().await;
    assert_eq!(chore(&services, &view.chore.session_id).await.waiting, None, "it works again");
    worker.abort();
}

#[tokio::test]
async fn stop_ends_it_during_a_step_with_the_quotes_found_so_far() {
    let Setup { fakes, services, .. } = setup().await;
    script_reading(&fakes);
    fakes.model.chore_reply(Ok(ChoreReply::Searches(Vec::new())));
    let hold = fakes.model.hold_chore_step(ChoreAsk::Points);
    let view = start(&services).await;
    let worker = tokio::spawn({
        let services = services.clone();
        async move { services.chores.work().await }
    });
    hold.started.notified().await;

    let stopped = services.chores.stop(view.chore.id).await.unwrap().unwrap();
    assert_eq!(stopped.chore.state, ChoreState::Stopped);
    assert_eq!(worker.await.unwrap(), None);
    let answer = answer(&services, &view.chore.session_id).await;
    assert!(answer.contains("You stopped this.") && answer.contains(WEEK), "{answer}");
}

#[tokio::test]
async fn a_second_chore_waits_its_turn() {
    let Setup { fakes, services, .. } = setup().await;
    let first = start(&services).await;
    let second = start(&services).await;
    assert_eq!(second.waiting, Some(ChoreWait::Queue));
    let hold = fakes.model.hold_chore_step(ChoreAsk::Searches);
    let worker = tokio::spawn({
        let services = services.clone();
        async move { work(&services).await }
    });
    hold.started.notified().await;
    assert_eq!(chore(&services, &first.chore.session_id).await.chore.state, ChoreState::Working);
    assert_eq!(chore(&services, &second.chore.session_id).await.chore.state, ChoreState::Waiting);
    hold.released.notify_one();
    worker.await.unwrap();
}

#[tokio::test]
async fn it_does_not_start_without_the_switch_a_question_or_a_connected_place() {
    let Setup { services, .. } = setup().await;
    let refused = async |new: NewChore| services.chores.start(new).await.unwrap().unwrap_err();
    assert_eq!(refused(NewChore { question: " ".into(), ..asked() }).await, ChoreRefusal::Question);
    assert_eq!(refused(NewChore { question: "a".repeat(1_001), ..asked() }).await, ChoreRefusal::Question);
    let none = NewChore { notes: false, accounts: Vec::new(), ..asked() };
    assert_eq!(refused(none).await, ChoreRefusal::Places);
    let unknown = NewChore { accounts: vec!["mail-other".into()], ..asked() };
    assert_eq!(refused(unknown).await, ChoreRefusal::Places);
    let gone = NewChore { session_id: Some(SessionId("gone".into())), ..asked() };
    assert_eq!(refused(gone).await, ChoreRefusal::UnknownSession);
    services.harness.save(&[("chore.enabled".to_string(), "false".to_string())]).await.unwrap();
    assert_eq!(refused(asked()).await, ChoreRefusal::Off);
}

#[tokio::test]
async fn erasing_the_disclosure_of_a_read_takes_its_passages_out_of_the_steps() {
    let Setup { fakes, services, .. } = setup().await;
    script_reading(&fakes);
    script_answer(&fakes);
    let view = start(&services).await;
    work(&services).await;
    let read =
        DisclosureStore::all(&*fakes.store).unwrap().into_iter().find(|d| d.tool == "get_message").unwrap();
    services.approvals.erase_disclosure(read.id).await.unwrap();

    let kept = format!("{:?}", fakes.store.chore_steps(view.chore.id).unwrap());
    assert!(!kept.contains(OAK) && kept.contains(WEEK), "{kept}");
    assert!(!format!("{:?}", fakes.store.stored_exchanges()).contains(OAK));
}

#[tokio::test]
async fn erase_everything_stops_a_working_chore_and_leaves_nothing_of_it() {
    let Setup { fakes, services, .. } = setup().await;
    start(&services).await;
    let hold = fakes.model.hold_chore_step(ChoreAsk::Searches);
    let worker = tokio::spawn({
        let services = services.clone();
        async move { work(&services).await }
    });
    hold.started.notified().await;
    services.erase.erase_everything(ERASE_EVERYTHING_CONFIRMATION, false).await.unwrap();
    assert_eq!(worker.await.unwrap(), None);
    assert!(fakes.store.chores().unwrap().is_empty());
    assert!(services.sessions.list().await.unwrap().is_empty());
}

#[tokio::test]
async fn the_audit_export_lists_a_chore_with_its_steps() {
    let Setup { fakes, services, .. } = setup().await;
    script_reading(&fakes);
    script_answer(&fakes);
    start(&services).await;
    work(&services).await;
    let pages = services.sessions.audit().await.unwrap();
    let page = pages.iter().find(|page| page.title == "Looked into").expect("a page");
    for expected in ["What did we agree", "search gmail for \"kitchen\"", OAK, "finished"] {
        assert!(page.markdown.contains(expected), "{expected}: {}", page.markdown);
    }
}

#[tokio::test]
async fn a_chat_message_goes_first_and_the_dropped_step_is_no_try() {
    let Setup { fakes, services, .. } = setup().await;
    let hold = fakes.model.hold_chore_step(ChoreAsk::Searches);
    let view = start(&services).await;
    let worker = tokio::spawn({
        let services = services.clone();
        async move { services.chores.work().await }
    });
    hold.started.notified().await;
    let turn = fakes.model.hold_next_turn();
    fakes.model.reply(Ok("Hi."));
    let message = UserMessage::new(MessageId::mint(), chrono::Utc::now(), "Hello");
    services
        .sessions
        .send(SendMessages {
            attached: Default::default(),
            session_id: None,
            client_group_ref: None,
            messages: vec![message],
        })
        .await
        .unwrap();
    turn.started.notified().await;

    assert_eq!(worker.await.unwrap(), Some(ChoreWait::Reply));
    let now = chore(&services, &view.chore.session_id).await;
    assert_eq!((now.waiting, now.steps[0].tries), (Some(ChoreWait::Reply), 0));
    turn.released.notify_one();
}

#[tokio::test]
async fn no_round_starts_while_a_chore_waits() {
    let Setup { fakes, services, .. } = setup().await;
    services.harness.save(&[("rounds.enabled".to_string(), "true".to_string())]).await.unwrap();
    let view = start(&services).await;
    services.rounds.wake().await;
    assert!(fakes.store.latest(9).unwrap().is_empty());
    services.chores.stop(view.chore.id).await.unwrap();
    services.rounds.wake().await;
    assert_eq!(fakes.store.latest(9).unwrap().len(), 1);
}

#[tokio::test]
async fn erasing_a_read_while_the_summary_is_written_keeps_the_erased_mail_out_of_the_answer() {
    let Setup { fakes, services, .. } = setup().await;
    script_reading(&fakes);
    script_answer(&fakes);
    let hold = fakes.model.hold_chore_step(ChoreAsk::Summary);
    let view = start(&services).await;
    let worker = tokio::spawn({
        let services = services.clone();
        async move { work(&services).await }
    });
    hold.started.notified().await;
    let read =
        DisclosureStore::all(&*fakes.store).unwrap().into_iter().find(|d| d.tool == "get_message").unwrap();
    services.approvals.erase_disclosure(read.id).await.unwrap();
    hold.released.notify_one();
    worker.await.unwrap();

    let answer = answer(&services, &view.chore.session_id).await;
    assert!(answer.contains(WEEK) && !answer.contains("Oak"), "{answer}");
    let kept = format!("{:?}", fakes.store.chore_steps(view.chore.id).unwrap());
    assert!(!kept.contains("Oak"), "{kept}");
}

#[tokio::test]
async fn stopping_a_chore_that_waits_its_turn_does_not_wait_for_the_step_of_the_other() {
    let Setup { fakes, services, .. } = setup().await;
    start(&services).await;
    let second = start(&services).await;
    let hold = fakes.model.hold_chore_step(ChoreAsk::Searches);
    let worker = tokio::spawn({
        let services = services.clone();
        async move { services.chores.work().await }
    });
    hold.started.notified().await;
    let stopped =
        tokio::time::timeout(std::time::Duration::from_secs(2), services.chores.stop(second.chore.id)).await;
    worker.abort();
    let stopped = stopped.expect("the stop waits for the other chore").unwrap().unwrap();
    assert_eq!(stopped.chore.state, ChoreState::Stopped);
}

#[tokio::test]
async fn erasing_a_read_while_the_points_are_written_has_them_written_again_without_it() {
    let Setup { fakes, services, .. } = setup().await;
    script_reading(&fakes);
    fakes.model.chore_reply(Ok(ChoreReply::Searches(Vec::new())));
    let point = |text: &str, n| Point { text: text.into(), passages: vec![n] };
    let week = point("Delivery in week 6", 1);
    fakes.model.chore_reply(Ok(ChoreReply::Points(vec![week.clone(), point("Oak worktops", 2)])));
    fakes.model.chore_reply(Ok(ChoreReply::Points(vec![week])));
    let hold = fakes.model.hold_chore_step(ChoreAsk::Points);
    let view = start(&services).await;
    let worker = tokio::spawn({
        let services = services.clone();
        async move { work(&services).await }
    });
    hold.started.notified().await;
    let under_way = fakes.model.chore_prompts.lock().unwrap().len();
    let read =
        DisclosureStore::all(&*fakes.store).unwrap().into_iter().find(|d| d.tool == "get_message").unwrap();
    services.approvals.erase_disclosure(read.id).await.unwrap();
    hold.released.notify_one();
    worker.await.unwrap();

    let later = fakes.model.chore_prompts.lock().unwrap()[under_way..].to_vec();
    assert_eq!(later.iter().map(|p| p.ask).collect::<Vec<_>>(), [ChoreAsk::Points, ChoreAsk::Summary]);
    assert!(later.iter().all(|prompt| !prompt.input.to_lowercase().contains("oak")), "{later:?}");
    let answer = answer(&services, &view.chore.session_id).await;
    assert!(answer.contains(WEEK) && !answer.contains("Oak"), "{answer}");
    let kept = format!("{:?}", fakes.store.chore_steps(view.chore.id).unwrap());
    assert!(!kept.contains("Oak"), "{kept}");
}

#[tokio::test]
async fn stopping_a_chore_that_waits_its_turn_keeps_the_mail_the_other_has_fetched() {
    let Setup { fakes, mailbox, services } = setup().await;
    let only_mail = || NewChore { notes: false, ..asked() };
    services.chores.start(only_mail()).await.unwrap().unwrap();
    let second = services.chores.start(only_mail()).await.unwrap().unwrap();
    fakes.model.chore_reply(Ok(ChoreReply::Searches(texts(&["kitchen"]))));
    let full = ModelError::OutOfMemory { model: None, model_gb: None, ceiling_gb: None };
    fakes.model.chore_reply(Err(full));
    assert_eq!(work(&services).await, Some(ChoreWait::Memory));

    services.chores.stop(second.chore.id).await.unwrap();
    assert_eq!(work(&services).await, None);
    assert_eq!(mailbox.made("get_message"), 1);
    let session = services.sessions.get(&second.chore.session_id).await.unwrap().unwrap().session;
    assert_eq!(session.messages.len(), 1);
}
