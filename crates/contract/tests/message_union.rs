//! Issue 1 of docs/research/wirespec-rust-mismatches-2026-11.md, addressed in the contract: UserMessage.role is
//! UserRole (accepts only "USER") and AssistantMessage.role is AssistantRole (accepts only "ASSISTANT"), so the serde
//! untagged union resolves each variant from the role value alone, with no dependency on variant order.

use pa_contract::model::message::Message;
use pa_contract::model::user_message::UserMessage;
use serde_json::{Value, json};

fn reply() -> Value {
    json!({
        "role": "ASSISTANT", "messageId": "00000000-0000-0000-0000-000000000002", "authoredAt": "2026-10-25T09:01:05Z",
        "text": "Why?", "answers": ["00000000-0000-0000-0000-000000000001"],
        "recalled": [{"validFrom": "2026-01-01T00:00:00Z", "statement": "I live in Utrecht"}],
        "links": [{"kind": "TASK", "id": "t-1", "title": "Dishes"}]
    })
}

fn user_message() -> Value {
    json!({
        "role": "USER", "messageId": "00000000-0000-0000-0000-000000000001", "authoredAt": "2026-10-25T09:01:00Z",
        "text": "I bike to work", "mode": null, "attachments": null, "interrupted": null
    })
}

#[test]
fn a_reply_reads_as_an_assistant_message() {
    let message: Message = serde_json::from_value(reply()).unwrap();

    let Message::AssistantMessage(reply) = message else { panic!("read as {message:?}") };
    assert_eq!((reply.answers.len(), reply.recalled.len(), reply.links.len()), (1, 1, 1));
}

#[test]
fn a_user_message_reads_as_a_user_message() {
    let message: Message = serde_json::from_value(user_message()).unwrap();

    assert!(matches!(&message, Message::UserMessage(m) if m.text == "I bike to work"), "read as {message:?}");
}

#[test]
fn a_reply_does_not_fit_user_message_because_role_is_discriminated() {
    assert!(serde_json::from_value::<UserMessage>(reply()).is_err());
}
