//! ADR 0046: two task Extensions are connected at the same time and nothing of one reaches the other. The two use the
//! same project id and the same task id on purpose: only the Connector's name keeps their rows apart.

mod support;

use std::sync::Arc;

use pa_application::port::inbound::{SyncChange, TaskSync, Tasks};
use pa_application::port::outbound::{SyncStore, TaskStore};
use pa_application::service::Services;
use pa_application::testing::{FakeTaskExtension, Fakes};
use pa_domain::context::TokenCounter;
use pa_domain::tasks::{Change, Completion, Kept, RemoteProject, RemoteTask, TaskChanges};
use support::estimate;

struct Two {
    fakes: Fakes,
    services: Services,
    acme: Arc<FakeTaskExtension>,
    bolt: Arc<FakeTaskExtension>,
}

fn two() -> Two {
    let fakes = Fakes::new().with_task_extension().with_second_task_extension();
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let services = Services::new(fakes.ports(), support::settings(), tokens).unwrap();
    let (acme, bolt) = (fakes.task_extension.clone().unwrap(), fakes.second_task_extension.clone().unwrap());
    Two { fakes, services, acme, bolt }
}

fn remote(title: &str, done: bool) -> RemoteTask {
    RemoteTask {
        id: "t1".into(),
        project_id: "p1".into(),
        parent: None,
        title: title.into(),
        description: String::new(),
        done,
        due: None,
        repeats: None,
    }
}

fn everything(project: &str, task: &str, next: &str) -> TaskChanges {
    TaskChanges {
        everything: true,
        projects: vec![RemoteProject { id: "p1".into(), name: project.into(), archived: false }],
        tasks: vec![remote(task, false)],
        next: next.into(),
        ..TaskChanges::default()
    }
}

fn nothing(next: &str) -> TaskChanges {
    TaskChanges { next: next.into(), ..TaskChanges::default() }
}

fn done(title: &str) -> Completion {
    Completion { task: remote(title, true), next: None }
}

fn linked(two: &Two) -> Vec<(String, String, String)> {
    let mut linked: Vec<_> = two
        .fakes
        .store
        .all_tasks()
        .unwrap()
        .into_iter()
        .map(|t| {
            let link = t.link.unwrap();
            (t.title, link.connector, link.external_id)
        })
        .collect();
    linked.sort();
    linked
}

fn waiting(two: &Two) -> Vec<(String, String)> {
    two.fakes.store.pending_changes().unwrap().into_iter().map(|c| (c.connector, c.external_id)).collect()
}

async fn connect_and_sync_both(two: &Two) {
    two.acme.read(everything("Groceries", "Milk", "token-a"));
    two.bolt.read(everything("Work", "Report", "token-b"));
    for id in ["acme", "bolt"] {
        assert!(matches!(two.services.sync.connect(id).await.unwrap(), SyncChange::Saved(_)));
    }
    // Different settings for each.
    two.services.sync.save("acme", Kept::All, 5, None).await.unwrap();
    two.services.sync.save("bolt", Kept::Some(vec!["p1".into()]), 15, None).await.unwrap();
    for id in ["acme", "bolt"] {
        two.services.sync.get(id).unwrap().run().await;
    }
}

#[tokio::test]
async fn two_extensions_are_listed_with_their_own_names_and_synced_apart() {
    let two = two();
    let views = two.services.sync.list().await.unwrap();
    let listed: Vec<_> = views.iter().map(|v| (v.extension.id.as_str(), v.extension.name.as_str())).collect();
    assert_eq!(listed, [("acme", "Acme"), ("bolt", "Bolt Tasks")]);
    assert!(views.iter().all(|v| v.token_set && v.settings.connected_at.is_none()));

    connect_and_sync_both(&two).await;

    // The same ids, kept apart by the Connector's name.
    let key = |title: &str, connector: &str| (title.to_string(), connector.to_string(), "t1".to_string());
    assert_eq!(linked(&two), [key("Milk", "acme"), key("Report", "bolt")]);
    let projects: Vec<_> = two
        .fakes
        .store
        .projects()
        .unwrap()
        .into_iter()
        .map(|p| (p.title, p.link.unwrap().connector))
        .collect();
    assert_eq!(
        projects,
        [("Groceries".to_string(), "acme".to_string()), ("Work".to_string(), "bolt".to_string())]
    );
    let store = &two.fakes.store;
    assert_eq!(store.sync_point("acme").unwrap().as_deref(), Some("token-a"));
    assert_eq!(store.sync_point("bolt").unwrap().as_deref(), Some("token-b"));
    let (acme, bolt) = (store.extension_settings("acme").unwrap(), store.extension_settings("bolt").unwrap());
    assert_eq!((acme.interval_minutes, acme.kept), (5, Kept::All));
    assert_eq!((bolt.interval_minutes, bolt.kept), (15, Kept::Some(vec!["p1".into()])));
    assert!(acme.connected_at.is_some() && bolt.connected_at.is_some());
    let names = |connector: &str| -> Vec<String> {
        store.connector_projects(connector).unwrap().into_iter().map(|p| p.name).collect()
    };
    assert_eq!((names("acme"), names("bolt")), (vec!["Groceries".to_string()], vec!["Work".to_string()]));
    // Each one read once, with nothing of the other's point.
    assert_eq!((two.acme.asked_since(), two.bolt.asked_since()), (vec![None], vec![None]));
}

