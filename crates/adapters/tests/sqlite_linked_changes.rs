//! The user's changes to Linked Tasks over the real store (ADR 0049): the change is stored in the same transaction as the
//! Task's, one per item, oldest first, and a failure of either leaves neither.

use std::sync::Arc;

use pa_adapters::outbound::persistence::SqliteStore;
use pa_application::port::inbound::Tasks;
use pa_application::port::outbound::{SyncStore, TaskStore};
use pa_application::service::{Ports, TaskService};
use pa_application::testing::Fakes;
use pa_domain::tasks::{Author, PendingChange, RemoteProject, RemoteTask};
use rusqlite::Connection;
use tempfile::TempDir;

fn remote(id: &str, parent: Option<&str>, title: &str) -> RemoteTask {
    RemoteTask {
        id: id.into(),
        project_id: "p1".into(),
        parent: parent.map(str::to_string),
        title: title.into(),
        description: String::new(),
        done: false,
        due: None,
        repeats: None,
    }
}

fn change(id: &str, done: bool, key: &str) -> PendingChange {
    PendingChange {
        connector: "todoist".into(),
        external_id: id.into(),
        done,
        key: key.into(),
        author: Author::User,
        made_at: "2026-11-19T08:00:00Z".parse().unwrap(),
        attempts: 0,
        tried: None,
    }
}

/// A file database with the linked Project "Shopping", the Linked Task "Milk" with the linked Subtask "Oat", and the
/// service over it.
fn seeded() -> (TempDir, SqliteStore, TaskService) {
    let dir = TempDir::new().unwrap();
    let store = SqliteStore::open(&dir.path().join("a.db")).unwrap();
    let project = store
        .put_linked_project(
            "todoist",
            &RemoteProject { id: "p1".into(), name: "Shopping".into(), archived: false },
        )
        .unwrap();
    let milk = store.put_linked_task("todoist", project, &remote("t1", None, "Milk")).unwrap();
    store.put_linked_subtask("todoist", milk, &remote("s1", Some("t1"), "Oat")).unwrap();
    let ports = Ports {
        tasks: Arc::new(store.clone()),
        sync: Arc::new(store.clone()),
        transactions: Arc::new(store.clone()),
        ..Fakes::new().ports()
    };
    (dir, store, TaskService::new(ports))
}

#[test]
fn changes_come_back_oldest_first_one_per_item_and_leave_by_key() {
    let (_dir, store, _) = seeded();
    store.add_change(&change("t1", true, "k1")).unwrap();
    store.add_change(&change("s1", true, "k2")).unwrap();

    let stored = store.pending_changes().unwrap();
    assert_eq!(stored, [change("t1", true, "k1"), change("s1", true, "k2")]);
    assert!(store.add_change(&change("t1", false, "k3")).is_err(), "a second change for one item");
    store.remove_change("k1").unwrap();
    assert_eq!(store.pending_changes().unwrap(), [change("s1", true, "k2")]);
    store.remove_change("unknown").unwrap();
}

#[test]
fn counting_an_attempt_keeps_the_key_and_done_value_tried_and_a_stored_tried_comes_back() {
    let (_dir, store, _) = seeded();
    store.add_change(&change("t1", true, "k1")).unwrap();
    store
        .add_change(&PendingChange { tried: Some(("k0".into(), false)), ..change("s1", true, "k2") })
        .unwrap();

    store.note_attempt("k1").unwrap();
    store.note_attempt("k1").unwrap();

    let stored = store.pending_changes().unwrap();
    assert_eq!((stored[0].attempts, stored[0].tried.clone()), (2, Some(("k1".to_string(), true))));
    assert_eq!((stored[1].attempts, stored[1].tried.clone()), (0, Some(("k0".to_string(), false))));
}

#[tokio::test]
async fn ticking_a_linked_task_stores_its_done_mark_and_the_changes_together_and_the_listing_says_pending() {
    let (_dir, store, service) = seeded();
    let milk = store.all_tasks().unwrap().remove(0);

    let ticked = service.set_task_done(milk.id, true).await.unwrap().unwrap();

    assert!(ticked.done && ticked.link.as_ref().unwrap().pending);
    let stored = store.pending_changes().unwrap();
    assert_eq!(
        stored.iter().map(|c| (c.external_id.as_str(), c.done)).collect::<Vec<_>>(),
        [("s1", true), ("t1", true)]
    );
    assert!(store.all_subtasks().unwrap()[0].done);
    let listed = service.all_tasks().await.unwrap();
    assert!(listed[0].link.as_ref().unwrap().pending);

    store.remove_change(&stored[1].key).unwrap();
    assert!(!service.all_tasks().await.unwrap()[0].link.as_ref().unwrap().pending);
}

#[tokio::test]
async fn when_storing_the_change_fails_the_task_is_not_changed_either() {
    let (dir, store, service) = seeded();
    let milk = store.all_tasks().unwrap().remove(0);
    Connection::open(dir.path().join("a.db"))
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER no_changes BEFORE INSERT ON pending_changes BEGIN SELECT RAISE(ABORT, 'no'); END",
        )
        .unwrap();

    assert!(service.set_task_done(milk.id, true).await.is_err());

    assert!(!store.all_tasks().unwrap()[0].done);
    assert!(!store.all_subtasks().unwrap()[0].done);
    assert!(store.pending_changes().unwrap().is_empty());
}
