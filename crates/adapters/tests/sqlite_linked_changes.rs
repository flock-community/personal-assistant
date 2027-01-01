//! The user's changes to Linked Tasks over the real store (ADR 0049): the change is stored in the same transaction as the
//! Task's, one per item, oldest first, and a failure of either leaves neither.

use std::sync::Arc;

use pa_adapters::outbound::persistence::SqliteStore;
use pa_application::port::inbound::{TaskEdit, Tasks};
use pa_application::port::outbound::{SyncStore, TaskStore};
use pa_application::service::{Ports, Syncs, TaskService};
use pa_application::testing::Fakes;
use pa_domain::model::ApprovalId;
use pa_domain::model::TaskId;
use pa_domain::tasks::{
    Author, CONSENT_VERSION, Change, Consent, ExtensionSettings, Fields, Kept, PendingChange, RemoteProject,
    RemoteTask, Replaced,
};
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
        connector: "acme".into(),
        external_id: id.into(),
        change: Change::Done(done),
        key: key.into(),
        author: Author::User,
        made_at: "2026-11-19T08:00:00Z".parse().unwrap(),
        attempts: 0,
        tried: None,
        tried_edit: Replaced::default(),
    }
}

/// A file database with the linked Project "Shopping", the Linked Task "Milk" with the linked Subtask "Oat", and the
/// service over it.
fn seeded() -> (TempDir, SqliteStore, TaskService) {
    let dir = TempDir::new().unwrap();
    let store = SqliteStore::open(&dir.path().join("a.db")).unwrap();
    let project = store
        .put_linked_project(
            "acme",
            "Acme",
            &RemoteProject { id: "p1".into(), name: "Shopping".into(), archived: false },
        )
        .unwrap();
    store
        .save_extension_settings(
            "acme",
            &ExtensionSettings {
                connected_at: Some("2026-11-19T08:00:00Z".parse().unwrap()),
                consent: Some(Consent { id: ApprovalId::mint(), version: CONSENT_VERSION }),
                kept: Kept::All,
                interval_minutes: 5,
            },
        )
        .unwrap();
    let milk = store.put_linked_task("acme", project, &remote("t1", None, "Milk")).unwrap();
    store.put_linked_subtask("acme", milk, &remote("s1", Some("t1"), "Oat")).unwrap();
    let ports = Ports {
        tasks: Arc::new(store.clone()),
        sync: Arc::new(store.clone()),
        transactions: Arc::new(store.clone()),
        ..Fakes::new().ports()
    };
    let syncs = Arc::new(Syncs::new(&ports));
    (dir, store, TaskService::new(ports, syncs))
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

    store.note_attempt("k1", &Replaced::default()).unwrap();
    store.note_attempt("k1", &Replaced::default()).unwrap();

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
        stored.iter().map(|c| (c.external_id.as_str(), c.done_value().unwrap())).collect::<Vec<_>>(),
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

fn edit(id: &str, key: &str) -> PendingChange {
    PendingChange { change: Change::Edit, ..change(id, true, key) }
}

#[test]
fn a_done_change_and_an_edit_change_wait_for_one_item_together_and_note_attempt_keeps_no_done_value_for_an_edit()
 {
    let (_dir, store, _) = seeded();
    store.add_change(&change("t1", true, "k1")).unwrap();
    store.add_change(&edit("t1", "k2")).unwrap();

    store.note_attempt("k2", &Replaced::default()).unwrap();

    let stored = store.pending_changes().unwrap();
    assert_eq!(stored.iter().map(|c| c.change).collect::<Vec<_>>(), [Change::Done(true), Change::Edit]);
    assert_eq!((stored[1].attempts, stored[1].tried.clone()), (1, None));
    assert!(store.add_change(&edit("t1", "k3")).is_err(), "a second edit for one item");
}

fn local(store: &SqliteStore, id: &str) -> Fields {
    let item = store.linked("acme").unwrap().into_iter().find(|i| i.external_id == id).unwrap();
    Fields { title: item.title, description: item.description, due: item.due }
}

#[tokio::test]
async fn editing_a_linked_task_stores_the_edit_with_the_change_and_a_failed_store_leaves_neither() {
    let (dir, store, service) = seeded();
    let milk = store.all_tasks().unwrap().remove(0);
    store
        .save_agreed(
            "acme",
            "t1",
            &Fields { title: "Milk".into(), description: String::new(), due: None },
            &Replaced { title: Some("old".into()), ..Replaced::default() },
        )
        .unwrap();

    let edited = service.edit_task(milk.id, " Oat milk ", "two", None).await.unwrap();

    assert!(
        matches!(edited, TaskEdit::Edited(ref t) if t.title == "Oat milk" && t.link.as_ref().unwrap().pending)
    );
    assert_eq!(store.pending_changes().unwrap().iter().map(|c| c.change).collect::<Vec<_>>(), [Change::Edit]);
    assert_eq!(local(&store, "t1").title, "Oat milk");
    let item = store.linked("acme").unwrap().remove(0);
    assert_eq!(item.agreed.unwrap().title, "Milk", "the agreed values are not the user's");
    assert!(item.replaced.is_empty(), "a new edit clears the mark");

    Connection::open(dir.path().join("a.db"))
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER no_changes BEFORE INSERT ON pending_changes BEGIN SELECT RAISE(ABORT, 'no'); END",
        )
        .unwrap();
    store.remove_change(&store.pending_changes().unwrap()[0].key).unwrap();
    assert!(service.edit_task(milk.id, "Soy milk", "", None).await.is_err());
    assert_eq!(local(&store, "t1").title, "Oat milk", "the edit is rolled back with its change");
}