#[tokio::test]
async fn a_change_to_an_item_of_one_extension_asks_only_that_extension_to_sync_and_waits_apart() {
    let two = two();
    connect_and_sync_both(&two).await;
    let tasks = two.services.tasks.all_tasks().await.unwrap();
    let id_of = |title: &str| tasks.iter().find(|t| t.title == title).unwrap().id;

    let milk = two.services.tasks.set_task_done(id_of("Milk"), true).await.unwrap().unwrap();
    two.services.tasks.set_task_done(id_of("Report"), true).await.unwrap();

    // Each change waits for its own Extension, under the same external id.
    assert_eq!(milk.waiting_for(), Some("acme"));
    assert_eq!(waiting(&two), [("acme".into(), "t1".into()), ("bolt".into(), "t1".into())]);
    // The request a change makes goes to the Extension of the item: the other one is not asked.
    two.services.sync.run_now("acme").await.unwrap();
    let running: Vec<_> = two
        .services
        .sync
        .list()
        .await
        .unwrap()
        .iter()
        .map(|v| (v.extension.id.clone(), v.status.running))
        .collect();
    assert_eq!(running, [("acme".to_string(), true), ("bolt".to_string(), false)]);

    two.acme.complete_with(Ok(Some(done("Milk"))));
    two.acme.read(nothing("token-a2"));
    two.services.sync.get("acme").unwrap().run().await;

    assert_eq!(two.acme.completed().len(), 1);
    assert!(two.bolt.completed().is_empty(), "the other Extension was not asked to send");
    assert_eq!(waiting(&two), [("bolt".to_string(), "t1".to_string())]);
}

#[tokio::test]
async fn disconnecting_one_extension_leaves_the_items_the_settings_and_the_changes_of_the_other() {
    let two = two();
    connect_and_sync_both(&two).await;
    let tasks = two.services.tasks.all_tasks().await.unwrap();
    for task in &tasks {
        two.services.tasks.set_task_done(task.id, true).await.unwrap();
    }
    assert_eq!(waiting(&two).len(), 2);

    let view = two.services.sync.disconnect("acme").await.unwrap().unwrap();

    assert_eq!((view.extension.name.as_str(), view.settings.connected_at), ("Acme", None));
    let store = &two.fakes.store;
    assert_eq!(store.sync_point("acme").unwrap(), None);
    assert_eq!(waiting(&two), [("bolt".to_string(), "t1".to_string())]);
    // Its items stay, and the other Extension keeps its answer, point and interval.
    assert_eq!(linked(&two).len(), 2);
    let bolt = store.extension_settings("bolt").unwrap();
    assert!(bolt.connected_at.is_some() && bolt.consent.is_some());
    assert_eq!((bolt.interval_minutes, store.sync_point("bolt").unwrap().as_deref()), (15, Some("token-b")));
    // And it still sends its own change.
    two.bolt.complete_with(Ok(Some(done("Report"))));
    two.bolt.read(nothing("token-b2"));
    two.services.sync.get("bolt").unwrap().run().await;
    assert_eq!(two.bolt.completed().len(), 1);
    assert!(two.acme.completed().is_empty());
    assert!(waiting(&two).is_empty());
}

#[tokio::test]
async fn erase_everything_waits_for_a_sync_of_either_extension() {
    use pa_application::port::inbound::Erase;
    let two = two();
    connect_and_sync_both(&two).await;
    two.bolt.read(everything("Work", "Report", "token-b"));
    let hold = two.bolt.hold_next_read();
    let bolt = two.services.sync.get("bolt").unwrap().clone();
    let syncing = tokio::spawn(async move { bolt.run().await });
    hold.started.notified().await;

    let erase = two.services.erase.clone();
    let erasing = tokio::spawn(async move { erase.erase_everything("ERASE", false).await.unwrap() });
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert!(!erasing.is_finished(), "the erase waits for the Sync of the second Extension");
    hold.released.notify_one();
    syncing.await.unwrap();
    erasing.await.unwrap();

    let store = &two.fakes.store;
    assert!(store.all_tasks().unwrap().is_empty());
    assert_eq!((store.sync_point("acme").unwrap(), store.sync_point("bolt").unwrap()), (None, None));
}

