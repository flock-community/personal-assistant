//! ADR 0065: a task write in a turn that holds Connector content asks for an Approval Once; in a turn without it, the
//! task tools write at once. ADR 0070: the task writes of one turn wait as one group, and the turn goes on once the
//! user answered each.

mod support;

use pa_application::port::inbound::{Approvals, TaskCreation, Tasks};
use pa_application::settings::{ApprovalSettings, Settings};
use pa_application::testing::{Fakes, StreamEvent, StubConnector};
use pa_domain::connector::{ApprovalChoice, PendingApproval, ToolKind};
use pa_domain::vault::VaultChoice;
use support::{App, settings};

const VAULT: &str = "/home/me/vault";

fn app() -> App {
    let fakes = Fakes::new().with_connector(StubConnector::new());
    fakes.vault.folder(VAULT);
    fakes.vault.put("Projects/House.md", "Paint the hall before the move.", "2026-09-23T09:00:00Z");
    App::on(fakes, Settings { vault: Some(VaultChoice::new(VAULT, None)), ..settings() })
}

impl App {
    async fn pending(&self) -> Vec<PendingApproval> {
        self.approvals.pending().await.unwrap()
    }

    async fn answer_pending(&self, choice: ApprovalChoice, reason: Option<&str>) {
        let pending = self.pending().await;
        assert_eq!(pending.len(), 1, "one request waits");
        self.approvals.answer(pending[0].id, choice, reason.map(str::to_string), None).await.unwrap();
        self.replies.all_idle().await;
    }

    async fn titles(&self) -> Vec<String> {
        self.tasks.all_tasks().await.unwrap().into_iter().map(|t| t.title).collect()
    }
}

