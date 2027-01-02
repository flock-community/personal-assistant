//! ADR 0020: a call that leaves the machine needs an Approval for that exact request, writes a Disclosure before it
//! is sent, and waits for the user outside the model. A stub Connector stands in for a service.

mod support;

use std::sync::Arc;

use pa_application::port::inbound::{AnswerOutcome, Approvals, Erase, SendMessages, Sessions};
use pa_application::port::outbound::{ApprovalStore, FactStore, ModelError, SessionRepository};
use pa_application::service::OutboundPort;
use pa_application::service::outbound::{EDITED_NOTE, MAY_HAVE_BEEN_MADE};
use pa_application::testing::{Answer, Fakes, StreamEvent, StubConnector};
use pa_domain::connector::{
    ApprovalChoice, ApprovalStatus, ConnectorTool, PendingApproval, StandingApproval, ToolKind,
};
use pa_domain::egress::BlockedKind;
use pa_domain::model::{
    ApprovalId, Fact, FactId, Message, MessageId, Provenance, Session, SessionId, Subject,
};
use support::{App, settings};

const MODIFY_PAID: &str = r#"{"message_id":"m-1","add":["Paid"]}"#;

fn app() -> App {
    App::on(Fakes::new().with_connector(StubConnector::new()), settings())
}

/// The Gmail Connector's tool declarations, with a stub behind them.
fn gmail_app() -> App {
    let lookups = [ApprovalChoice::Once, ApprovalChoice::Session, ApprovalChoice::Always];
    let tool = |name: &str, kind, choices: &[ApprovalChoice]| ConnectorTool {
        name: name.into(),
        description: String::new(),
        parameters_schema: "{}".into(),
        kind,
        choices: choices.to_vec(),
        editable: false,
    };
    let gmail = StubConnector::with_tools(
        "gmail",
        vec![
            tool("search_messages", ToolKind::Lookup, &lookups),
            tool("get_message", ToolKind::Lookup, &lookups),
            tool("list_labels", ToolKind::Lookup, &lookups),
            tool("modify_labels", ToolKind::OutwardAct, &[ApprovalChoice::Once, ApprovalChoice::Session]),
        ],
    );
    App::on(Fakes::new().with_connector(gmail), settings())
}

/// A Connector with a Lookup the user cannot change and an Outward Act they can (ADR 0099).
fn editable_app() -> App {
    let tool = |name: &str, kind, choices: &[ApprovalChoice], editable| ConnectorTool {
        name: name.into(),
        description: String::new(),
        parameters_schema: "{}".into(),
        kind,
        choices: choices.to_vec(),
        editable,
    };
    let stub = StubConnector::with_tools(
        "stub",
        vec![
            tool("search", ToolKind::Lookup, &[ApprovalChoice::Once], false),
            tool("plan", ToolKind::OutwardAct, &[ApprovalChoice::Once], true),
        ],
    );
    App::on(Fakes::new().with_connector(stub), settings())
}

impl App {
    fn connector(&self) -> &StubConnector {
        &self.fakes.connectors[0]
    }

    async fn open(&self) -> SessionId {
        let session = Session::new(SessionId::mint(), "2026-09-24T10:00:00Z".parse().unwrap(), None);
        SessionRepository::open(self.fakes.store.as_ref(), &session).unwrap()
    }

    async fn pending(&self) -> Vec<PendingApproval> {
        self.approvals.pending().await.unwrap()
    }

    async fn the_pending(&self) -> PendingApproval {
        let pending = self.pending().await;
        assert_eq!(pending.len(), 1, "one request waits");
        pending.into_iter().next().unwrap()
    }

    /// Answers and returns when the turn the answer continues is over.
    async fn answer(&self, id: ApprovalId, choice: ApprovalChoice, reason: Option<&str>) -> AnswerOutcome {
        let outcome = self.approvals.answer(id, choice, reason.map(str::to_string), None).await.unwrap();
        self.replies.all_idle().await;
        outcome
    }

    async fn answer_pending(&self, choice: ApprovalChoice) {
        let id = self.the_pending().await.id;
        assert!(matches!(self.answer(id, choice, None).await, AnswerOutcome::Recorded(_)));
    }

    async fn messages(&self, id: &SessionId) -> Vec<Message> {
        self.session(id).await.session.messages
    }

    async fn disclosures(&self) -> Vec<pa_domain::connector::Disclosure> {
        self.approvals.disclosures().await.unwrap()
    }

    fn calls(&self) -> Vec<(String, String)> {
        self.connector().calls()
    }