fn subtask(title: &str, done: bool) -> RemoteTask {
    RemoteTask { id: "s1".into(), parent: Some("t1".into()), ..remote(title, done) }
}

fn with_subtask(project: &str, task: &str, next: &str) -> TaskChanges {
    let mut read = everything(project, task, next);
    read.tasks.push(subtask("Sub", false));
    read
}

/// Both Extensions hold project p1, task t1 and its sub-task s1, under the same ids.
async fn connect_and_sync_both_with_subtasks(two: &Two) {
    two.acme.read(with_subtask("Groceries", "Milk", "token-a"));
    two.bolt.read(with_subtask("Work", "Report", "token-b"));
    for id in ["acme", "bolt"] {
        assert!(matches!(two.services.sync.connect(id).await.unwrap(), SyncChange::Saved(_)));
        two.services.sync.save(id, Kept::All, 5, None).await.unwrap();
        two.services.sync.get(id).unwrap().run().await;
    }
}

async fn task_of(two: &Two, title: &str) -> pa_domain::tasks::Task {
    two.services.tasks.all_tasks().await.unwrap().into_iter().find(|t| t.title == title).unwrap()
}

async fn subtask_of(two: &Two, connector: &str) -> pa_domain::tasks::Subtask {
    let all = two.services.tasks.all_subtasks().await.unwrap();
    all.into_iter().find(|s| s.link.as_ref().is_some_and(|l| l.connector == connector)).unwrap()
}

/// Bolt's sub-task is completed and acme's task is deleted: acme's Sync carries the delete out, as the Connector
/// answers `seen` for the task.
async fn acme_deletes_its_task_while_bolt_has_a_completion_waiting(seen: Option<RemoteTask>) {
    let two = two();
    connect_and_sync_both_with_subtasks(&two).await;
    two.services.tasks.set_subtask_done(subtask_of(&two, "bolt").await.id, true).await.unwrap();
    two.services.tasks.delete_task(task_of(&two, "Milk").await.id).await.unwrap();
    two.acme.answer_task("t1", Ok(seen));
    two.acme.delete_with(Ok(()));
    two.acme.read(nothing("token-a2"));

    two.services.sync.get("acme").unwrap().run().await;

    assert!(two.acme.deleted().len() <= 1);
    let left = two.fakes.store.pending_changes().unwrap();
    assert_eq!(
        left.iter().map(|c| (c.connector.as_str(), c.external_id.as_str(), c.change)).collect::<Vec<_>>(),
        [("bolt", "s1", Change::Done(true))],
        "acme's delete removed only acme's own changes"
    );
    // Bolt's next read gives the user's completion back.
    two.bolt.complete_with(Ok(Some(Completion { task: subtask("Sub", true), next: None })));
    two.bolt.read(nothing("token-b2"));
    two.services.sync.get("bolt").unwrap().run().await;
    assert_eq!(two.bolt.completed().len(), 1);
}

#[tokio::test]
async fn the_delete_of_one_extensions_task_keeps_the_completion_waiting_for_the_other_s_sub_task() {
    acme_deletes_its_task_while_bolt_has_a_completion_waiting(Some(remote("Milk", false))).await;
}

#[tokio::test]
async fn a_task_found_already_gone_at_one_extension_keeps_the_other_s_waiting_completion_too() {
    acme_deletes_its_task_while_bolt_has_a_completion_waiting(None).await;
}

#[tokio::test]
async fn a_delete_waiting_for_one_extension_does_not_hold_back_the_other_s_changes_to_its_sub_tasks() {
    let two = two();
    connect_and_sync_both_with_subtasks(&two).await;
    // Bolt's task is deleted and bolt does not send it (its Sync does not run). Acme's sub-task is completed and edited.
    two.services.tasks.delete_task(task_of(&two, "Report").await.id).await.unwrap();
    let sub = subtask_of(&two, "acme").await;
    two.services.tasks.set_subtask_done(sub.id, true).await.unwrap();
    two.services.tasks.edit_subtask(sub.id, "Sub 2", "", None).await.unwrap();
    two.acme.complete_with(Ok(Some(Completion { task: subtask("Sub", true), next: None })));
    two.acme.change_with(Ok(Some(RemoteTask { title: "Sub 2".into(), ..subtask("Sub", true) })));
    two.acme.read(nothing("token-a2"));

    two.services.sync.get("acme").unwrap().run().await;

    assert_eq!(two.acme.completed().len(), 1, "the completion is sent");
    assert_eq!(two.acme.changed().len(), 1, "the edit is sent");
    assert!(two.bolt.completed().is_empty() && two.bolt.deleted().is_empty());
}