#[tokio::test]
async fn the_replaced_values_survive_a_reopen_and_dismissing_clears_them_and_a_cleared_due_day_is_kept_apart()
{
    let (dir, store, service) = seeded();
    let replaced = Replaced { title: Some("mine".into()), description: None, due: Some(None) };
    let agreed = Fields { title: "Milk".into(), description: String::new(), due: None };
    store.save_agreed("acme", "s1", &agreed, &replaced).unwrap();

    let reopened = SqliteStore::open(&dir.path().join("a.db")).unwrap();
    let subtask = reopened.all_subtasks().unwrap().remove(0);
    assert_eq!(*subtask.link.as_ref().unwrap().replaced, replaced);

    let dismissed = service.dismiss_replaced_subtask(subtask.id).await.unwrap().unwrap();
    assert!(dismissed.link.unwrap().replaced.is_empty());
    assert_eq!(service.dismiss_replaced_task(TaskId::mint()).await.unwrap(), None);
}

#[test]
fn the_values_the_last_send_of_an_edit_carried_are_stored_with_the_change() {
    let (_dir, store, _) = seeded();
    store.add_change(&edit("t1", "k1")).unwrap();
    let sent = Replaced { title: Some("Oat milk".into()), due: Some(None), ..Replaced::default() };

    store.note_attempt("k1", &sent).unwrap();

    assert_eq!(store.pending_changes().unwrap()[0].tried_edit, sent);
}

fn kind(id: &str, change: Change, key: &str) -> PendingChange {
    PendingChange { change, ..change_of(id, key) }
}

fn change_of(id: &str, key: &str) -> PendingChange {
    change(id, true, key)
}

#[test]
fn a_create_and_a_delete_are_stored_and_come_back_with_their_kind_one_per_item_and_kind() {
    let (_dir, store, _) = seeded();
    let local = "00000000-0000-4000-8000-0000000000aa";
    store.add_change(&kind(local, Change::Create, "c1")).unwrap();
    store.add_change(&kind("t1", Change::Delete, "d1")).unwrap();

    let stored = store.pending_changes().unwrap();
    assert_eq!(stored.iter().map(|c| c.change).collect::<Vec<_>>(), [Change::Create, Change::Delete]);
    assert!(store.add_change(&kind(local, Change::Create, "c2")).is_err(), "one create per item");
    assert!(store.add_change(&kind("t1", Change::Delete, "d2")).is_err(), "one delete per item");
    store.add_change(&kind("t1", Change::Edit, "e1")).unwrap();
    store.note_attempt("c1", &Replaced::default()).unwrap();
    assert_eq!(store.pending_changes().unwrap()[0].attempts, 1);
    assert_eq!(store.pending_changes().unwrap()[0].tried, None, "a create has no value tried");
}

