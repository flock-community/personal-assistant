//! A Message whose reply was lost is told from one that waits, and a turn always ends with something on screen.

mod support;

use pa_application::port::inbound::{Approvals, RetryOutcome, SendMessages, Sessions};
use pa_application::port::outbound::ModelError;
use pa_application::testing::{Fakes, StreamEvent, StubConnector};
use pa_domain::connector::ApprovalChoice;
use pa_domain::model::{MessageId, SessionId};
use support::{App, replies, settings};

fn lost(app: &App, id: &SessionId) -> Vec<MessageId> {
    app.sessions.lost(id).unwrap()
}

fn failures(app: &App) -> usize {
    let events = app.fakes.streams.events.lock().unwrap();
    events.iter().filter(|e| matches!(e, StreamEvent::Failed { .. })).count()
}

fn broken() -> Result<&'static str, ModelError> {
    Err(ModelError::Failed("gone".into()))
}

#[tokio::test]
async fn a_failed_reply_is_lost_until_a_retry_also_after_a_restart() {
    let app = App::new();
    app.fakes.model.reply(broken());
    let message = app.message("solve it");
    let id = app.send_messages(None, vec![message.clone()]).await;
    assert_eq!(lost(&app, &id), [message.id]);

    let app = app.restarted();
    app.replies.resume_pending_extractions().unwrap();
    assert_eq!(lost(&app, &id), [message.id]);

    assert!(matches!(app.sessions.retry(&id, &[message.id]).await.unwrap(), RetryOutcome::Queued(_)));
    assert!(lost(&app, &id).is_empty(), "its reply is queued");
    app.replies.idle(&id).await;
    assert!(lost(&app, &id).is_empty());
    assert_eq!(replies(&app.session(&id).await).len(), 1);
}

#[tokio::test]
async fn a_reply_that_runs_and_the_ones_queued_behind_it_are_not_lost() {
    let app = App::new();
    let id = app.send(None, "hi").await;
    let hold = app.fakes.model.hold_next_turn();
    for text in ["solve it", "go ahead"] {
        let messages = vec![app.message(text)];
        let send = SendMessages {
            attached: Default::default(),
            session_id: Some(id.clone()),
            client_group_ref: None,
            messages,
        };
        app.sessions.send(send).await.unwrap();
    }
    hold.started.notified().await;
    assert!(lost(&app, &id).is_empty());

    // The backend stops here: the next one finds both without a reply.
    let next = app.restarted();
    assert_eq!(lost(&next, &id).len(), 2);

    hold.released.notify_one();
    app.replies.idle(&id).await;
    assert!(lost(&app, &id).is_empty());
}

#[tokio::test]
async fn a_message_that_waits_on_an_approval_is_not_lost() {
    let app = App::on(Fakes::new().with_connector(StubConnector::new()), settings());
    app.fakes.model.call("stub_send", "{}");
    let id = app.send(None, "mail Anna").await;
    let pending = app.approvals.pending().await.unwrap();
    assert_eq!(pending.len(), 1);
    assert!(lost(&app, &id).is_empty());

    app.fakes.model.reply(broken());
    app.approvals.answer(pending[0].id, ApprovalChoice::Deny, None).await.unwrap();
    app.replies.idle(&id).await;
    assert_eq!(lost(&app, &id), pending[0].answers);
}

#[tokio::test]
async fn a_message_the_user_went_past_is_not_lost() {
    let app = App::new();
    app.fakes.model.reply(broken());
    let id = app.send(None, "solve it").await;
    app.send(Some(&id), "never mind").await;
    assert!(lost(&app, &id).is_empty());
}

#[tokio::test]
async fn an_empty_reply_fails_and_is_not_stored() {
    let app = App::new();
    app.fakes.model.reply(Ok(" \n"));
    let id = app.send(None, "solve it").await;
    assert!(replies(&app.session(&id).await).is_empty());
    assert_eq!(failures(&app), 1);
    assert_eq!(lost(&app, &id).len(), 1);
}

#[tokio::test]
async fn an_empty_reply_after_a_call_says_so_and_offers_no_retry_that_makes_the_call_again() {
    let app = App::new();
    app.fakes.model.call("create_task", r#"{"title":"Call Anna"}"#);
    app.fakes.model.reply(Ok(""));
    let id = app.send(None, "add a task").await;
    assert_eq!(replies(&app.session(&id).await)[0].text, "(The model wrote no reply after its tool calls.)");
    assert_eq!(failures(&app), 0);
    assert!(lost(&app, &id).is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_model_that_never_finishes_fails_the_reply() {
    let app = App::new();
    let _never_released = app.fakes.model.hold_next_turn();
    let started = tokio::time::Instant::now();
    let id = app.send(None, "solve it").await;
    assert_eq!(started.elapsed().as_secs(), 600);
    assert_eq!(failures(&app), 1);
    assert_eq!(lost(&app, &id).len(), 1);
}

#[tokio::test]
async fn a_turn_that_fails_before_the_model_is_asked_says_so_at_once() {
    let mut settings = settings();
    settings.budget.framing = 10;
    let app = App::on(Fakes::new(), settings);
    let id = app.send(None, "solve it").await;
    assert!(app.fakes.model.turns.lock().unwrap().is_empty());
    assert_eq!(failures(&app), 1);
    assert_eq!(lost(&app, &id).len(), 1);
}