/// What the other Extension holds: its items, links, stored changes, settings, point and what its client received.
fn held_by_bolt(two: &Two) -> String {
    let store = &two.fakes.store;
    let ours = |link: &Option<pa_domain::tasks::Link>| link.as_ref().is_some_and(|l| l.connector == "bolt");
    let tasks: Vec<_> = store.all_tasks().unwrap().into_iter().filter(|t| ours(&t.link)).collect();
    let subtasks: Vec<_> = store.all_subtasks().unwrap().into_iter().filter(|s| ours(&s.link)).collect();
    let projects: Vec<_> = store.projects().unwrap().into_iter().filter(|p| ours(&p.link)).collect();
    let changes: Vec<_> =
        store.pending_changes().unwrap().into_iter().filter(|c| c.connector == "bolt").collect();
    format!(
        "{tasks:?}\n{subtasks:?}\n{projects:?}\n{:?}\n{:?}\n{changes:?}\n{:?} {:?}\n{:?} {:?} {:?} {:?} {:?} {:?}",
        store.linked("bolt").unwrap(),
        store.linked_projects("bolt").unwrap(),
        store.extension_settings("bolt").unwrap(),
        store.sync_point("bolt").unwrap(),
        two.bolt.asked_since(),
        two.bolt.asked_ids(),
        two.bolt.completed(),
        two.bolt.changed(),
        two.bolt.created(),
        two.bolt.deleted(),
    )
}

#[tokio::test]
async fn a_create_an_edit_a_completion_and_a_delete_at_one_extension_leave_the_other_as_it_was() {
    let two = two();
    // Same ids on both sides: project p1, tasks t1 and t2, sub-task s1.
    let both = |project: &str, task: &str, next: &str| {
        let mut read = with_subtask(project, task, next);
        read.tasks.push(RemoteTask { id: "t2".into(), ..remote("Other", false) });
        read
    };
    two.acme.read(both("Groceries", "Milk", "token-a"));
    two.bolt.read(both("Work", "Report", "token-b"));
    for id in ["acme", "bolt"] {
        two.services.sync.connect(id).await.unwrap();
        two.services.sync.save(id, Kept::All, 5, None).await.unwrap();
        two.services.sync.get(id).unwrap().run().await;
    }
    // Bolt has changes waiting: a completion of its sub-task and an edit of its task.
    two.services.tasks.set_subtask_done(subtask_of(&two, "bolt").await.id, true).await.unwrap();
    two.services.tasks.edit_task(task_of(&two, "Report").await.id, "Report 2", "", None).await.unwrap();
    let untouched = held_by_bolt(&two);
    assert_eq!(waiting(&two).iter().filter(|(c, _)| c == "bolt").count(), 2);
    let acme = |two: &Two| two.services.sync.get("acme").unwrap().clone();

    // A create: a Task in acme's project, which acme answers with the id t3.
    let project =
        two.services.tasks.projects().await.unwrap().into_iter().find(|p| p.title == "Groceries").unwrap();
    two.services.tasks.create_task(Some(project.id), "New", "", None).await.unwrap();
    two.acme.create_with(Ok(Some(RemoteTask { id: "t3".into(), ..remote("New", false) })));
    two.acme.read(nothing("token-a2"));
    acme(&two).run().await;
    assert_eq!(two.acme.created().len(), 1);
    assert_eq!(held_by_bolt(&two), untouched, "after the create");

    // An edit of acme's task t1.
    two.services.tasks.edit_task(task_of(&two, "Milk").await.id, "Milk 2", "", None).await.unwrap();
    two.acme.change_with(Ok(Some(remote("Milk 2", false))));
    two.acme.read(nothing("token-a3"));
    acme(&two).run().await;
    assert_eq!(two.acme.changed().len(), 1);
    assert_eq!(held_by_bolt(&two), untouched, "after the edit");

    // A completion of acme's sub-task s1.
    two.services.tasks.set_subtask_done(subtask_of(&two, "acme").await.id, true).await.unwrap();
    two.acme.complete_with(Ok(Some(Completion { task: subtask("Sub", true), next: None })));
    two.acme.read(nothing("token-a4"));
    acme(&two).run().await;
    assert_eq!(two.acme.completed().len(), 1);
    assert_eq!(held_by_bolt(&two), untouched, "after the completion");

    // A delete of acme's task t1, which takes s1 with it.
    two.services.tasks.delete_task(task_of(&two, "Milk 2").await.id).await.unwrap();
    two.acme.answer_task("t1", Ok(Some(remote("Milk 2", false))));
    two.acme.delete_with(Ok(()));
    two.acme.read(nothing("token-a5"));
    acme(&two).run().await;
    assert_eq!(two.acme.deleted().len(), 1);
    assert!(two.services.tasks.all_tasks().await.unwrap().iter().all(|t| t.title != "Milk 2"));
    assert_eq!(held_by_bolt(&two), untouched, "after the delete");
}

