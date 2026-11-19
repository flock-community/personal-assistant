//! The prefix comparison of the prefix reuse report, and one run over the real services with the stub model.

use chrono::DateTime;
use pa_application::settings::Settings;
use pa_domain::context::Context;
use pa_domain::model::{AssistantMessage, Message, MessageId, UserMessage};
use pa_eval::harness::{Variant, tokens};
use pa_eval::prefix_reuse::{Break, REPLY, render, reuse, run_case};
use pa_eval::sparring::cases;

fn user(id: MessageId, text: &str) -> Message {
    Message::User(UserMessage::new(id, DateTime::UNIX_EPOCH, text))
}

fn assistant(text: &str) -> Message {
    Message::Assistant(AssistantMessage {
        id: MessageId::mint(),
        authored_at: DateTime::UNIX_EPOCH,
        text: text.into(),
        answers: Vec::new(),
        recalled: Vec::new(),
    })
}

#[test]
fn the_first_turn_reuses_nothing() {
    let prompt = Context {
        system: "framing".into(),
        messages: vec![user(MessageId::mint(), "hi")],
        media: Default::default(),
    };
    let first = reuse(None, &prompt, tokens().as_ref());
    assert_eq!(first.reused_tokens, 0);
    assert_eq!(first.breaks_at, None);
    assert_eq!(first.prompt_tokens, tokens().count(&render(&prompt)));
}

#[test]
fn a_turn_whose_previous_batch_lost_its_lead_breaks_at_the_previous_batch() {
    let one = MessageId::mint();
    let previous = Context {
        system: "framing".into(),
        messages: vec![user(one, "It is Monday.\n\nhi")],
        media: Default::default(),
    };
    let prompt = Context {
        system: "framing".into(),
        messages: vec![user(one, "hi"), assistant(REPLY), user(MessageId::mint(), "It is Monday.\n\nnext")],
        media: Default::default(),
    };
    let turn = reuse(Some(&previous), &prompt, tokens().as_ref());
    assert_eq!(turn.breaks_at, Some(Break::PreviousBatch));
    assert!(turn.reused_tokens > 0 && turn.reused_tokens < turn.prompt_tokens);
}

#[test]
fn a_turn_that_keeps_the_previous_prompt_and_reply_breaks_at_the_current_message() {
    let one = MessageId::mint();
    let previous =
        Context { system: "framing".into(), messages: vec![user(one, "hi")], media: Default::default() };
    let prompt = Context {
        system: "framing".into(),
        messages: vec![user(one, "hi"), assistant(REPLY), user(MessageId::mint(), "next")],
        media: Default::default(),
    };
    assert_eq!(reuse(Some(&previous), &prompt, tokens().as_ref()).breaks_at, Some(Break::Current));
}

#[test]
fn a_change_in_the_system_text_breaks_at_part_1_or_at_part_2_after_its_header() {
    let header = "\n\nThe user's preferences, one per line (date · provenance · statement):\n";
    let previous = Context {
        system: format!("framing{header}a"),
        messages: vec![user(MessageId::mint(), "x")],
        media: Default::default(),
    };
    let in_part2 = Context {
        system: format!("framing{header}b"),
        messages: vec![user(MessageId::mint(), "x")],
        media: Default::default(),
    };
    let in_part1 = Context {
        system: format!("Framing{header}a"),
        messages: vec![user(MessageId::mint(), "x")],
        media: Default::default(),
    };
    assert_eq!(reuse(Some(&previous), &in_part2, tokens().as_ref()).breaks_at, Some(Break::Part2));
    assert_eq!(reuse(Some(&previous), &in_part1, tokens().as_ref()).breaks_at, Some(Break::Part1));
}

#[tokio::test]
async fn a_sparring_case_runs_both_sessions_through_the_real_services_with_the_stub_model() {
    let case = cases().into_iter().next().unwrap();
    let (earlier, later) = run_case(&case, Variant::Full, &Settings::default()).await.unwrap();
    assert_eq!(earlier.len(), case.earlier.len());
    assert_eq!(later.len(), case.turns.len());
    assert!(later.iter().skip(1).all(|t| t.breaks_at.is_some() && t.reused_tokens > 0));
}