fn add_unlinked_task(store: &SqliteStore, title: &str) -> pa_domain::tasks::Task {
    let project = store.projects().unwrap()[0].id;
    let task = pa_domain::tasks::Task {
        id: TaskId::mint(),
        project: Some(project),
        title: title.into(),
        description: "a dozen".into(),
        done: false,
        due: "2026-12-01".parse().ok(),
        link: None,
        repeats: None,
        unsent: None,
    };
    assert!(store.add_task(&task).unwrap());
    task
}

#[test]
fn an_unsent_item_gives_what_a_create_needs_and_a_linked_one_or_an_unknown_one_gives_none() {
    let (_dir, store, _) = seeded();
    let eggs = add_unlinked_task(&store, "Eggs");
    let milk = store.all_tasks().unwrap().remove(0);
    let soy = pa_domain::tasks::Subtask {
        id: pa_domain::model::SubtaskId::mint(),
        task: milk.id,
        title: "Soy".into(),
        description: String::new(),
        done: false,
        due: None,
        link: None,
        repeats: None,
        unsent: None,
        below: Vec::new(),
    };
    store.add_subtask(&soy).unwrap();
    let under_eggs =
        pa_domain::tasks::Subtask { id: pa_domain::model::SubtaskId::mint(), task: eggs.id, ..soy.clone() };
    store.add_subtask(&under_eggs).unwrap();

    let item = store.unsent_item("acme", &eggs.id.to_string()).unwrap().unwrap();
    assert_eq!(
        (
            item.title.as_str(),
            item.description.as_str(),
            item.due,
            item.project.as_deref(),
            item.task,
            item.parent
        ),
        ("Eggs", "a dozen", "2026-12-01".parse().ok(), Some("p1"), None, None)
    );
    let sub = store.unsent_item("acme", &soy.id.to_string()).unwrap().unwrap();
    assert_eq!(
        (sub.task, sub.parent.as_deref(), sub.project.as_deref()),
        (Some(milk.id.to_string()), Some("t1"), Some("p1"))
    );
    let waiting = store.unsent_item("acme", &under_eggs.id.to_string()).unwrap().unwrap();
    assert_eq!(waiting.parent, None, "its Task has no id yet");
    assert_eq!(store.unsent_item("acme", &milk.id.to_string()).unwrap(), None, "linked");
    assert_eq!(store.unsent_item("acme", &TaskId::mint().to_string()).unwrap(), None);
}