#[tokio::test]
async fn a_project_title_that_is_taken_names_the_extension_by_its_display_name() {
    let two = two();
    let inbox = |name: &str| TaskChanges {
        everything: true,
        projects: vec![RemoteProject { id: "p1".into(), name: name.into(), archived: false }],
        next: "token".into(),
        ..TaskChanges::default()
    };
    two.acme.read(inbox("Inbox"));
    two.bolt.read(inbox("Inbox"));
    for id in ["acme", "bolt"] {
        two.services.sync.connect(id).await.unwrap();
        two.services.sync.save(id, Kept::All, 5, None).await.unwrap();
        two.services.sync.get(id).unwrap().run().await;
    }

    let titles: Vec<_> = two.services.tasks.projects().await.unwrap().into_iter().map(|p| p.title).collect();

    assert_eq!(titles, ["Inbox", "Inbox (Bolt Tasks)"]);
}

#[tokio::test]
async fn an_extension_the_build_does_not_register_is_listed_and_its_items_change_here_only() {
    use pa_domain::tasks::{Consent, ExtensionSettings, Unkept};
    let two = two();
    // Rows of a third Extension, "gone", that no longer exists in the build; it was connected.
    let store = &two.fakes.store;
    let project = RemoteProject { id: "p1".into(), name: "Old".into(), archived: false };
    let local = store.put_linked_project("gone", "Gone", &project).unwrap();
    store.put_linked_task("gone", local, &remote("Old task", false)).unwrap();
    let connected = ExtensionSettings {
        connected_at: Some(chrono::Utc::now()),
        consent: Some(Consent {
            id: pa_domain::model::ApprovalId::mint(),
            version: pa_domain::tasks::CONSENT_VERSION,
        }),
        ..ExtensionSettings::default()
    };
    store.save_extension_settings("gone", &connected).unwrap();

    let views = two.services.sync.list().await.unwrap();
    let gone = views.iter().find(|v| v.extension.id == "gone").expect("listed");
    assert_eq!((gone.extension.name.as_str(), gone.token_set), ("gone", false));

    // A change to its item is made here and stored for nobody.
    let item = task_of(&two, "Old task").await;
    let done = two.services.tasks.set_task_done(item.id, true).await.unwrap().unwrap();
    assert!(done.done && !done.link.as_ref().unwrap().pending);
    two.services.tasks.edit_task(item.id, "Old task 2", "", None).await.unwrap();
    assert!(waiting(&two).is_empty(), "nothing is stored that no Sync will send");
    assert!(matches!(two.services.sync.connect("gone").await.unwrap(), SyncChange::NoToken));

    // The user stops keeping its project: its items stay as plain local ones.
    let saved = two.services.sync.save("gone", Kept::Some(vec![]), 5, Some(Unkept::Keep)).await.unwrap();
    assert!(matches!(saved, SyncChange::Saved(_)));
    assert!(two.services.tasks.all_tasks().await.unwrap().iter().all(|t| t.link.is_none()));
    // And the disconnect is answered, also for an id nothing stores.
    assert!(two.services.sync.disconnect("gone").await.unwrap().is_some());
    assert!(two.services.sync.disconnect("nope").await.unwrap().is_none());

    // Its token can be removed, and it is not listed from the token alone once removed.
    use pa_application::port::outbound::ExtensionStore;
    store.set("gone", "token", "t").unwrap();
    assert!(two.services.sync.list().await.unwrap().iter().any(|v| v.extension.id == "gone" && v.token_set));
    assert!(matches!(two.services.sync.remove_token("gone").await.unwrap(), SyncChange::Saved(_)));
    assert_eq!(store.get("gone", "token").unwrap(), None);
}
