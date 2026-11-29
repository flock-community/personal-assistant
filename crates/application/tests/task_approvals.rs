//! ADR 0065: a task write in a turn that holds Connector content asks for an Approval Once; in a turn without it, the
//! task tools write at once.

mod support;

use pa_application::port::inbound::{Approvals, TaskCreation, Tasks};
use pa_application::settings::Settings;
use pa_application::testing::{Fakes, StubConnector};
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
        self.approvals.answer(pending[0].id, choice, reason.map(str::to_string)).await.unwrap();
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
    assert_eq!(app.session(&id).await.session.messages.last().unwrap().text(), "Added.");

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