#[test]
fn link_created_links_the_item_and_agrees_on_the_answer_and_keeps_its_place() {
    let (_dir, store, _) = seeded();
    let eggs = add_unlinked_task(&store, "Eggs");
    let answer =
        RemoteTask { title: "Eggs".into(), description: "a dozen".into(), ..remote("n1", None, "Eggs") };

    assert!(store.link_created("acme", &eggs.id.to_string(), &answer).unwrap());

    let linked = store.all_tasks().unwrap();
    assert_eq!(linked.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Milk", "Eggs"]);
    assert_eq!(linked[1].link.as_ref().unwrap().external_id, "n1");
    let item = store.linked("acme").unwrap().into_iter().find(|i| i.external_id == "n1").unwrap();
    assert_eq!(item.agreed.unwrap().description, "a dozen");
    assert_eq!(item.local_id, eggs.id.to_string());
    assert!(!store.link_created("acme", &eggs.id.to_string(), &answer).unwrap(), "already linked");
    assert!(!store.link_created("acme", &TaskId::mint().to_string(), &answer).unwrap());
}

#[test]
fn link_created_removes_the_copy_a_read_made_and_keeps_the_rank_of_the_original() {
    let (_dir, store, _) = seeded();
    let eggs = add_unlinked_task(&store, "Eggs");
    let other = add_unlinked_task(&store, "After");
    // A read brought the new task in before the answer: a second Task, last in the Rank, with a linked Subtask.
    let project = store.projects().unwrap()[0].id;
    let copy = store.put_linked_task("acme", project, &remote("n1", None, "Eggs")).unwrap();
    store.put_linked_subtask("acme", copy, &remote("n2", Some("n1"), "From Acme")).unwrap();
    assert_eq!(store.all_tasks().unwrap().len(), 4);

    assert!(store.link_created("acme", &eggs.id.to_string(), &remote("n1", None, "Eggs")).unwrap());

    let titles: Vec<String> = store.all_tasks().unwrap().into_iter().map(|t| t.title).collect();
    assert_eq!(titles, ["Milk", "Eggs", "After"], "one Eggs, in the place of the original");
    let tasks = store.all_tasks().unwrap();
    assert_eq!(tasks[1].id, eggs.id);
    assert_eq!(tasks[2].id, other.id);
    let subtasks = store.all_subtasks().unwrap();
    let moved = subtasks.iter().find(|s| s.title == "From Acme").unwrap();
    assert_eq!(moved.task, eggs.id, "the copy's Subtasks follow to the original");
    assert!(store.all_tasks().unwrap().iter().all(|t| t.id != copy));
}

#[test]
fn link_created_for_a_subtask_removes_the_copy_a_read_made_and_sets_its_parent() {
    let (_dir, store, _) = seeded();
    let milk = store.all_tasks().unwrap().remove(0);
    let soy = pa_domain::tasks::Subtask {
        id: pa_domain::model::SubtaskId::mint(),
        task: milk.id,
        title: "Soy".into(),
        description: String::new(),
        done: false,
        due: None,
        link: None,
        repeats: None,
        unsent: None,
        below: Vec::new(),
    };
    store.add_subtask(&soy).unwrap();
    store.put_linked_subtask("acme", milk.id, &remote("n5", Some("t1"), "Soy")).unwrap();
    assert_eq!(store.all_subtasks().unwrap().len(), 3);

    assert!(store.link_created("acme", &soy.id.to_string(), &remote("n5", Some("t1"), "Soy")).unwrap());

    let subtasks = store.all_subtasks().unwrap();
    assert_eq!(subtasks.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["Oat", "Soy"]);
    assert_eq!(subtasks[1].id, soy.id);
    assert_eq!(subtasks[1].link.as_ref().unwrap().external_id, "n5");
}

#[test]
fn delete_unsent_deletes_an_item_with_no_link_and_nothing_that_is_linked() {
    let (_dir, store, _) = seeded();
    let eggs = add_unlinked_task(&store, "Eggs");
    let milk = store.all_tasks().unwrap().remove(0);
    let oat = store.all_subtasks().unwrap().remove(0);

    assert!(!store.delete_unsent(&milk.id.to_string()).unwrap(), "a linked Task is not deleted this way");
    assert!(!store.delete_unsent(&oat.id.to_string()).unwrap());
    assert!(store.delete_unsent(&eggs.id.to_string()).unwrap());

    assert_eq!(store.all_tasks().unwrap().len(), 1);
    assert_eq!(store.all_subtasks().unwrap().len(), 1);
}

#[tokio::test]
async fn deleting_a_linked_task_stores_a_delete_with_the_change_and_a_failed_store_leaves_neither() {
    let (dir, store, service) = seeded();
    let milk = store.all_tasks().unwrap().remove(0);
    store.add_change(&kind("t1", Change::Edit, "e1")).unwrap();

    let deleted = service.delete_task(milk.id).await.unwrap().unwrap();

    assert!(deleted.link.as_ref().unwrap().deleting);
    let stored = store.pending_changes().unwrap();
    assert_eq!(
        stored.iter().map(|c| (c.change, c.external_id.as_str())).collect::<Vec<_>>(),
        [(Change::Delete, "t1")],
        "the edit is dropped"
    );
    assert!(service.all_tasks().await.unwrap().iter().all(|t| t.id != milk.id), "hidden");
    assert!(service.all_subtasks().await.unwrap().iter().all(|s| s.title != "Oat"), "its Subtask too");
    assert!(store.all_tasks().unwrap().iter().any(|t| t.id == milk.id), "kept until the Connector answered");

    // A store that fails the second write leaves neither the mark nor the change.
    store.remove_change(&store.pending_changes().unwrap()[0].key).unwrap();
    Connection::open(dir.path().join("a.db"))
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER no_deletes BEFORE INSERT ON pending_changes WHEN NEW.kind = 'delete' BEGIN SELECT RAISE(ABORT, 'no'); END",
        )
        .unwrap();
    assert!(service.delete_task(milk.id).await.is_err());
    assert!(store.pending_changes().unwrap().iter().all(|c| c.change != Change::Delete));
    assert!(service.all_tasks().await.unwrap().iter().any(|t| t.id == milk.id));
}

