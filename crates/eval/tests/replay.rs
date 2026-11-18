//! The Session replay on stores made here, with the scripted model.

use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use pa_adapters::outbound::persistence::SqliteStore;
use pa_application::port::outbound::SessionRepository;
use pa_application::settings::Settings;
use pa_application::testing::ScriptedModel;
use pa_domain::context::Context;
use pa_domain::model::{AssistantMessage, Message, MessageId, Session, SessionId, UserMessage};
use pa_eval::harness::{Variant, tokens};
use pa_eval::replay::{Options, batches, prompt_size, run};

fn user(at: DateTime<Utc>, text: &str) -> UserMessage {
    UserMessage::new(MessageId::mint(), at, text)
}

fn reply(at: DateTime<Utc>, text: &str, answers: &[&UserMessage]) -> Message {
    Message::Assistant(AssistantMessage {
        id: MessageId::mint(),
        authored_at: at,
        text: text.into(),
        answers: answers.iter().map(|m| m.id).collect(),
        recalled: Vec::new(),
    })
}

#[test]
fn each_reply_with_answers_makes_a_batch_of_the_messages_it_answers() {
    let at = DateTime::UNIX_EPOCH;
    let (one, two, three) = (user(at, "one"), user(at, "two"), user(at, "three"));
    let mut session = Session::new(SessionId::mint(), at, None);
    session.messages = vec![
        reply(at, "opening", &[]),
        Message::User(one.clone()),
        Message::User(two.clone()),
        reply(at, "first", &[&one, &two]),
        Message::User(three.clone()),
        reply(at, "second", &[&three]),
    ];
    let found = batches(&session);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].messages, vec![one, two]);
    assert_eq!(found[1].reply.text, "second");
}

#[test]
fn the_prompt_size_splits_the_current_batch_from_part_5_and_counts_part_6_apart() {
    let at = DateTime::UNIX_EPOCH;
    let earlier = user(at, "earlier");
    let current =
        UserMessage::new(MessageId::mint(), at, "It is Monday.\n\nSession state:\nIntent: plan\n\nWhat now?");
    let context = Context {
        system: "framing".into(),
        messages: vec![Message::User(earlier), Message::User(current.clone())],
        media: Default::default(),
    };
    let (size, state) = prompt_size(&context, &[current.id], &[], 3, tokens().as_ref());
    assert_eq!(state.as_deref(), Some("Session state:\nIntent: plan"));
    assert_eq!(size.part5_turns, 1);
    assert_eq!(size.dropped, 2);
    assert_eq!(size.part6, tokens().count("Session state:\nIntent: plan"));
    assert_eq!(size.current, tokens().count(&current.text) - size.part6);
}

#[tokio::test]
async fn a_recorded_session_is_replayed_on_a_copy_of_the_snapshot_and_the_report_holds_both_replies() {
    let dir = tempfile::tempdir().unwrap();
    let snapshot = dir.path().join("snapshot.sqlite");
    let recorded_path = dir.path().join("recorded.sqlite");
    drop(SqliteStore::open(&snapshot).unwrap());
    let recorded = SqliteStore::open(&recorded_path).unwrap();
    let opened = Utc::now() - Duration::hours(1);
    let question = user(opened, "Should I take the job in Ghent?");
    let id = SessionRepository::open(&recorded, &Session::new(SessionId::mint(), opened, None)).unwrap();
    let answer = reply(opened + Duration::minutes(1), "Recorded answer.", &[&question]);
    SessionRepository::append(&recorded, &id, &[Message::User(question.clone()), answer]).unwrap();
    drop(recorded);
    let model = Arc::new(ScriptedModel::default());
    model.reply(Ok("Replayed answer."));

    let report = run(
        model,
        Settings::default(),
        &Options {
            recorded: recorded_path.clone(),
            snapshot,
            session: Some(id.0.clone()),
            variants: vec![Variant::Full],
        },
    )
    .await
    .unwrap();

    let text = std::fs::read_to_string(&report).unwrap();
    assert!(text.contains("### recorded\n\nRecorded answer."));
    assert!(text.contains("### full\n\nReplayed answer."), "{text}");
    assert!(text.contains("Should I take the job in Ghent?"));
    let untouched = SqliteStore::open(&recorded_path).unwrap();
    assert_eq!(SessionRepository::find(&untouched, &id).unwrap().unwrap().messages.len(), 2);
    std::fs::remove_dir_all(report.parent().unwrap()).unwrap();
}