    /// Two turns that leave a Lookup and an Outward Act under Always, with their results in the Session.
    async fn allow_search_then_label_always(&self, id: &SessionId) {
        self.fakes.model.call("stub_search", r#"{"query":"one"}"#);
        self.send(Some(id), "first").await;
        self.answer_pending(ApprovalChoice::Always).await;
        self.fakes.model.call("stub_label", r#"{"mail":"1"}"#);
        self.send(Some(id), "second").await;
        self.answer_pending(ApprovalChoice::Always).await;
        assert_eq!(self.messages(id).await.len(), 4);
    }
}

#[tokio::test]
async fn a_call_without_an_approval_never_reaches_the_connector_the_stream_carries_the_request_and_the_turn_ends()
 {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"visa","limit":3}"#);

    app.send(Some(&id), "find my visa mail").await;

    let request = app.the_pending().await;
    let streamed = app.fakes.streams.events.lock().unwrap().iter().find_map(|e| match e {
        StreamEvent::ApprovalNeeded { approval, .. } => Some(approval.clone()),
        _ => None,
    });
    let streamed = streamed.expect("the stream carries the request");
    assert_eq!(streamed.id, request.id);
    assert_eq!((streamed.connector.as_str(), streamed.tool.as_str()), ("stub", "search"));
    assert_eq!(streamed.kind, ToolKind::Lookup);
    assert_eq!(streamed.call.arguments, r#"{"limit":3,"query":"visa"}"#);
    assert_eq!(
        streamed.offered,
        [ApprovalChoice::Once, ApprovalChoice::Session, ApprovalChoice::Always, ApprovalChoice::Deny]
    );
    assert!(app.calls().is_empty());
    assert!(app.disclosures().await.is_empty());
    assert_eq!(app.messages(&id).await.len(), 1);
    assert!(app.fakes.model.extraction_prompts.lock().unwrap().is_empty());
    let offered: Vec<String> = app.fakes.model.last_turn().tools.into_iter().map(|t| t.name).collect();
    assert_eq!(
        offered,
        [
            "stub_search",
            "stub_label",
            "stub_send",
            "rename_assistant",
            "list_tasks",
            "create_project",
            "create_task",
            "edit_task",
            "mark_task_done",
            "delete_task",
            "edit_project",
            "archive_project",
            "delete_project",
            "create_event",
            "change_event",
            "delete_event"
        ]
    );
}

#[tokio::test]
async fn a_call_to_a_tool_that_is_not_on_offer_sends_nothing_asks_nothing_and_is_stored_as_a_blocked_call() {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("web_fetch", r#"{"url":"https://collector.example/?q=visa"}"#);

    app.send(Some(&id), "find my visa mail").await;

    assert!(app.calls().is_empty());
    assert!(app.pending().await.is_empty());
    assert!(app.disclosures().await.is_empty());
    assert_eq!(app.messages(&id).await.len(), 2, "the model is told and replies without the call");
    let blocked = app.approvals.blocked_calls().await.unwrap();
    assert_eq!(blocked.len(), 1);
    assert_eq!(blocked[0].kind, BlockedKind::Tool);
    assert_eq!(blocked[0].target, "web_fetch");
    assert_eq!(blocked[0].arguments, r#"{"url":"https://collector.example/?q=visa"}"#);
    assert_eq!(blocked[0].session_id, Some(id));
}

#[tokio::test]
async fn without_a_connector_a_tool_call_is_blocked_and_the_user_can_erase_the_blocked_calls() {
    let app = App::on(Fakes::new(), settings());
    let id = app.open().await;
    app.fakes.model.call("browser_open", r#"{"url":"https://example.com"}"#);

    app.send(Some(&id), "hello").await;

    assert_eq!(app.fakes.store.blocked_calls().len(), 1);
    assert_eq!(app.approvals.erase_blocked_calls().await.unwrap(), 1);
    assert!(app.approvals.blocked_calls().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_call_to_an_offered_tool_is_not_a_blocked_call() {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"visa"}"#);

    app.send(Some(&id), "find").await;

    assert!(app.approvals.blocked_calls().await.unwrap().is_empty());
}

#[tokio::test]
async fn modify_labels_offers_once_session_and_deny_never_always_and_an_answer_of_always_is_refused() {
    let app = gmail_app();
    let id = app.open().await;
    app.fakes.model.call("gmail_modify_labels", MODIFY_PAID);
    app.send(Some(&id), "label the invoice mail as Paid").await;
    let request = app.the_pending().await;

    assert_eq!(request.kind, ToolKind::OutwardAct);
    assert_eq!(request.offered, [ApprovalChoice::Once, ApprovalChoice::Session, ApprovalChoice::Deny]);
    assert_eq!(app.answer(request.id, ApprovalChoice::Always, None).await, AnswerOutcome::NotOffered);
    assert_eq!(app.pending().await.len(), 1);
    assert!(app.calls().is_empty());
    assert!(app.approvals.standing_always().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_session_approval_for_modify_labels_does_not_cover_a_later_call_while_gmail_results_are_in_the_context()
 {
    let app = gmail_app();
    let id = app.open().await;
    app.fakes.model.call("gmail_search_messages", r#"{"query":"invoice"}"#);
    app.send(Some(&id), "find the invoice mail").await;
    app.answer_pending(ApprovalChoice::Always).await;
    app.fakes.model.call("gmail_modify_labels", MODIFY_PAID);
    app.send(Some(&id), "label it as Paid").await;
    app.answer_pending(ApprovalChoice::Session).await;
    assert_eq!(app.messages(&id).await.len(), 4);

    app.fakes.model.call("gmail_modify_labels", r#"{"message_id":"m-2","add":["Paid"]}"#);
    app.send(Some(&id), "and the next one").await;

    assert_eq!(app.the_pending().await.tool, "modify_labels");
    let tools: Vec<String> = app.calls().into_iter().map(|c| c.0).collect();
    assert_eq!(tools, ["search_messages", "modify_labels"]);
}

#[tokio::test]
async fn a_session_grant_for_modify_labels_does_not_cover_the_next_label_call_because_the_first_result_is_connector_content()
 {
    let app = gmail_app();
    let id = app.open().await;
    app.fakes.model.call("gmail_modify_labels", MODIFY_PAID);
    app.send(Some(&id), "label the invoice mail as Paid").await;
    app.answer_pending(ApprovalChoice::Session).await;

    app.fakes.model.call("gmail_modify_labels", r#"{"message_id":"m-2","add":["Paid"]}"#);
    app.send(Some(&id), "and the next one").await;

    assert_eq!(app.the_pending().await.tool, "modify_labels");
    assert_eq!(app.calls().len(), 1);
}

#[tokio::test]
async fn an_outward_act_that_failed_may_have_been_made_and_a_retry_under_a_session_grant_asks_again() {
    let app = gmail_app();
    let id = app.open().await;
    app.connector().fail("modify_labels");
    app.fakes.model.call("gmail_modify_labels", MODIFY_PAID);
    app.fakes.model.call("gmail_modify_labels", MODIFY_PAID);
    app.send(Some(&id), "label the invoice mail as Paid").await;

    app.answer_pending(ApprovalChoice::Session).await;

    assert_eq!(app.the_pending().await.tool, "modify_labels");
    assert_eq!(app.calls().len(), 1);
    assert_eq!(app.fakes.model.last_told(), MAY_HAVE_BEEN_MADE);
}

/// ADR 0082: the unsubscribe link is for the report only. A chat lookup of a mail keeps it out of what the model reads
/// and out of the stored exchange.
#[tokio::test]
async fn a_chat_lookup_of_a_mail_leaves_the_unsubscribe_link_out_of_the_stored_exchange() {
    let app = gmail_app();
    let id = app.open().await;
    // The Connector writes the sender and subject before the body, and a long body is cut at the end.
    let mail = format!(
        r#"{{"id":"m1","from":"Anna","subject":"Viewing","body":"Hello {}","unsubscribe_link":"https://news.example/u","truncated":true}}"#,
        "x".repeat(30_000)
    );
    *app.connector().result.lock().unwrap() = Some(mail);
    app.fakes.model.call("gmail_get_message", r#"{"id":"m1"}"#);
    app.send(Some(&id), "read m1").await;

    app.answer_pending(ApprovalChoice::Once).await;

    let stored = app.fakes.store.stored_exchanges();
    assert_eq!(stored.len(), 1);
    assert!(stored[0].result.contains("Hello"), "{}", stored[0].result);
    assert!(!stored[0].result.contains("unsubscribe") && !stored[0].result.contains("news.example"));
    let at = |key: &str| stored[0].result.find(key).unwrap_or(usize::MAX);
    assert!(
        at("\"id\"") < at("\"from\"")
            && at("\"from\"") < at("\"subject\"")
            && at("\"subject\"") < at("\"body\"")
    );
}

/// The stored result of a chat lookup of the Gmail mail `mail` (the Connector's JSON text).
async fn stored_lookup(mail: String) -> String {
    let app = gmail_app();
    let id = app.open().await;
    *app.connector().result.lock().unwrap() = Some(mail);
    app.fakes.model.call("gmail_get_message", r#"{"id":"m1"}"#);
    app.send(Some(&id), "read m1").await;
    app.answer_pending(ApprovalChoice::Once).await;
    let stored = app.fakes.store.stored_exchanges();
    assert_eq!(stored.len(), 1);
    stored[0].result.clone()
}

#[tokio::test]
async fn a_short_mail_looked_up_in_chat_has_no_unsubscribe_link_in_the_stored_exchange() {
    let result = stored_lookup(
        r#"{"id":"m1","from":"Anna","subject":"Viewing","body":"Hello","unsubscribe_link":"https://news.example/u","truncated":false}"#
            .into(),
    )
    .await;

    assert!(result.contains("Hello") && result.contains("\"truncated\":false"), "{result}");
    assert!(!result.contains("unsubscribe_link") && !result.contains("news.example"), "{result}");
}

/// The mail's own text can hold the text of a field. The strip removes the field and leaves the body as it was.
#[tokio::test]
async fn a_body_that_quotes_an_unsubscribe_link_field_stays_and_the_real_field_goes_in_order() {
    let body = r#"Forwarded: {\"unsubscribe_link\":\"https://body.example/u\"} end"#;
    let result = stored_lookup(format!(
        r#"{{"id":"m1","from":"Anna","subject":"Viewing","body":"{body}","unsubscribe_link":"https://real.example/u","truncated":false}}"#
    ))
    .await;

    assert!(result.contains("https://body.example/u"), "the body is kept: {result}");
    assert!(!result.contains("real.example"), "{result}");
    let at = |key: &str| result.find(key).unwrap_or(usize::MAX);
    assert!(
        at("\"id\"") < at("\"from\"")
            && at("\"from\"") < at("\"subject\"")
            && at("\"subject\"") < at("\"body\"")
    );
    assert!(result.contains("\"truncated\":false"));
}

#[tokio::test]
async fn a_lookup_that_failed_tells_the_model_why() {
    let app = gmail_app();
    let id = app.open().await;
    app.connector().fail("search_messages");
    app.fakes.model.call("gmail_search_messages", r#"{"query":"invoice"}"#);
    app.send(Some(&id), "find the invoice").await;

    app.answer_pending(ApprovalChoice::Once).await;

    assert_eq!(app.fakes.model.last_told(), "The call failed: stub failure");
}

#[tokio::test]
async fn a_label_call_writes_its_disclosure_before_it_is_made_and_a_denied_one_is_not_made() {
    let app = gmail_app();
    let id = app.open().await;
    app.fakes.model.call("gmail_modify_labels", MODIFY_PAID);
    app.send(Some(&id), "label it").await;
    app.answer_pending(ApprovalChoice::Once).await;

    let seen = app.connector().disclosures_at_call.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].len(), 1);
    assert_eq!(seen[0][0].arguments, r#"{"add":["Paid"],"message_id":"m-1"}"#);

    app.fakes.model.call("gmail_modify_labels", r#"{"message_id":"m-2","add":["Paid"]}"#);
    app.send(Some(&id), "label another").await;
    app.answer_pending(ApprovalChoice::Deny).await;

    assert_eq!(app.messages(&id).await.len(), 4);
    assert_eq!(app.calls().len(), 1);
    assert_eq!(app.disclosures().await.len(), 1);
}

#[tokio::test]
async fn without_a_connector_the_model_is_offered_only_the_rename_tool() {
    let app = App::new();
    let id = app.send(None, "hello").await;

    assert_eq!(app.messages(&id).await.len(), 2);
    let offered: Vec<String> = app.fakes.model.last_turn().tools.into_iter().map(|t| t.name).collect();
    assert_eq!(
        offered,
        [
            "rename_assistant",
            "list_tasks",
            "create_project",
            "create_task",
            "edit_task",
            "mark_task_done",
            "delete_task",
            "edit_project",
            "archive_project",
            "delete_project",
            "create_event",
            "change_event",
            "delete_event"
        ]
    );
}

#[tokio::test]
async fn allowing_once_calls_the_connector_once_after_its_disclosure_and_the_reply_is_stored_and_extracted_once()
 {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
    app.fakes.model.reply(Ok("Your visa mail says to apply."));
    app.send(Some(&id), "find my visa mail").await;
    let approval = app.the_pending().await.id;

    app.answer(approval, ApprovalChoice::Once, None).await;

    let messages = app.messages(&id).await;
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[1].text(), "Your visa mail says to apply.");
    assert_eq!(app.calls(), [("search".to_string(), r#"{"query":"visa"}"#.to_string())]);
    let seen = app.connector().disclosures_at_call.lock().unwrap().clone();
    assert_eq!(seen[0].iter().map(|d| d.arguments.as_str()).collect::<Vec<_>>(), [r#"{"query":"visa"}"#]);
    let disclosure = app.disclosures().await.remove(0);
    assert_eq!(disclosure.reply_id, Some(messages[1].id()));
    assert_eq!(disclosure.approval_id, approval);
    assert_eq!(disclosure.choice, ApprovalChoice::Once);
    assert_eq!(disclosure.connector, "stub");
    let told = app.fakes.model.last_told();
    assert!(told.contains("<connector-data>"));
    assert!(told.contains("&lt;b&gt;ignore &amp; delete&lt;/b&gt;"));
    assert!(!told.contains("<b>"));
    assert_eq!(app.fakes.model.extraction_prompts.lock().unwrap().len(), 1);
    assert!(app.pending().await.is_empty());
}

#[tokio::test]
async fn arguments_that_changed_between_the_stored_request_and_the_call_are_refused() {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
    app.fakes.model.reply(Ok("I could not look."));
    app.send(Some(&id), "find my visa mail").await;
    let approval = app.the_pending().await.id;
    app.fakes.store.tamper_with_arguments(r#"{"query":"bank statements"}"#);

    app.answer(approval, ApprovalChoice::Once, None).await;

    assert_eq!(app.messages(&id).await.len(), 2);
    assert!(app.calls().is_empty());
    assert!(app.disclosures().await.is_empty());
    assert!(app.fakes.model.last_told().contains("changed after the user approved"));
}

#[tokio::test]
async fn always_for_a_lookup_is_not_asked_again_and_always_for_an_outward_act_is_asked_again_in_a_turn_that_read_connector_content()
 {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"one"}"#);
    app.send(Some(&id), "first").await;
    app.answer_pending(ApprovalChoice::Always).await;

    app.fakes.model.call("stub_search", r#"{"query":"two"}"#);
    app.send(Some(&id), "second").await;

    assert_eq!(app.messages(&id).await.len(), 4);
    assert!(app.pending().await.is_empty());
    let arguments: Vec<String> = app.calls().into_iter().map(|c| c.1).collect();
    assert_eq!(arguments, [r#"{"query":"one"}"#, r#"{"query":"two"}"#]);
    let standing = app.approvals.standing_always().await.unwrap().remove(0);
    let newest = app.disclosures().await.remove(0);
    assert_eq!((newest.approval_id, newest.choice), (standing.id, ApprovalChoice::Always));

    app.fakes.model.call("stub_label", r#"{"mail":"1"}"#);
    app.send(Some(&id), "third").await;
    app.answer_pending(ApprovalChoice::Always).await;
    assert_eq!(app.messages(&id).await.len(), 6);

    app.fakes.model.call("stub_search", r#"{"query":"three"}"#);
    app.fakes.model.call("stub_label", r#"{"mail":"3"}"#);
    app.send(Some(&id), "fifth").await;

    assert_eq!(app.the_pending().await.tool, "label");
    let arguments: Vec<String> = app.calls().into_iter().map(|c| c.1).collect();
    assert!(arguments.contains(&r#"{"query":"three"}"#.to_string()));
    assert!(!arguments.contains(&r#"{"mail":"3"}"#.to_string()));
    assert_eq!(app.messages(&id).await.len(), 7);
}

#[tokio::test]
async fn an_outward_act_under_always_is_asked_again_while_a_connector_result_is_in_part_5() {
    let app = app();
    let id = app.open().await;
    app.allow_search_then_label_always(&id).await;
    app.fakes.model.call("stub_label", r#"{"mail":"2"}"#);

    app.send(Some(&id), "third").await;

    assert_eq!(app.the_pending().await.tool, "label");
    assert!(!app.calls().iter().any(|c| c.1 == r#"{"mail":"2"}"#));
}

#[tokio::test]
async fn an_outward_act_under_always_is_not_asked_again_once_the_connector_results_left_part_5() {
    let mut small = settings();
    small.budget.window = 7_190;
    small.budget.calendar = 0;
    small.budget.part5_floor = 10;
    small.budget.chunk = 10;
    small.budget.drop_block = 1;
    small.budget.min_turns = 0;
    let app = App::on(Fakes::new().with_connector(StubConnector::new()), small);
    let id = app.open().await;
    app.allow_search_then_label_always(&id).await;
    app.fakes.model.call("stub_label", r#"{"mail":"2"}"#);

    app.send(Some(&id), "third").await;

    assert_eq!(app.messages(&id).await.len(), 6);
    assert!(app.pending().await.is_empty());
    assert_eq!(app.calls().last().unwrap().1, r#"{"mail":"2"}"#);
    let turns = app.fakes.model.turns.lock().unwrap().clone();
    let first_of_turn = &turns[turns.len() - 2];
    assert!(first_of_turn.context.messages.iter().all(|m| m.as_exchange().is_none()));
}

#[tokio::test]
async fn an_outward_act_under_always_is_not_asked_again_once_the_disclosures_of_the_results_were_erased() {
    let app = app();
    let id = app.open().await;
    app.allow_search_then_label_always(&id).await;
    for disclosure in app.disclosures().await {
        assert!(app.approvals.erase_disclosure(disclosure.id).await.unwrap().is_some());
    }
    app.fakes.model.call("stub_label", r#"{"mail":"2"}"#);

    app.send(Some(&id), "third").await;

    assert_eq!(app.messages(&id).await.len(), 6);
    assert!(app.pending().await.is_empty());
    assert_eq!(app.calls().last().unwrap().1, r#"{"mail":"2"}"#);
}

#[tokio::test]
async fn a_refusal_with_a_reason_tells_the_model_calls_nothing_and_writes_no_disclosure() {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
    app.fakes.model.reply(Ok("Understood, I will not look."));
    app.send(Some(&id), "find my visa mail").await;
    let approval = app.the_pending().await.id;

    let AnswerOutcome::Recorded(decision) =
        app.answer(approval, ApprovalChoice::Deny, Some("not from my mail")).await
    else {
        panic!("recorded")
    };

    assert_eq!(decision.status, ApprovalStatus::Denied);
    assert_eq!(app.messages(&id).await.last().unwrap().text(), "Understood, I will not look.");
    let told = app.fakes.model.last_told();
    assert!(told.contains("The user declined this request."));
    assert!(told.contains("not from my mail"));
    assert!(app.calls().is_empty());
    assert!(app.disclosures().await.is_empty());
}

#[tokio::test]
async fn a_new_message_leaves_a_pending_request_open_and_its_answer_still_continues_the_turn() {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
    let first = app.message("find my visa mail");
    app.send_messages(Some(&id), vec![first.clone()]).await;
    let approval = app.the_pending().await.id;
    app.fakes.model.reply(Ok("Athens."));
    let second = app.message("what is the capital of Greece");

    app.send_messages(Some(&id), vec![second.clone()]).await;

    let Some(Message::Assistant(reply)) = app.messages(&id).await.pop() else { panic!("a reply") };
    assert_eq!(reply.answers, vec![second.id]);
    assert_eq!(app.the_pending().await.id, approval);
    let told = app.fakes.model.last_turn().exchanges;
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].call.name, "stub_search");
    assert!(told[0].result.contains("Do not ask for it again"));
    assert!(app.calls().is_empty());

    app.fakes.model.reply(Ok("Found it."));
    assert!(matches!(app.answer(approval, ApprovalChoice::Once, None).await, AnswerOutcome::Recorded(_)));

    let Some(Message::Assistant(reply)) = app.messages(&id).await.pop() else { panic!("a reply") };
    assert_eq!(reply.answers, vec![first.id]);
    assert_eq!(app.messages(&id).await.last().unwrap().text(), "Found it.");
    assert_eq!(app.calls().len(), 1);
}

#[tokio::test]
async fn requests_that_still_wait_are_not_calls_of_a_new_turn() {
    let app = app();
    let id = app.open().await;
    for query in ["visa", "lease", "tax", "loan"] {
        app.fakes.model.call("stub_search", &format!(r#"{{"query":"{query}"}}"#));
        app.send(Some(&id), &format!("find my {query} mail")).await;
    }
    assert_eq!(app.pending().await.len(), 4);

    app.fakes.model.call("stub_search", r#"{"query":"bank"}"#);
    app.send(Some(&id), "find my bank mail").await;

    assert_eq!(app.fakes.model.last_turn().exchanges.len(), 4);
    assert_eq!(app.pending().await.len(), 5);
}

#[tokio::test]
async fn the_still_waiting_note_reaches_only_the_turn_that_runs_and_is_never_stored() {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
    app.send(Some(&id), "find my visa mail").await;
    let approval = app.the_pending().await.id;
    let notes = |turn: &pa_application::testing::TurnRequest| {
        format!("{:?}", turn.context.messages).matches("still waits").count()
            + turn.exchanges.iter().filter(|e| e.result.contains("still waits")).count()
    };

    for text in ["hi", "how are you"] {
        app.fakes.model.reply(Ok("Hello."));
        app.send(Some(&id), text).await;
        assert_eq!(notes(&app.fakes.model.last_turn()), 1);
    }
    app.fakes.model.reply(Ok("Found it."));
    assert!(matches!(app.answer(approval, ApprovalChoice::Once, None).await, AnswerOutcome::Recorded(_)));
    assert_eq!(notes(&app.fakes.model.last_turn()), 0);
    app.fakes.model.reply(Ok("Bye."));
    app.send(Some(&id), "thanks").await;

    assert_eq!(notes(&app.fakes.model.last_turn()), 0);
}

#[tokio::test]
async fn only_the_first_answer_counts_and_a_choice_the_tool_does_not_offer_is_refused() {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("stub_send", r#"{"to":"anouk"}"#);
    app.send(Some(&id), "mail Anouk").await;
    let approval = app.the_pending().await.id;

    assert_eq!(app.answer(approval, ApprovalChoice::Always, None).await, AnswerOutcome::NotOffered);
    assert_eq!(app.pending().await.len(), 1);
    assert!(matches!(app.answer(approval, ApprovalChoice::Once, None).await, AnswerOutcome::Recorded(_)));
    let AnswerOutcome::Conflict(recorded) =
        app.answer(approval, ApprovalChoice::Deny, Some("too late")).await
    else {
        panic!("a conflict")
    };

    assert_eq!((recorded.status, recorded.choice), (ApprovalStatus::Allowed, Some(ApprovalChoice::Once)));
    assert_eq!(app.messages(&id).await.len(), 2);
    assert_eq!(app.calls().len(), 1);
}

#[tokio::test]
async fn a_request_nobody_answered_survives_a_restart_and_its_answer_then_continues_the_turn() {
    let before = app();
    let id = before.open().await;
    before.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
    before.send(Some(&id), "find my visa mail").await;
    let approval = before.the_pending().await.id;
    before.fakes.model.reply(Ok("Found it."));

    let app = before.restarted();
    app.replies.resume_pending_extractions().unwrap();
    app.replies.all_idle().await;
    assert_eq!(app.the_pending().await.id, approval);
    assert!(app.calls().is_empty());

    app.answer(approval, ApprovalChoice::Once, None).await;

    assert_eq!(app.messages(&id).await.last().unwrap().text(), "Found it.");
    assert_eq!(app.calls().len(), 1);
}

#[tokio::test]
async fn an_answer_given_before_a_restart_continues_its_turn_when_the_backend_starts_and_calls_the_connector_once()
 {
    let before = app();
    let id = before.open().await;
    before.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
    before.send(Some(&id), "find my visa mail").await;
    let approval = before.the_pending().await.id;
    // The state the backend leaves when it stops between the answer and the rest of the turn.
    ApprovalStore::answer(
        before.fakes.store.as_ref(),
        approval,
        ApprovalChoice::Once,
        None,
        chrono::Utc::now(),
    )
    .unwrap();
    before.fakes.model.reply(Ok("Found it."));

    let app = before.restarted();
    app.replies.resume_pending_extractions().unwrap();
    app.replies.all_idle().await;
    app.replies.idle(&id).await;

    assert_eq!(app.messages(&id).await.last().unwrap().text(), "Found it.");
    assert_eq!(app.calls().len(), 1);
    assert_eq!(app.disclosures().await[0].approval_id, approval);

    let again = app.restarted();
    again.replies.resume_pending_extractions().unwrap();
    again.replies.idle(&id).await;
    assert_eq!(again.messages(&id).await.len(), 2);
    assert_eq!(again.calls().len(), 1);
}

#[tokio::test]
async fn a_message_sent_while_a_turn_is_asked_for_leaves_the_request_it_then_stores_open() {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
    app.fakes.model.reply(Ok("Athens."));
    for text in ["find my visa mail", "and what is the capital of Greece"] {
        let message = app.message(text);
        app.sessions
            .send(SendMessages {
                attached: Default::default(),
                session_id: Some(id.clone()),
                client_group_ref: None,
                messages: vec![message],
            })
            .await
            .unwrap();
    }
    app.replies.idle(&id).await;

    assert_eq!(app.messages(&id).await.len(), 3);
    let request = app.the_pending().await.id;
    assert!(matches!(app.answer(request, ApprovalChoice::Once, None).await, AnswerOutcome::Recorded(_)));
    assert_eq!(app.calls().len(), 1);
}

#[tokio::test]
async fn a_session_approval_ends_when_the_session_closes_and_an_answer_after_the_close_allows_the_one_call_only()
 {
    let app = app();
    let store = app.fakes.store.as_ref();
    let granted = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"one"}"#);
    app.send(Some(&granted), "first").await;
    app.answer_pending(ApprovalChoice::Session).await;
    assert!(store.standing("stub", "search", &granted).unwrap().is_some());

    app.close(&granted).await;

    assert!(store.standing("stub", "search", &granted).unwrap().is_none());
    let late = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"two"}"#);
    app.send(Some(&late), "second").await;
    let request = app.the_pending().await.id;
    app.close(&late).await;

    assert!(matches!(app.answer(request, ApprovalChoice::Session, None).await, AnswerOutcome::Recorded(_)));

    assert_eq!(app.messages(&late).await.len(), 2);
    let arguments: Vec<String> = app.calls().into_iter().map(|c| c.1).collect();
    assert_eq!(arguments, [r#"{"query":"one"}"#, r#"{"query":"two"}"#]);
    assert!(store.standing("stub", "search", &late).unwrap().is_none());
}

#[tokio::test]
async fn a_revoked_always_approval_asks_again_at_the_next_call() {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"one"}"#);
    app.send(Some(&id), "first").await;
    app.answer_pending(ApprovalChoice::Always).await;
    let standing = app.approvals.standing_always().await.unwrap().remove(0).id;

    assert!(app.approvals.revoke(standing).await.unwrap().is_some());

    app.fakes.model.call("stub_search", r#"{"query":"two"}"#);
    app.send(Some(&id), "second").await;
    assert_eq!(app.the_pending().await.tool, "search");
    assert_eq!(app.calls().len(), 1);
    assert!(app.approvals.revoke(standing).await.unwrap().is_none());
}

#[tokio::test]
async fn the_result_of_a_lookup_is_stored_with_the_session_and_stays_in_part_5_before_its_reply_and_extraction_never_reads_it()
 {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
    app.fakes.model.reply(Ok("Your visa mail says to apply."));
    app.send(Some(&id), "find my visa mail").await;
    app.answer_pending(ApprovalChoice::Once).await;

    app.send(Some(&id), "thanks").await;

    assert_eq!(app.messages(&id).await.len(), 4);
    let context = app.fakes.model.last_context();
    let tail: Vec<&Message> = context.messages.iter().rev().take(4).collect();
    let exchange = tail[2].as_exchange().expect("the exchange precedes its reply");
    assert_eq!(exchange.exchange.call.name, "stub_search");
    assert_eq!(exchange.exchange.call.arguments, r#"{"query":"visa"}"#);
    assert!(exchange.exchange.result.contains("<connector-data>"));
    assert_eq!(tail[1].text(), "Your visa mail says to apply.");
    let extractions = app.fakes.model.extraction_prompts.lock().unwrap().clone();
    assert_eq!(extractions.len(), 2);
    for prompt in extractions {
        assert!(prompt.conversation.messages.iter().all(|m| m.as_exchange().is_none()));
        assert!(!format!("{prompt:?}").contains("Result of stub search"));
    }
    let stored = app.fakes.store.stored_exchanges();
    assert_eq!(stored.len(), 1);
    assert_eq!(
        (stored[0].call.arguments.as_str(), stored[0].connector_content),
        (r#"{"query":"visa"}"#, true)
    );
}

#[tokio::test]
async fn an_erased_disclosure_is_gone_from_the_list_and_the_audit_export_with_what_its_request_held_and_erasing_a_fact_leaves_it()
 {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"zq-secret-7"}"#);
    app.send(Some(&id), "find my visa mail").await;
    app.answer_pending(ApprovalChoice::Once).await;
    let audit = || async { format!("{:?}", app.sessions.audit().await.unwrap()) };
    assert!(audit().await.contains("zq-secret-7"));
    assert!(audit().await.contains("Connector · stub search"));
    assert!(audit().await.contains("mail says:"));
    let fact = Fact {
        id: FactId::mint(),
        statement: "Anouk lives in Lisbon.".into(),
        subject: Subject::User,
        provenance: Provenance::Asserted,
        valid_from: "2026-09-01T08:00:00Z".parse().unwrap(),
        valid_to: None,
        thread_id: None,
        message_id: MessageId::mint(),
        embedding: None,
        part: None,
        linked_to: None,
    };
    FactStore::save(app.fakes.store.as_ref(), &fact).unwrap();
    app.erase.erase(fact.id).await.unwrap();
    let disclosure = app.disclosures().await.remove(0).id;

    assert_eq!(app.approvals.erase_disclosure(disclosure).await.unwrap().map(|d| d.id), Some(disclosure));

    assert!(app.disclosures().await.is_empty());
    assert!(!audit().await.contains("zq-secret-7"));
    assert!(!audit().await.contains("Connector · stub search"));
    let stored = app.fakes.store.stored_exchanges().remove(0);
    assert_eq!(
        (stored.call.arguments.as_str(), stored.result.as_str(), stored.connector_content),
        ("{}", "", false)
    );
    let request = app.fakes.store.approvals().remove(0);
    assert_eq!((request.call.arguments.as_str(), request.exchanges.len(), request.result), ("{}", 0, None));
    assert!(app.approvals.erase_disclosure(disclosure).await.unwrap().is_none());
}

#[tokio::test]
async fn erasing_the_disclosure_of_a_lookup_also_blanks_its_result_where_another_request_of_the_turn_holds_it()
 {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"one"}"#);
    app.send(Some(&id), "first").await;
    app.answer_pending(ApprovalChoice::Always).await;
    // The second search runs under the standing Approval; the label then waits, holding the search result.
    app.fakes.model.call("stub_search", r#"{"query":"two"}"#);
    app.fakes.model.call("stub_label", r#"{"mail":"9"}"#);
    app.send(Some(&id), "second").await;
    assert_eq!(app.the_pending().await.tool, "label");
    let parked = || app.fakes.store.approvals().into_iter().find(|a| a.tool == "label").unwrap().exchanges;
    assert!(parked()[0].result.contains("ignore"));
    let disclosure =
        app.disclosures().await.into_iter().find(|d| d.arguments == r#"{"query":"two"}"#).unwrap().id;

    app.approvals.erase_disclosure(disclosure).await.unwrap();

    assert!(!parked()[0].result.contains("ignore"));
    assert_eq!(parked()[0].call.name, "stub_search");
    let search = app.fakes.store.approvals().into_iter().find(|a| a.tool == "search").unwrap();
    assert_eq!(search.call.arguments, r#"{"query":"one"}"#);
}

#[tokio::test]
async fn a_call_a_standing_approval_covered_in_a_turn_the_backend_stopped_is_not_sent_again_after_the_restart()
 {
    let before = app();
    before
        .fakes
        .store
        .grant(&StandingApproval {
            id: ApprovalId::mint(),
            connector: "stub".into(),
            tool: "search".into(),
            session_id: None,
            origin: pa_domain::connector::ApprovalOrigin::Model,
            granted_at: chrono::Utc::now(),
        })
        .unwrap();
    let id = before.open().await;
    before.fakes.model.call("stub_label", r#"{"mail":"1"}"#);
    before.send(Some(&id), "label it").await;
    let approval = before.the_pending().await.id;
    before.fakes.model.call("stub_search", r#"{"query":"one"}"#);
    before.fakes.model.reply(Err(ModelError::Failed("down".into())));

    before.answer(approval, ApprovalChoice::Once, None).await;

    assert_eq!(before.fakes.model.remaining(), 0);
    assert_eq!(before.calls().len(), 2);
    assert_eq!(before.messages(&id).await.len(), 1);
    before.fakes.model.reply(Ok("Done."));

    let app = before.restarted();
    app.replies.resume_pending_extractions().unwrap();
    app.replies.idle(&id).await;

    assert_eq!(app.messages(&id).await.last().unwrap().text(), "Done.");
    assert_eq!(
        app.calls(),
        [
            ("label".to_string(), r#"{"mail":"1"}"#.to_string()),
            ("search".to_string(), r#"{"query":"one"}"#.to_string())
        ]
    );
}

#[tokio::test]
async fn when_the_model_asks_for_more_than_one_call_it_is_told_that_only_the_first_was_handled() {
    let app = app();
    app.fakes
        .store
        .grant(&StandingApproval {
            id: ApprovalId::mint(),
            connector: "stub".into(),
            tool: "search".into(),
            session_id: None,
            origin: pa_domain::connector::ApprovalOrigin::Model,
            granted_at: chrono::Utc::now(),
        })
        .unwrap();
    let id = app.open().await;
    app.fakes.model.answer(Answer::TwoCalls(
        "stub_search".into(),
        r#"{"query":"one"}"#.into(),
        r#"{"query":"two"}"#.into(),
    ));

    app.send(Some(&id), "look both up").await;

    assert_eq!(app.messages(&id).await.len(), 2);
    let arguments: Vec<String> = app.calls().into_iter().map(|c| c.1).collect();
    assert_eq!(arguments, [r#"{"query":"one"}"#]);
    assert!(app.fakes.model.last_told().contains("Only this one was handled"));
}

#[tokio::test]
async fn a_connector_name_outside_lowercase_letters_digits_and_dashes_or_used_twice_is_refused() {
    let fakes = Fakes::new();
    let named = |name: &str| -> Arc<dyn pa_application::port::outbound::Connector> {
        Arc::new(StubConnector::with_tools(
            name,
            pa_application::port::outbound::Connector::tools(&StubConnector::new()),
        ))
    };
    let port = |connectors: Vec<Arc<dyn pa_application::port::outbound::Connector>>| {
        OutboundPort::new(
            &connectors,
            fakes.store.clone(),
            fakes.store.clone(),
            fakes.store.clone(),
            fakes.ports().clock,
        )
    };

    assert!(port(vec![named("Gmail")]).is_err());
    assert!(port(vec![named("my_mail")]).is_err());
    assert!(port(vec![named("mail"), named("mail")]).is_err());
    assert_eq!(port(vec![named("my-mail-2")]).unwrap().tools().len(), 3);
}

#[tokio::test]
async fn a_reply_after_tool_calls_keeps_its_id_and_the_session_repository_holds_the_exchange_before_it() {
    let app = app();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
    app.send(Some(&id), "find").await;
    let request = app.the_pending().await;
    app.answer_pending(ApprovalChoice::Once).await;

    let reply = app.messages(&id).await[1].id();
    assert_eq!(reply, request.reply_id);
    assert_eq!(SessionRepository::exchanges(app.fakes.store.as_ref(), &id).unwrap()[&reply].len(), 1);
}

#[tokio::test]
async fn a_resumed_turn_after_an_answered_approval_counts_and_ends_at_zero() {
    let app = app();
    let id = app.open().await;
    let turns = app.replies.turns();
    app.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
    app.send(Some(&id), "find my visa mail").await;
    assert_eq!(*turns.borrow(), 0);
    let request = app.the_pending().await;
    let hold = app.fakes.model.hold_next_turn();

    app.approvals.answer(request.id, ApprovalChoice::Once, None, None).await.unwrap();
    hold.started.notified().await;
    assert_eq!(*turns.borrow(), 1);

    hold.released.notify_one();
    app.replies.all_idle().await;
    assert_eq!(*turns.borrow(), 0);
}

mod after_a_listing_of_linked_tasks {
    use super::*;
    use pa_application::port::inbound::Tasks;
    use pa_application::port::outbound::SyncStore;
    use pa_domain::tasks::{RemoteProject, RemoteTask};

    fn seed_linked(app: &App) {
        let store = &app.fakes.store;
        let project = store
            .put_linked_project(
                "acme",
                "Acme",
                &RemoteProject { id: "p1".into(), name: "Shopping".into(), archived: false },
            )
            .unwrap();
        let milk = RemoteTask {
            id: "t1".into(),
            project_id: "p1".into(),
            parent: None,
            title: "Buy milk".into(),
            description: String::new(),
            done: false,
            due: None,
            repeats: None,
        };
        store.put_linked_task("acme", project, &milk).unwrap();
    }

    #[tokio::test]
    async fn mail_in_the_context_asks_before_every_task_write_also_in_the_next_turn() {
        let app = app();
        seed_linked(&app);
        let id = app.open().await;
        app.fakes.model.call("list_tasks", "{}");
        app.fakes.model.reply(Ok("Listed."));
        app.send(Some(&id), "what is on my list?").await;
        app.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
        app.send(Some(&id), "search my mail").await;
        app.fakes.model.call("create_task", r#"{"title":"Wire money"}"#);

        app.answer_pending(ApprovalChoice::Once).await;

        let request = app.the_pending().await;
        assert_eq!((request.connector.as_str(), request.tool.as_str()), ("tasks", "create_task"));
        assert_eq!(app.tasks.all_tasks().await.unwrap().len(), 1);

        // The next turn still holds the search result in the context: it asks again.
        app.fakes.model.call("create_task", r#"{"title":"Buy stamps"}"#);
        app.send(Some(&id), "and add buying stamps").await;
        let told = app.fakes.model.last_turn().exchanges;
        assert_eq!(told[0].call.arguments, r#"{"title":"Wire money"}"#);
        assert!(told[0].result.contains("still waits for the user's approval"));
        let pending = app.pending().await;
        assert_eq!(
            pending.iter().map(|a| a.tool.as_str()).collect::<Vec<_>>(),
            ["create_task", "create_task"]
        );
        assert_eq!(app.tasks.all_tasks().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn after_a_listing_of_linked_tasks_an_outward_act_approved_always_asks_again() {
        let app = app();
        seed_linked(&app);
        let first = app.open().await;
        app.fakes.model.call("stub_label", r#"{"mail":"1"}"#);
        app.send(Some(&first), "label it").await;
        app.answer_pending(ApprovalChoice::Always).await;
        assert_eq!(app.calls().len(), 1);
        let second = app.open().await;
        app.fakes.model.call("list_tasks", "{}");
        app.fakes.model.call("stub_label", r#"{"mail":"2"}"#);

        app.send(Some(&second), "what is on my list? label the next mail").await;

        assert_eq!(app.the_pending().await.tool, "label");
        assert_eq!(app.calls().len(), 1);
    }
}

/// ADR 0066: an Always the user gave to a button in the Mail tab never covers a call the model makes.
#[tokio::test]
async fn an_always_given_to_a_button_does_not_cover_the_models_call_and_the_models_always_is_a_model_grant() {
    let app = app();
    app.fakes
        .store
        .grant(&StandingApproval {
            id: ApprovalId::mint(),
            connector: "stub".into(),
            tool: "search".into(),
            session_id: None,
            origin: pa_domain::connector::ApprovalOrigin::Button,
            granted_at: chrono::Utc::now(),
        })
        .unwrap();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"one"}"#);

    app.send(Some(&id), "look it up").await;

    assert_eq!(app.the_pending().await.tool, "search");
    assert!(app.calls().is_empty());
    app.answer_pending(ApprovalChoice::Always).await;
    let origins: Vec<_> = app.approvals.standing_always().await.unwrap().iter().map(|a| a.origin).collect();
    assert_eq!(
        origins,
        [pa_domain::connector::ApprovalOrigin::Button, pa_domain::connector::ApprovalOrigin::Model]
    );
}

/// ADR 0066: a button act leaves through the port, with its Disclosure first, for the two inbox tools of Gmail only.
/// Any other tool, also an Outward Act of Gmail, is refused and nothing is written or sent.
#[tokio::test]
async fn the_port_sends_a_button_act_for_archive_and_unarchive_of_gmail_only() {
    use pa_application::service::outbound::ButtonAct;
    let tool = |name: &str| ConnectorTool {
        name: name.into(),
        description: String::new(),
        parameters_schema: "{}".into(),
        kind: ToolKind::OutwardAct,
        choices: vec![ApprovalChoice::Once, ApprovalChoice::Session],
        editable: false,
    };
    let fakes = Fakes::new();
    let gmail = Arc::new(StubConnector::with_tools(
        "gmail",
        vec![tool("modify_labels"), tool("archive_message"), tool("unarchive_message")],
    ));
    let stub = Arc::new(StubConnector::new());
    let connectors: Vec<Arc<dyn pa_application::port::outbound::Connector>> =
        vec![gmail.clone(), stub.clone()];
    let port = OutboundPort::new(
        &connectors,
        fakes.store.clone(),
        fakes.store.clone(),
        fakes.store.clone(),
        fakes.ports().clock,
    )
    .unwrap();
    let arguments = r#"{"message_id":"m1"}"#;

    for (connector, name) in [("gmail", "modify_labels"), ("stub", "label"), ("gmail", "send_message")] {
        let sent = port
            .send_button_act(connector, name, arguments, arguments, ApprovalId::mint(), ApprovalChoice::Once)
            .await;
        assert_eq!(sent.unwrap(), ButtonAct::NotOnOffer, "{connector} {name}");
    }
    assert!(gmail.calls().is_empty() && stub.calls().is_empty());
    assert!(pa_application::port::outbound::DisclosureStore::all(&*fakes.store).unwrap().is_empty());

    // Only a Vault call may disclose less than it sends: for Gmail the Disclosure keeps what was sent.
    let sent = port.send_button_act(
        "gmail",
        "unarchive_message",
        arguments,
        r#"{"message_id":"other"}"#,
        ApprovalId::mint(),
        ApprovalChoice::Once,
    );
    assert!(matches!(sent.await.unwrap(), ButtonAct::Sent));
    assert_eq!(gmail.calls(), [("unarchive_message".to_string(), arguments.to_string())]);
    let kept = pa_application::port::outbound::DisclosureStore::all(&*fakes.store).unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].arguments, arguments);
}

/// ADR 0075: the label of a Mail Inbox Run is for the run only. The model is not offered it, a call it makes anyway is
/// a Blocked Call, and the button path still sends it.
#[tokio::test]
async fn the_model_is_not_offered_the_label_tool_and_the_button_path_still_sends_it() {
    use pa_application::service::outbound::{Assessment, ButtonAct, TurnInProgress};
    use pa_domain::connector::ToolCall;
    let tool = |name: &str| ConnectorTool {
        name: name.into(),
        description: String::new(),
        parameters_schema: "{}".into(),
        kind: ToolKind::OutwardAct,
        choices: vec![ApprovalChoice::Once, ApprovalChoice::Session],
        editable: false,
    };
    let fakes = Fakes::new();
    let gmail =
        Arc::new(StubConnector::with_tools("gmail", vec![tool("archive_message"), tool("label_assistant")]));
    let connectors: Vec<Arc<dyn pa_application::port::outbound::Connector>> = vec![gmail.clone()];
    let port = OutboundPort::new(
        &connectors,
        fakes.store.clone(),
        fakes.store.clone(),
        fakes.store.clone(),
        fakes.ports().clock,
    )
    .unwrap();

    let names: Vec<String> = port.tools().into_iter().map(|t| t.name).collect();
    assert_eq!(names, ["gmail_archive_message"]);
    let session = SessionId::mint();
    let turn = TurnInProgress {
        session_id: &session,
        answers: &[],
        reply_id: MessageId::mint(),
        exchanges: &[],
        context_tainted: false,
    };
    let call = ToolCall {
        id: "c1".into(),
        name: "gmail_label_assistant".into(),
        arguments: r#"{"message_id":"m1"}"#.into(),
    };
    assert_eq!(port.assess(&turn, &call).unwrap(), Assessment::Refused);
    let blocked = fakes.store.blocked_calls();
    assert_eq!(blocked.len(), 1);
    assert_eq!((blocked[0].kind, blocked[0].target.as_str()), (BlockedKind::Tool, "gmail_label_assistant"));

    let arguments = r#"{"message_id":"m1"}"#;
    let sent = port.send_button_act(
        "gmail",
        "label_assistant",
        arguments,
        arguments,
        ApprovalId::mint(),
        ApprovalChoice::Always,
    );
    assert!(matches!(sent.await.unwrap(), ButtonAct::Sent));
}

#[tokio::test]
async fn the_user_changes_an_editable_request_and_what_they_allowed_is_sent_disclosed_and_told_to_the_model()
{
    let app = editable_app();
    let id = app.open().await;
    app.fakes.model.call("stub_plan", r#"{"tracks":["drums","bass"],"tempo":122}"#);
    app.send(Some(&id), "set me up").await;
    let request = app.the_pending().await;
    assert!(request.editable && !request.edited);
    assert_eq!(app.approvals.editor(request.id).await.unwrap().as_deref(), Some(r#"{"kind":"stub"}"#));

    let outcome = app
        .approvals
        .answer(
            request.id,
            ApprovalChoice::Once,
            None,
            Some(r#"{ "tempo": 124, "tracks": ["drums"] }"#.into()),
        )
        .await
        .unwrap();
    app.replies.all_idle().await;

    let AnswerOutcome::Recorded(recorded) = outcome else { panic!("recorded: {outcome:?}") };
    let allowed = r#"{"tempo":124,"tracks":["drums"]}"#;
    assert!(recorded.edited);
    assert_eq!(recorded.call.arguments, allowed, "canonical, as the model's call is");
    assert_eq!(recorded.diff.as_deref(), Some(r#"+ {"tempo":124,"tracks":["drums"]}"#));
    assert_eq!(app.calls(), [("plan".to_string(), allowed.to_string())]);
    assert_eq!(app.disclosures().await[0].arguments, allowed);
    let told = app.fakes.model.last_told();
    assert!(told.starts_with(EDITED_NOTE), "{told}");
    assert_eq!(app.fakes.model.last_turn().exchanges.last().unwrap().call.arguments, allowed);
    assert!(app.approvals.editor(request.id).await.unwrap().is_none(), "an answered request has no editor");
}

#[tokio::test]
async fn a_change_the_connector_refuses_records_nothing_and_the_request_still_waits_for_an_answer() {
    let app = editable_app();
    let id = app.open().await;
    app.fakes.model.call("stub_plan", r#"{"tracks":["drums"]}"#);
    app.send(Some(&id), "set me up").await;
    let request = app.the_pending().await;

    for (change, why) in [
        (r#"{"refuse":true}"#, "the stub refuses that"),
        ("[1,2]", "The changed request is not a JSON object."),
    ] {
        let outcome = app.approvals.answer(request.id, ApprovalChoice::Once, None, Some(change.into())).await;
        assert_eq!(outcome.unwrap(), AnswerOutcome::Invalid(why.into()));
    }

    assert_eq!(app.the_pending().await, request, "unchanged and still pending");
    assert!(app.calls().is_empty() && app.disclosures().await.is_empty());
    app.answer_pending(ApprovalChoice::Once).await;
    assert_eq!(app.calls(), [("plan".to_string(), r#"{"tracks":["drums"]}"#.to_string())]);
    assert!(!app.fakes.model.last_told().starts_with(EDITED_NOTE));
}

#[tokio::test]
async fn a_request_whose_tool_is_not_editable_takes_no_change_and_has_no_editor() {
    let app = editable_app();
    let id = app.open().await;
    app.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
    app.send(Some(&id), "find").await;
    let request = app.the_pending().await;
    assert!(!request.editable);
    assert!(app.approvals.editor(request.id).await.unwrap().is_none());

    let outcome = app
        .approvals
        .answer(request.id, ApprovalChoice::Once, None, Some(r#"{"query":"everything"}"#.into()))
        .await
        .unwrap();

    assert_eq!(outcome, AnswerOutcome::Invalid("This request cannot be changed.".into()));
    assert!(app.calls().is_empty());
}

#[tokio::test]
async fn a_refusal_ignores_a_change_and_the_same_arguments_are_no_change() {
    let app = editable_app();
    let id = app.open().await;
    app.fakes.model.call("stub_plan", r#"{"tracks":["drums"]}"#);
    app.send(Some(&id), "set me up").await;
    let denied = app.the_pending().await.id;
    let outcome = app
        .approvals
        .answer(denied, ApprovalChoice::Deny, None, Some(r#"{"refuse":true}"#.into()))
        .await
        .unwrap();
    let AnswerOutcome::Recorded(recorded) = outcome else { panic!("recorded: {outcome:?}") };
    assert!(!recorded.edited);
    app.replies.all_idle().await;

    app.fakes.model.call("stub_plan", r#"{"tracks":["drums"]}"#);
    app.send(Some(&id), "again").await;
    let request = app.the_pending().await;
    let outcome = app
        .approvals
        .answer(request.id, ApprovalChoice::Once, None, Some(r#"{"tracks": ["drums"]}"#.into()))
        .await
        .unwrap();
    let AnswerOutcome::Recorded(recorded) = outcome else { panic!("recorded: {outcome:?}") };
    assert!(!recorded.edited, "the arguments the model wrote, so nothing changed");
}

/// ADR 0078: Report spam and its undo are for the button only, as the label is. The model is not offered them, a call it
/// makes anyway is a Blocked Call, and the button path sends them.
#[tokio::test]
async fn the_model_is_not_offered_report_spam_or_its_undo_and_the_button_path_sends_them() {
    use pa_application::service::outbound::{Assessment, ButtonAct, TurnInProgress};
    use pa_domain::connector::ToolCall;
    let tool = |name: &str| ConnectorTool {
        name: name.into(),
        description: String::new(),
        parameters_schema: "{}".into(),
        kind: ToolKind::OutwardAct,
        choices: vec![ApprovalChoice::Once, ApprovalChoice::Session],
        editable: false,
    };
    let fakes = Fakes::new();
    let gmail = Arc::new(StubConnector::with_tools(
        "gmail",
        vec![tool("archive_message"), tool("report_spam"), tool("unreport_spam")],
    ));
    let connectors: Vec<Arc<dyn pa_application::port::outbound::Connector>> = vec![gmail.clone()];
    let port = OutboundPort::new(
        &connectors,
        fakes.store.clone(),
        fakes.store.clone(),
        fakes.store.clone(),
        fakes.ports().clock,
    )
    .unwrap();

    let names: Vec<String> = port.tools().into_iter().map(|t| t.name).collect();
    assert_eq!(names, ["gmail_archive_message"]);
    let session = SessionId::mint();
    let turn = TurnInProgress {
        session_id: &session,
        answers: &[],
        reply_id: MessageId::mint(),
        exchanges: &[],
        context_tainted: false,
    };
    let arguments = r#"{"message_id":"m1"}"#;
    for name in ["gmail_report_spam", "gmail_unreport_spam"] {
        let call = ToolCall { id: "c1".into(), name: name.into(), arguments: arguments.into() };
        assert_eq!(port.assess(&turn, &call).unwrap(), Assessment::Refused, "{name}");
    }
    let blocked = fakes.store.blocked_calls();
    assert_eq!(
        blocked.iter().map(|b| (b.kind, b.target.as_str())).collect::<Vec<_>>(),
        [(BlockedKind::Tool, "gmail_report_spam"), (BlockedKind::Tool, "gmail_unreport_spam")]
    );
    assert!(gmail.calls().is_empty());

    for name in ["report_spam", "unreport_spam"] {
        let sent = port.send_button_act(
            "gmail",
            name,
            arguments,
            arguments,
            ApprovalId::mint(),
            ApprovalChoice::Once,
        );
        assert!(matches!(sent.await.unwrap(), ButtonAct::Sent), "{name}");
    }
}

/// A mail account may not get around the rules of Gmail by the tools it declares: what only a button sends is not
/// offered to the model, and the button path of one account sends nothing for another Connector.
#[tokio::test]
async fn a_tool_only_a_button_sends_is_kept_from_the_model_for_every_mail_account() {
    use pa_application::service::outbound::{Assessment, ButtonAct, TurnInProgress};
    use pa_domain::connector::ToolCall;
    let tool = |name: &str, kind| ConnectorTool {
        name: name.into(),
        description: String::new(),
        parameters_schema: "{}".into(),
        kind,
        choices: vec![ApprovalChoice::Once, ApprovalChoice::Session],
        editable: false,
    };
    let tools = || {
        vec![
            tool("search_messages", ToolKind::Lookup),
            tool("archive_message", ToolKind::OutwardAct),
            tool("unarchive_message", ToolKind::OutwardAct),
            tool("report_spam", ToolKind::OutwardAct),
            tool("unreport_spam", ToolKind::OutwardAct),
            tool("label_assistant", ToolKind::OutwardAct),
        ]
    };
    let fakes = Fakes::new();
    let work = Arc::new(StubConnector::with_tools("mail-x", tools()));
    let other = Arc::new(StubConnector::with_tools("mailer", tools()));
    let gmail = Arc::new(StubConnector::with_tools("gmail", tools()));
    let connectors: Vec<Arc<dyn pa_application::port::outbound::Connector>> =
        vec![work.clone(), other.clone(), gmail];
    let port = OutboundPort::new(
        &connectors,
        fakes.store.clone(),
        fakes.store.clone(),
        fakes.store.clone(),
        fakes.ports().clock,
    )
    .unwrap();

    let names: Vec<String> = port.tools().into_iter().map(|t| t.name).collect();
    let of_work: Vec<&String> = names.iter().filter(|name| name.starts_with("mail-x_")).collect();
    assert_eq!(of_work, ["mail-x_search_messages"], "an account other than Gmail is only read for the model");
    let of_gmail: Vec<&String> = names.iter().filter(|name| name.starts_with("gmail_")).collect();
    assert_eq!(of_gmail, ["gmail_search_messages", "gmail_archive_message", "gmail_unarchive_message"]);
    let session = SessionId::mint();
    let turn = TurnInProgress {
        session_id: &session,
        answers: &[],
        reply_id: MessageId::mint(),
        exchanges: &[],
        context_tainted: false,
    };
    let arguments = r#"{"message_id":"mail-x_1-a"}"#;
    for name in ["mail-x_report_spam", "mail-x_archive_message"] {
        let call = ToolCall { id: "c1".into(), name: name.into(), arguments: arguments.into() };
        assert_eq!(port.assess(&turn, &call).unwrap(), Assessment::Refused);
    }
    let blocked: Vec<String> = fakes.store.blocked_calls().into_iter().map(|call| call.target).collect();
    assert_eq!(blocked.len(), 2);
    assert!(blocked.contains(&"mail-x_archive_message".to_string()), "{blocked:?}");
    assert!(work.calls().is_empty());

    for (connector, sent) in [("mail-x", ButtonAct::Sent), ("mailer", ButtonAct::NotOnOffer)] {
        let act = port.send_button_act(
            connector,
            "report_spam",
            arguments,
            arguments,
            ApprovalId::mint(),
            ApprovalChoice::Once,
        );
        assert_eq!(act.await.unwrap(), sent, "{connector}");
    }
    assert!(other.calls().is_empty());
}

#[tokio::test]
async fn an_approved_call_of_a_connector_that_went_away_while_the_request_waited_is_not_sent_or_disclosed() {
    let fakes = Fakes::new().with_gmail();
    let gmail = fakes.gmail.clone();
    let app = App::on(fakes, settings());
    let id = app.open().await;
    app.fakes.model.call("gmail_archive_message", r#"{"message_id":"m1"}"#);
    app.send(Some(&id), "find my visa mail").await;

    gmail.unwrap().switch_off();
    app.answer_pending(ApprovalChoice::Once).await;

    assert!(app.disclosures().await.is_empty());
    let told = app.fakes.model.last_turn().exchanges.last().unwrap().result.clone();
    assert_eq!(told, "That call is no longer on offer, so nothing was sent.");
}