#[tokio::test]
async fn the_store_says_where_each_subtask_sits_and_deleting_one_hides_those_below_it() {
    let (_dir, store, service) = seeded();
    let milk = store.all_tasks().unwrap().remove(0);
    store.put_linked_subtask("acme", milk.id, &remote("s3", Some("s1"), "Barista")).unwrap();

    let items = store.linked("acme").unwrap();
    let place = |id: &str| {
        let item = items.iter().find(|i| i.external_id == id).unwrap();
        (item.task.clone(), item.parent.clone())
    };
    assert_eq!(place("t1"), (None, None));
    assert_eq!(place("s1"), (Some(milk.id.to_string()), Some("t1".into())));
    assert_eq!(place("s3"), (Some(milk.id.to_string()), Some("s1".into())));
    let [oat, barista] = <[_; 2]>::try_from(service.all_subtasks().await.unwrap()).unwrap();
    assert_eq!((oat.below.as_slice(), barista.below.as_slice()), ([barista.id].as_slice(), [].as_slice()));

    service.delete_subtask(oat.id).await.unwrap();

    assert!(service.all_subtasks().await.unwrap().is_empty(), "Barista is hidden with Oat");
    store.delete_linked("acme", "s1").unwrap();
    assert_eq!(store.all_subtasks().unwrap().len(), 1, "the store removes only the one it is told to");
}

#[test]
fn counting_an_attempt_keeps_what_a_delete_replaced() {
    let (_dir, store, _) = seeded();
    let mut delete = kind("t1", Change::Delete, "d1");
    delete.tried = Some(("c1".into(), true));
    store.add_change(&delete).unwrap();

    store.note_attempt("d1", &Replaced::default()).unwrap();

    let stored = store.pending_changes().unwrap().remove(0);
    assert_eq!((stored.attempts, stored.tried), (1, Some(("c1".into(), true))));
}