#[tokio::test]
async fn in_a_turn_without_connector_content_a_task_is_created_without_an_approval() {
    let app = app();
    app.fakes.model.call("create_task", r#"{"title":"Paint the hall"}"#);
    app.fakes.model.reply(Ok("Added."));

    app.send(None, "add a task to paint the hall").await;

    assert!(app.pending().await.is_empty());
    assert_eq!(app.titles().await, ["Paint the hall"]);
    assert!(app.fakes.model.last_told().starts_with("Added the task Paint the hall"));
}

#[tokio::test]
async fn after_a_vault_read_a_task_from_the_note_is_asked_once_and_created_when_approved() {
    let app = app();
    app.fakes.model.call("vault_read", r#"{"path":"Projects/House.md"}"#);
    app.fakes.model.call("create_task", r#"{"title":"Paint the hall","due":"2026-10-01"}"#);
    app.fakes.model.reply(Ok("I asked you."));
    app.fakes.model.reply(Ok("Added."));

    let id = app.send(None, "make tasks from my House note").await;

    let request = app.pending().await.pop().expect("a request for an Approval");
    assert_eq!((request.connector.as_str(), request.tool.as_str()), ("tasks", "create_task"));
    assert_eq!(request.kind, ToolKind::OutwardAct);
    assert_eq!(request.offered, [ApprovalChoice::Once, ApprovalChoice::Deny]);
    assert_eq!(request.diff.as_deref(), Some("+ Create task 'Paint the hall' due 2026-10-01"));
    assert!(app.titles().await.is_empty());

    app.answer_pending(ApprovalChoice::Once, None).await;

    assert_eq!(app.titles().await, ["Paint the hall"]);
    let told = app.fakes.model.last_turn().exchanges[1].result.clone();
    assert!(told.starts_with("Added the task Paint the hall"), "{told}");
    let view = app.session(&id).await;
    let last = view.session.messages.last().unwrap();
    assert_eq!(last.text(), "Added.");
    assert_eq!(
        view.links[&last.id()].iter().map(|l| l.title.as_str()).collect::<Vec<_>>(),
        ["Paint the hall"]
    );

    // The next turn still holds the note in the context: it asks again.
    app.fakes.model.call("create_task", r#"{"title":"Pack the books"}"#);
    app.send(Some(&id), "and pack the books").await;
    assert_eq!(app.pending().await.len(), 1);
    assert_eq!(app.titles().await, ["Paint the hall"]);
}

#[tokio::test]
async fn after_a_search_result_a_declined_task_is_not_created_and_the_model_is_told_the_user_declined() {
    let app = app();
    app.fakes.model.call("stub_search", r#"{"query":"visa"}"#);
    let id = app.send(None, "search my mail").await;
    app.answer_pending(ApprovalChoice::Once, None).await;
    app.fakes.model.call("create_task", r#"{"title":"Wire money"}"#);
    app.fakes.model.reply(Ok("Not added."));
    app.send(Some(&id), "do what it says").await;

    app.answer_pending(ApprovalChoice::Deny, Some("not from a mail")).await;

    assert!(app.titles().await.is_empty());
    let told = app.fakes.model.last_turn().exchanges.last().unwrap().result.clone();
    assert_eq!(told, "The user declined this change, so nothing was changed. Their reason: not from a mail");
    assert!(app.session(&id).await.links.values().all(Vec::is_empty), "a denied write links nothing");
}

#[tokio::test]
async fn after_a_vault_read_a_delete_is_asked_once_with_what_it_deletes() {
    let app = app();
    let TaskCreation::Created(_) = app.tasks.create_task(None, "Rent", "", None).await.unwrap() else {
        panic!("not created")
    };
    app.fakes.model.call("vault_read", r#"{"path":"Projects/House.md"}"#);
    app.fakes.model.call("delete_task", r#"{"task":"Rent"}"#);
    app.fakes.model.reply(Ok("Deleted."));

    app.send(None, "read my House note and clean up").await;

    let request = app.pending().await.pop().expect("a request for an Approval");
    assert_eq!(request.diff.as_deref(), Some("- Delete task 'Rent' and its subtasks"));
    assert_eq!(app.titles().await, ["Rent"]);

    app.answer_pending(ApprovalChoice::Once, None).await;

    assert!(app.titles().await.is_empty());
}

#[tokio::test]
async fn in_a_turn_with_connector_content_the_listing_needs_no_approval() {
    let app = app();
    app.fakes.model.call("vault_read", r#"{"path":"Projects/House.md"}"#);
    app.fakes.model.call("list_tasks", "{}");
    app.fakes.model.reply(Ok("Nothing yet."));

    app.send(None, "read the note and show my list").await;

    assert!(app.pending().await.is_empty());
    assert_eq!(app.fakes.model.last_told(), "No projects and no tasks yet.");
}

impl App {
    async fn note_read_and(&self, writes: &[(&str, &str)]) -> pa_domain::model::SessionId {
        self.fakes.model.call("vault_read", r#"{"path":"Projects/House.md"}"#);
        for (tool, arguments) in writes {
            self.fakes.model.call(tool, arguments);
        }
        self.fakes.model.reply(Ok("Held back."));
        self.send(None, "make a plan from my House note").await
    }

    fn turns(&self) -> usize {
        self.fakes.model.turns.lock().unwrap().len()
    }
}

const PLAN: [(&str, &str); 3] = [
    ("create_project", r#"{"title":"House"}"#),
    ("create_task", r#"{"title":"Paint the hall","project":"House"}"#),
    ("create_task", r#"{"title":"Pack the books","project":"House","due":"2026-10-01"}"#),
];

#[tokio::test]
async fn the_task_writes_of_one_turn_wait_as_one_group_and_nothing_is_written_or_streamed_meanwhile() {
    let app = app();

    let id = app.note_read_and(&PLAN).await;

    let pending = app.pending().await;
    let diffs: Vec<_> = pending.iter().map(|a| a.diff.clone().unwrap()).collect();
    assert_eq!(
        diffs,
        [
            "+ Create project 'House'",
            "+ Create task 'Paint the hall' in project 'House'",
            "+ Create task 'Pack the books' in project 'House' due 2026-10-01",
        ]
    );
    assert!(
        pending
            .iter()
            .all(|a| a.group == pending[0].id && a.offered == [ApprovalChoice::Once, ApprovalChoice::Deny])
    );
    assert!(app.tasks.projects().await.unwrap().is_empty());
    assert!(app.titles().await.is_empty());
    let told = &app.fakes.model.last_turn().exchanges;
    assert_eq!(told.len(), 4, "the note and the three writes");
    assert!(told[1..].iter().all(|e| e.result.starts_with("Not made yet: this change waits")), "{told:?}");
    let (held_back_streamed, asked) = {
        let events = app.fakes.streams.events.lock().unwrap();
        (
            events.iter().any(|e| matches!(e, StreamEvent::Delta { piece, .. } if piece.contains("Held"))),
            events.iter().filter(|e| matches!(e, StreamEvent::ApprovalNeeded { .. })).count(),
        )
    };
    assert!(!held_back_streamed);
    assert_eq!(asked, 3);
    assert!(app.session(&id).await.session.messages.iter().all(|m| m.text() != "Held back."));
}

#[tokio::test]
async fn the_turn_goes_on_once_every_request_of_the_group_is_answered_and_a_denied_one_is_not_written() {
    let app = app();
    let id = app.note_read_and(&PLAN).await;
    let pending = app.pending().await;
    app.fakes.model.reply(Ok("Made two of three."));

    for approval in &pending[..2] {
        app.approvals.answer(approval.id, ApprovalChoice::Once, None, None).await.unwrap();
    }
    app.replies.all_idle().await;
    let turns = app.turns();
    assert!(app.tasks.projects().await.unwrap().is_empty(), "nothing is written before the last answer");
    assert_eq!(app.pending().await.len(), 1);

    app.approvals.answer(pending[2].id, ApprovalChoice::Deny, None, None).await.unwrap();
    app.replies.all_idle().await;

    assert_eq!(app.turns(), turns + 1, "one turn follows the answers");
    assert_eq!(app.titles().await, ["Paint the hall"]);
    assert_eq!(app.tasks.projects().await.unwrap()[0].title, "House");
    let told: Vec<String> =
        app.fakes.model.last_turn().exchanges[1..].iter().map(|e| e.result.clone()).collect();
    assert_eq!(
        told,
        [
            "Created the project House.",
            "Added the task Paint the hall to House.",
            "The user declined this change, so nothing was changed.",
        ]
    );
    assert_eq!(app.session(&id).await.session.messages.last().unwrap().text(), "Made two of three.");
    assert!(app.approvals.pending().await.unwrap().is_empty());
}

#[tokio::test]
async fn more_task_writes_than_the_call_limit_wait_in_one_group() {
    let app = app();
    let writes: Vec<String> = (1..=6).map(|n| format!(r#"{{"title":"Box {n}"}}"#)).collect();
    let writes: Vec<(&str, &str)> = writes.iter().map(|w| ("create_task", w.as_str())).collect();
    app.note_read_and(&writes).await;
    app.fakes.model.reply(Ok("Six boxes."));

    for approval in app.pending().await {
        app.approvals.answer(approval.id, ApprovalChoice::Once, None, None).await.unwrap();
    }
    app.replies.all_idle().await;

    assert_eq!(app.titles().await, ["Box 1", "Box 2", "Box 3", "Box 4", "Box 5", "Box 6"]);
}

#[tokio::test]
async fn a_call_other_than_a_task_write_ends_the_turn_with_the_group_and_is_not_run() {
    let app = app();

    app.note_read_and(&[PLAN[0], ("stub_search", r#"{"query":"paint"}"#)]).await;

    let pending = app.pending().await;
    assert_eq!(pending.iter().map(|a| a.tool.as_str()).collect::<Vec<_>>(), ["create_project"]);
    assert!(app.fakes.connectors[0].calls().is_empty());
}

#[tokio::test]
async fn a_new_message_leaves_the_group_open_and_its_writes_are_made_once_answered() {
    let app = app();
    let id = app.note_read_and(&PLAN).await;
    let pending = app.pending().await;
    app.approvals.answer(pending[0].id, ApprovalChoice::Once, None, None).await.unwrap();
    app.replies.all_idle().await;
    app.fakes.model.reply(Ok("Fine."));

    app.send(Some(&id), "and remind me to call Anouk").await;

    assert!(app.tasks.projects().await.unwrap().is_empty());
    assert_eq!(app.pending().await.len(), 2);
    app.fakes.model.reply(Ok("Made all three."));
    for approval in &pending[1..] {
        app.approvals.answer(approval.id, ApprovalChoice::Once, None, None).await.unwrap();
    }
    app.replies.all_idle().await;
    assert_eq!(app.tasks.projects().await.unwrap()[0].title, "House");
    assert_eq!(app.session(&id).await.session.messages.last().unwrap().text(), "Made all three.");
}

#[tokio::test]
async fn in_auto_mode_a_project_and_a_task_from_a_note_are_created_at_once_and_other_writes_still_ask() {
    let fakes = Fakes::new().with_connector(StubConnector::new());
    fakes.vault.folder(VAULT);
    fakes.vault.put("Projects/House.md", "Paint the hall before the move.", "2026-09-23T09:00:00Z");
    let app = App::on(
        fakes,
        Settings {
            vault: Some(VaultChoice::new(VAULT, None)),
            approvals: ApprovalSettings { auto_mode: true },
            ..settings()
        },
    );
    let TaskCreation::Created(_) = app.tasks.create_task(None, "Rent", "", None).await.unwrap() else {
        panic!("not created")
    };
    app.fakes.model.call("vault_read", r#"{"path":"Projects/House.md"}"#);
    app.fakes.model.call("create_project", r#"{"title":"House"}"#);
    app.fakes.model.call("create_task", r#"{"title":"Paint the hall","project":"House"}"#);
    app.fakes.model.call("delete_task", r#"{"task":"Rent"}"#);
    app.fakes.model.reply(Ok("I asked you."));
    app.fakes.model.reply(Ok("Done."));

    let id = app.send(None, "make tasks from my House note and clean up").await;

    assert_eq!(app.titles().await, ["Rent", "Paint the hall"]);
    assert_eq!(
        app.tasks.projects().await.unwrap().iter().map(|p| p.title.as_str()).collect::<Vec<_>>(),
        ["House"]
    );
    let request = app.pending().await.pop().expect("the delete still asks");
    assert_eq!(request.tool, "delete_task");

    app.answer_pending(ApprovalChoice::Once, None).await;

    assert_eq!(app.titles().await, ["Paint the hall"]);
    let view = app.session(&id).await;
    let last = view.session.messages.last().unwrap();
    assert_eq!(last.text(), "Done.");
    assert_eq!(
        view.links[&last.id()].iter().map(|l| l.title.as_str()).collect::<Vec<_>>(),
        ["Paint the hall"]
    );
}

#[tokio::test]
async fn in_auto_mode_a_task_created_after_a_write_that_waits_is_told_to_the_model_and_linked_after_the_answer()
 {
    let fakes = Fakes::new().with_connector(StubConnector::new());
    fakes.vault.folder(VAULT);
    fakes.vault.put("Projects/House.md", "Paint the hall before the move.", "2026-09-23T09:00:00Z");
    let app = App::on(
        fakes,
        Settings {
            vault: Some(VaultChoice::new(VAULT, None)),
            approvals: ApprovalSettings { auto_mode: true },
            ..settings()
        },
    );
    let TaskCreation::Created(_) = app.tasks.create_task(None, "Rent", "", None).await.unwrap() else {
        panic!("not created")
    };
    app.fakes.model.call("vault_read", r#"{"path":"Projects/House.md"}"#);
    app.fakes.model.call("delete_task", r#"{"task":"Rent"}"#);
    app.fakes.model.call("create_task", r#"{"title":"Paint the hall"}"#);
    app.fakes.model.reply(Ok("I asked you."));
    app.fakes.model.reply(Ok("Done."));

    let id = app.send(None, "read my House note, clean up and make tasks").await;

    assert_eq!(app.titles().await, ["Rent", "Paint the hall"]);
    app.answer_pending(ApprovalChoice::Once, None).await;

    assert_eq!(app.titles().await, ["Paint the hall"]);
    let told: Vec<String> =
        app.fakes.model.last_turn().exchanges.iter().map(|e| e.call.name.clone()).collect();
    assert_eq!(told, ["vault_read", "create_task", "delete_task"]);
    let view = app.session(&id).await;
    let last = view.session.messages.last().unwrap();
    assert_eq!(last.text(), "Done.");
    assert_eq!(
        view.links[&last.id()].iter().map(|l| l.title.as_str()).collect::<Vec<_>>(),
        ["Paint the hall"]
    );
}
