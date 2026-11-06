//! ADR 0028: a model server with no memory for the model.

mod support;

use pa_application::port::inbound::{Models, RetryOutcome, Sessions};
use pa_application::port::outbound::{ModelError, ReplyFailure, ServedModels};
use pa_application::testing::StreamEvent;
use support::{App, replies};

fn refused() -> ModelError {
    ModelError::OutOfMemory { model: Some("big".into()), model_gb: Some(15.0), ceiling_gb: Some(14.6) }
}

fn last_failure(app: &App) -> ReplyFailure {
    let events = app.fakes.streams.events.lock().unwrap().clone();
    match events.into_iter().rev().find(|e| matches!(e, StreamEvent::Failed { .. })) {
        Some(StreamEvent::Failed { failure, .. }) => failure,
        _ => panic!("no reply failed"),
    }
}

#[tokio::test]
async fn a_reply_refused_for_memory_tells_the_stream_what_did_not_fit() {
    let app = App::new();
    app.fakes.model.serve(
        Ok(ServedModels { current: Some("big".into()), available: vec!["big".into(), "small".into()] }),
        true,
    );
    app.fakes.model.reply(Err(refused()));

    app.send(None, "hi").await;

    let ReplyFailure::OutOfMemory(shortfall) = last_failure(&app) else { panic!("not a memory failure") };
    assert_eq!(shortfall.model, "big");
    assert_eq!((shortfall.model_gb, shortfall.ceiling_gb), (Some(15.0), Some(14.6)));
    assert_eq!(shortfall.size_unknown, vec!["small".to_string()]);
    let health = app.models.health().await.unwrap();
    assert!(health.shortfall.is_some());
}

#[tokio::test]
async fn retry_answers_the_failed_messages_once() {
    let app = App::new();
    app.fakes.model.reply(Err(refused()));
    let message = app.message("hi");
    let id = app.send_messages(None, vec![message.clone()]).await;
    assert!(replies(&app.session(&id).await).is_empty());

    app.fakes.model.reply(Ok("Hello."));
    let outcome = app.sessions.retry(&id, &[message.id]).await.unwrap();
    assert_eq!(outcome, RetryOutcome::Queued(vec![message.id]));
    app.replies.idle(&id).await;

    let stored = replies(&app.session(&id).await);
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].answers, vec![message.id]);
    assert_eq!(app.sessions.retry(&id, &[message.id]).await.unwrap(), RetryOutcome::NothingToRetry);
    assert!(app.models.health().await.unwrap().shortfall.is_none(), "the reply freed the refusal");
}

#[tokio::test]
async fn a_retry_asked_twice_replies_once() {
    let app = App::new();
    app.fakes.model.reply(Err(refused()));
    let message = app.message("hi");
    let id = app.send_messages(None, vec![message.clone()]).await;

    app.fakes.model.reply(Ok("Hello."));
    app.sessions.retry(&id, &[message.id]).await.unwrap();
    app.sessions.retry(&id, &[message.id]).await.unwrap();
    app.replies.idle(&id).await;

    assert_eq!(replies(&app.session(&id).await).len(), 1);
}

#[tokio::test]
async fn an_extraction_refused_for_memory_waits_and_runs_once_memory_frees() {
    let app = App::new();
    app.fakes.model.reply(Ok("Noted."));
    app.fakes.model.extraction(Err(refused()));
    let id = app.send(None, "I live in Utrecht").await;
    assert_eq!(app.models.health().await.unwrap().waiting, 1);

    // Running the backlog again tries the Extraction again; this time memory is free.
    app.backlog.run_in_background();
    for _ in 0..50 {
        tokio::task::yield_now().await;
        app.replies.idle(&id).await;
        if app.models.health().await.unwrap().waiting == 0 {
            break;
        }
    }
    let health = app.models.health().await.unwrap();
    assert_eq!(health.waiting, 0);
    assert!(health.shortfall.is_none());
}