#[test]
fn two_connectors_with_the_same_ids_keep_their_rows_points_settings_and_changes_apart() {
    let (_dir, store, _) = seeded();
    let project = store
        .put_linked_project(
            "bolt",
            "Bolt",
            &RemoteProject { id: "p1".into(), name: "Work".into(), archived: false },
        )
        .unwrap();
    let report = store.put_linked_task("bolt", project, &remote("t1", None, "Report")).unwrap();
    store.put_linked_subtask("bolt", report, &remote("s1", Some("t1"), "Draft")).unwrap();
    let titles = |connector: &str| -> Vec<String> {
        store.linked(connector).unwrap().into_iter().map(|item| item.title).collect()
    };
    assert_eq!(
        (titles("acme"), titles("bolt")),
        (vec!["Milk".to_string(), "Oat".to_string()], vec!["Report".to_string(), "Draft".to_string()])
    );

    store.save_sync_point("acme", "a1").unwrap();
    store.save_sync_point("bolt", "b1").unwrap();
    store.clear_sync_point("acme").unwrap();
    assert_eq!(
        (store.sync_point("acme").unwrap(), store.sync_point("bolt").unwrap()),
        (None, Some("b1".to_string()))
    );
    let bolt = ExtensionSettings { interval_minutes: 15, ..ExtensionSettings::default() };
    store.save_extension_settings("bolt", &bolt).unwrap();
    assert_eq!(store.extension_settings("acme").unwrap().interval_minutes, 5);
    assert_eq!(store.extension_settings("bolt").unwrap().interval_minutes, 15);
    let work = RemoteProject { id: "p1".into(), name: "Work".into(), archived: false };
    store.put_connector_project("bolt", &work).unwrap();
    let listed = |connector: &str| store.connector_projects(connector).unwrap().len();
    assert_eq!((listed("acme"), listed("bolt")), (0, 1));

    store.add_change(&change("t1", true, "k-acme")).unwrap();
    store.add_change(&PendingChange { connector: "bolt".into(), ..change("t1", true, "k-bolt") }).unwrap();
    store.remove_change("k-acme").unwrap();
    let waiting: Vec<String> = store.pending_changes().unwrap().into_iter().map(|c| c.connector).collect();
    assert_eq!(waiting, ["bolt"]);

    assert!(store.complete_linked("acme", "t1").unwrap());
    let done = |title: &str| store.all_tasks().unwrap().into_iter().find(|t| t.title == title).unwrap().done;
    assert!(done("Milk") && !done("Report"));
    store.unlink_project("acme", "p1").unwrap();
    assert_eq!(
        (titles("acme"), titles("bolt")),
        (Vec::<String>::new(), vec!["Report".to_string(), "Draft".to_string()])
    );
}

#[tokio::test]
async fn a_create_answered_after_the_user_ticked_both_the_copy_and_the_original_links_the_original() {
    use pa_application::port::inbound::TaskCreation;
    use pa_application::port::outbound::ExtensionError;
    use pa_domain::tasks::TaskChanges;

    let (_dir, store, service) = seeded();
    let fakes = Fakes::new().with_task_extension();
    let fake = fakes.task_extension.clone().unwrap();
    let ports = Ports {
        tasks: Arc::new(store.clone()),
        sync: Arc::new(store.clone()),
        transactions: Arc::new(store.clone()),
        ..fakes.ports()
    };
    let syncs = Syncs::new(&ports);
    let sync = syncs.get("acme").unwrap();
    let project = store.projects().unwrap()[0].id;
    let TaskCreation::Created(eggs) = service.create_task(Some(project), "Eggs", "", None).await.unwrap()
    else {
        panic!("created")
    };
    // The create reaches the Connector but its answer is lost; the next read brings the Connector's copy in next to the
    // original.
    fake.read(TaskChanges { next: "token-2".into(), ..TaskChanges::default() });
    fake.create_with(Err(ExtensionError("timed out".into())));
    sync.run().await;
    fake.read(TaskChanges {
        tasks: vec![remote("n1", None, "Eggs")],
        next: "token-3".into(),
        ..TaskChanges::default()
    });
    fake.create_with(Err(ExtensionError("timed out".into())));
    sync.run().await;
    let copy = store
        .all_tasks()
        .unwrap()
        .into_iter()
        .find(|t| t.link.as_ref().is_some_and(|l| l.external_id == "n1"))
        .expect("the copy");
    // The user ticks both. The completion of the copy waits (its send fails), as the Connector answers the create.
    service.set_task_done(copy.id, true).await.unwrap();
    service.set_task_done(eggs.id, true).await.unwrap();
    fake.read(TaskChanges { next: "token-4".into(), ..TaskChanges::default() });
    fake.create_with(Ok(Some(remote("n1", None, "Eggs"))));

    sync.run().await;

    let view = sync.view().await.unwrap();
    assert_eq!(view.status.problem, None, "linking the answer is stored");
    let item = store.linked("acme").unwrap().into_iter().find(|i| i.external_id == "n1").unwrap();
    assert_eq!(item.local_id, eggs.id.to_string(), "the original is linked and the copy is gone");
}
