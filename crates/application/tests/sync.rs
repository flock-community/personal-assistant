mod support;

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Utc};
use pa_application::port::inbound::{SyncChange, SyncStatus, TaskSync, Tasks};
use pa_application::port::outbound::{
    AccountField, Clock, DisclosureStore, ExtensionDescription, ExtensionError, ExtensionStore,
    RegisteredExtension, SyncStore, TOKEN_KEY, TaskStore,
};
use pa_application::service::{Ports, Services};
use pa_application::testing::{FakeTaskExtension, Fakes};
use pa_domain::connector::{ApprovalChoice, ToolCall};
use pa_domain::context::TokenCounter;
use pa_domain::model::ApprovalId;
use pa_domain::tasks::{
    Author, CONSENT_VERSION, Change, Completion, Consent, ExtensionSettings, Fields, Kept, Link,
    PendingChange, RemoteProject, RemoteTask, Removal, Replaced, TaskChange, TaskChanges, Unkept, Was,
};
use support::estimate;

struct TestClock(Mutex<DateTime<Utc>>);

impl Clock for TestClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}

struct Sync {
    fakes: Fakes,
    fake: Arc<FakeTaskExtension>,
    clock: Arc<TestClock>,
    services: Arc<Services>,
}

impl Sync {
    /// Connected and keeping every project, as the settings page will leave it.
    fn new() -> Self {
        let sync = Self::not_connected();
        sync.connected_keeping_all();
        sync
    }

    fn not_connected() -> Self {
        let fakes = Fakes::new().with_task_extension();
        Self::on(fakes)
    }

    /// Connected to a Connector whose items belong to a team.
    fn shared() -> Self {
        let sync = Self::with(Fakes::new().with_task_extension(), true);
        sync.connected_keeping_all();
        sync
    }

    fn on(fakes: Fakes) -> Self {
        Self::with(fakes, false)
    }

    fn with(fakes: Fakes, shared: bool) -> Self {
        let clock = Arc::new(TestClock(Mutex::new("2026-11-19T08:00:00Z".parse().unwrap())));
        let mut ports = Ports { clock: clock.clone(), ..fakes.ports() };
        ports.task_extensions[0].description.shared = shared;
        let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
        let services = Arc::new(Services::new(ports, support::settings(), tokens).unwrap());
        let fake = fakes.task_extension.clone();
        Self { fake: fake.unwrap_or_default(), fakes, clock, services }
    }

    fn connected_keeping_all(&self) {
        let settings = ExtensionSettings {
            connected_at: Some(self.clock.now()),
            consent: Some(Consent { id: ApprovalId::mint(), version: CONSENT_VERSION }),
            kept: Kept::All,
            interval_minutes: 5,
        };
        self.fakes.store.save_extension_settings("acme", &settings).unwrap();
    }

    fn advance(&self, minutes: i64) {
        *self.clock.0.lock().unwrap() += Duration::minutes(minutes);
    }

    fn titles(&self) -> Vec<String> {
        self.fakes.store.all_tasks().unwrap().into_iter().map(|t| t.title).collect()
    }
}

fn project(id: &str, name: &str) -> RemoteProject {
    RemoteProject { id: id.into(), name: name.into(), archived: false }
}

fn task(id: &str, project: &str, title: &str) -> RemoteTask {
    RemoteTask {
        id: id.into(),
        project_id: project.into(),
        parent: None,
        title: title.into(),
        description: String::new(),
        done: false,
        due: None,
        repeats: None,
    }
}

fn everything(projects: Vec<RemoteProject>, tasks: Vec<RemoteTask>, next: &str) -> TaskChanges {
    TaskChanges { everything: true, projects, tasks, next: next.into(), ..TaskChanges::default() }
}

fn first_read(sync: &Sync) {
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk"), task("t2", "p1", "Buy bread")],
        "token-1",
    ));
}

#[tokio::test]
async fn a_sync_brings_each_task_in_as_a_linked_task_in_a_local_project_and_stores_the_point() {
    let sync = Sync::new();
    first_read(&sync);

    sync.services.sync.get("acme").unwrap().run().await;

    let projects = sync.fakes.store.projects().unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].title, "Shopping");
    assert_eq!(
        projects[0].link,
        Some(Link {
            connector: "acme".into(),
            external_id: "p1".into(),
            pending: false,
            replaced: Box::default(),
            deleting: false,
            notice: None
        })
    );
    let tasks = sync.fakes.store.all_tasks().unwrap();
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
    assert!(tasks.iter().all(|t| t.project == Some(projects[0].id) && t.link.is_some()));
    assert_eq!(sync.fakes.store.sync_point("acme").unwrap().as_deref(), Some("token-1"));
}

#[tokio::test]
async fn the_next_sync_asks_for_the_changes_since_the_stored_point() {
    let sync = Sync::new();
    first_read(&sync);
    sync.fake.read(TaskChanges { next: "token-2".into(), ..TaskChanges::default() });

    sync.services.sync.get("acme").unwrap().run().await;
    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.asked_since(), [None, Some("token-1".to_string())]);
    assert_eq!(sync.fakes.store.sync_point("acme").unwrap().as_deref(), Some("token-2"));
}

#[tokio::test]
async fn a_failed_read_changes_nothing_and_keeps_the_point() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.fail_read("status 500");

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
    assert_eq!(sync.fakes.store.sync_point("acme").unwrap().as_deref(), Some("token-1"));
}

#[tokio::test]
async fn with_no_extension_or_while_not_connected_a_sync_asks_the_extension_nothing() {
    let without = Sync::on(Fakes::new());
    without.services.sync.get("acme").unwrap().run().await;
    without.services.sync.get("acme").unwrap().run_if_due().await;
    assert!(without.fakes.store.all_tasks().unwrap().is_empty());

    let not_connected = Sync::not_connected();
    first_read(&not_connected);
    not_connected.services.sync.get("acme").unwrap().run().await;
    not_connected.services.sync.get("acme").unwrap().run_if_due().await;
    assert!(not_connected.fake.asked_since().is_empty());
    assert!(not_connected.fakes.store.all_tasks().unwrap().is_empty());
}

#[tokio::test]
async fn a_sync_runs_when_the_interval_has_passed_and_not_before() {
    let sync = Sync::new();
    for point in ["a", "b", "c"] {
        sync.fake.read(TaskChanges { next: point.into(), ..TaskChanges::default() });
    }

    sync.services.sync.get("acme").unwrap().run_if_due().await;
    assert_eq!(sync.fake.asked_since().len(), 1);
    sync.advance(4);
    sync.services.sync.get("acme").unwrap().run_if_due().await;
    assert_eq!(sync.fake.asked_since().len(), 1);
    sync.advance(1);
    sync.services.sync.get("acme").unwrap().run_if_due().await;
    assert_eq!(sync.fake.asked_since().len(), 2);
}

fn changes(next: &str) -> TaskChanges {
    TaskChanges { next: next.into(), ..TaskChanges::default() }
}

fn removing(next: &str, removed: Vec<(String, Removal)>) -> TaskChanges {
    TaskChanges { removed, ..changes(next) }
}

impl Sync {
    fn task(&self, title: &str) -> pa_domain::tasks::Task {
        self.fakes.store.all_tasks().unwrap().into_iter().find(|t| t.title == title).expect(title)
    }

    fn point(&self) -> Option<String> {
        self.fakes.store.sync_point("acme").unwrap()
    }
}

#[tokio::test]
async fn a_task_changed_at_the_connector_is_rewritten_and_keeps_its_rank() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    let bread = sync.task("Buy bread").id;
    sync.services.tasks.move_task(bread, 0).await.unwrap();
    sync.fake.read(TaskChanges {
        tasks: vec![RemoteTask { description: "wholegrain".into(), ..task("t2", "p1", "Buy rye bread") }],
        ..changes("token-2")
    });

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["Buy rye bread", "Buy milk"]);
    assert_eq!(sync.task("Buy rye bread").description, "wholegrain");
    assert_eq!(sync.task("Buy rye bread").id, bread);
}

#[tokio::test]
async fn a_task_completed_at_the_connector_is_marked_done() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(TaskChanges {
        tasks: vec![RemoteTask { done: true, ..task("t1", "p1", "Buy milk") }],
        removed: vec![("t2".into(), Removal::Completed)],
        ..changes("token-2")
    });

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.task("Buy milk").done);
    assert!(sync.task("Buy bread").done);
}

#[tokio::test]
async fn a_task_the_connector_names_as_deleted_is_deleted() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(removing("token-2", vec![("t1".into(), Removal::Deleted)]));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["Buy bread"]);
    assert_eq!(sync.point().as_deref(), Some("token-2"));
}

#[tokio::test]
async fn a_repeating_task_carries_the_rule_text_and_a_completion_at_the_connector_moves_its_due_day_and_leaves_it_not_done()
 {
    let sync = Sync::new();
    let day = |d| chrono::NaiveDate::from_ymd_opt(2026, 11, d);
    let watering = |due| RemoteTask { due, repeats: Some("every day".into()), ..task("t1", "p1", "Water") };
    sync.fake.read(everything(vec![project("p1", "Home")], vec![watering(day(20))], "token-1"));
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.task("Water").repeats.as_deref(), Some("every day"));
    sync.fake.read(TaskChanges { tasks: vec![watering(day(21))], ..changes("token-2") });

    sync.services.sync.get("acme").unwrap().run().await;

    let water = sync.task("Water");
    assert_eq!((water.done, water.due, water.repeats.as_deref()), (false, day(21), Some("every day")));
}

#[tokio::test]
async fn a_new_linked_task_goes_last_in_the_rank_and_moving_it_asks_the_extension_nothing() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(TaskChanges { tasks: vec![task("t3", "p1", "Buy eggs")], ..changes("token-2") });
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread", "Buy eggs"]);
    let asked = sync.fake.asked_since().len();

    sync.services.tasks.move_task(sync.task("Buy eggs").id, 0).await.unwrap();

    assert_eq!(sync.fake.asked_since().len(), asked);
    assert!(sync.fake.asked_ids().is_empty());
    sync.fake
        .read(TaskChanges { tasks: vec![task("t3", "p1", "Buy free-range eggs")], ..changes("token-3") });
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.titles(), ["Buy free-range eggs", "Buy milk", "Buy bread"]);
}

#[tokio::test]
async fn a_sync_deletes_at_most_the_set_number_and_the_next_sync_deletes_the_rest() {
    let sync = Sync::new();
    let tasks: Vec<RemoteTask> =
        (0..60).map(|n| task(&format!("t{n}"), "p1", &format!("Task {n}"))).collect();
    sync.fake.read(everything(vec![project("p1", "Shopping")], tasks, "token-1"));
    sync.services.sync.get("acme").unwrap().run().await;
    let named: Vec<(String, Removal)> = (0..60).map(|n| (format!("t{n}"), Removal::Deleted)).collect();
    sync.fake.read(removing("token-2", named.clone()));
    sync.fake.read(removing("token-2", named));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fakes.store.all_tasks().unwrap().len(), 10);
    assert_eq!(sync.point().as_deref(), Some("token-1"));
    assert_eq!(sync.services.sync.get("acme").unwrap().status().deletes_waiting, 10);
    sync.services.sync.get("acme").unwrap().run().await;
    assert!(sync.fakes.store.all_tasks().unwrap().is_empty());
    assert_eq!(sync.point().as_deref(), Some("token-2"));
    assert_eq!(sync.services.sync.get("acme").unwrap().status().deletes_waiting, 0);
}

fn three_open(sync: &Sync) {
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("tA", "p1", "A"), task("tB", "p1", "B"), task("tC", "p1", "C")],
        "token-1",
    ));
}

#[tokio::test]
async fn a_task_missing_from_a_read_of_everything_is_asked_for_and_follows_the_answer() {
    let sync = Sync::new();
    three_open(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.answer_task("tA", Ok(Some(RemoteTask { done: true, ..task("tA", "p1", "A") })));
    sync.fake.answer_task("tB", Ok(None));
    sync.fake.answer_task("tC", Err(ExtensionError("status 500".into())));
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["A", "C"]);
    assert!(sync.task("A").done);
    assert!(!sync.task("C").done);
    assert_eq!(sync.fake.asked_ids(), ["tA", "tB", "tC"]);
}

#[tokio::test]
async fn a_done_linked_task_missing_from_a_read_of_everything_is_not_asked_for() {
    let sync = Sync::new();
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![RemoteTask { done: true, ..task("tA", "p1", "A") }],
        "token-1",
    ));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.asked_ids().is_empty());
    assert_eq!(sync.titles(), ["A"]);
}

#[tokio::test]
async fn a_point_that_is_no_longer_accepted_gives_a_read_of_everything_and_deletes_nothing_that_was_not_asked_for()
 {
    let sync = Sync::new();
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Kept"), task("t2", "p1", "Missing")],
        "token-1",
    ));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.answer_task("t2", Ok(None));
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![task("t1", "p1", "Kept")], "token-9"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.asked_since(), [None, Some("token-1".to_string())]);
    assert_eq!(sync.fake.asked_ids(), ["t2"]);
    assert_eq!(sync.titles(), ["Kept"]);
}

#[tokio::test]
async fn a_removal_for_an_unknown_reason_is_asked_for_before_anything_changes() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.answer_task("t1", Err(ExtensionError("status 500".into())));
    sync.fake.answer_task("t2", Ok(Some(RemoteTask { done: true, ..task("t2", "p1", "Buy bread") })));
    sync.fake
        .read(removing("token-2", vec![("t1".into(), Removal::Unknown), ("t2".into(), Removal::Unknown)]));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.asked_ids(), ["t1", "t2"]);
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
    assert!(!sync.task("Buy milk").done);
    assert!(sync.task("Buy bread").done);
}

/// ADR 0069: "Remove its data" erases the copy kept here only. The Connector is asked for nothing.
#[tokio::test]
async fn removing_the_local_copy_erases_the_linked_items_here_sends_nothing_and_keeps_the_users_own_task_and_the_setup()
 {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    let shopping = sync.fakes.store.projects().unwrap()[0].id;
    sync.services.tasks.create_task(Some(shopping), "Mine", "", None).await.unwrap();
    assert_eq!(
        sync.services.sync.remove_local("acme").await.unwrap(),
        SyncChange::Connected,
        "while connected the next Sync would bring the copy back"
    );
    sync.services.sync.get("acme").unwrap().disconnect().await.unwrap();

    let SyncChange::Saved(view) = sync.services.sync.remove_local("acme").await.unwrap() else { panic!() };

    assert_eq!(sync.titles(), ["Mine"]);
    assert_eq!(sync.task("Mine").project, None);
    assert!(sync.fakes.store.projects().unwrap().is_empty());
    assert!(sync.fakes.store.connector_projects("acme").unwrap().is_empty());
    assert!(sync.fake.deleted().is_empty());
    assert!(sync.fake.completed().is_empty());
    assert!(view.token_set);
}

#[tokio::test]
async fn a_project_deleted_at_the_connector_goes_after_its_tasks_and_a_task_that_is_not_linked_in_it_stays_in_none()
 {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    let shopping = sync.fakes.store.projects().unwrap()[0].id;
    let mine = sync.services.tasks.create_task(Some(shopping), "Mine", "", None).await.unwrap();
    assert!(matches!(mine, pa_application::port::inbound::TaskCreation::Created(_)));
    sync.fake.read(TaskChanges {
        removed_projects: vec!["p1".into()],
        removed: vec![("t1".into(), Removal::Deleted), ("t2".into(), Removal::Deleted)],
        ..changes("token-2")
    });

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fakes.store.projects().unwrap().is_empty());
    assert_eq!(sync.titles(), ["Mine"]);
    assert_eq!(sync.task("Mine").project, None);
    assert!(sync.fakes.store.connector_projects("acme").unwrap().is_empty());
}

#[tokio::test]
async fn every_project_of_the_connector_is_stored_by_id_and_name_whether_kept_or_not() {
    let sync = Sync::not_connected();
    let settings = ExtensionSettings {
        connected_at: Some(sync.clock.now()),
        consent: None,
        kept: Kept::Some(vec!["p1".into()]),
        interval_minutes: 5,
    };
    sync.fakes.store.save_extension_settings("acme", &settings).unwrap();
    sync.fake.read(everything(
        vec![project("p1", "Shopping"), project("p2", "Inbox")],
        vec![task("t1", "p1", "Buy milk"), task("t2", "p2", "Elsewhere")],
        "token-1",
    ));

    sync.services.sync.get("acme").unwrap().run().await;

    let stored: Vec<(String, String)> =
        sync.fakes.store.connector_projects("acme").unwrap().into_iter().map(|p| (p.id, p.name)).collect();
    assert_eq!(stored, [("p2".into(), "Inbox".into()), ("p1".into(), "Shopping".into())]);
    assert_eq!(sync.titles(), ["Buy milk"]);
}

#[tokio::test]
async fn a_failed_read_sets_the_problem_and_a_later_read_clears_it() {
    let sync = Sync::new();
    sync.fake.fail_read("status 500");
    sync.fake.read(changes("token-1"));

    sync.services.sync.get("acme").unwrap().run().await;
    let failed = sync.services.sync.get("acme").unwrap().status();
    assert_eq!(failed.problem.as_deref(), Some("Acme did not answer."));
    assert_eq!(failed.synced_at, None);

    sync.services.sync.get("acme").unwrap().run().await;
    let status = sync.services.sync.get("acme").unwrap().status();
    assert_eq!((status.problem, status.synced_at), (None, Some(sync.clock.now())));
}

fn under(id: &str, parent: &str, title: &str) -> RemoteTask {
    RemoteTask { parent: Some(parent.into()), ..task(id, "p1", title) }
}

impl Sync {
    fn subtasks(&self) -> Vec<(String, String)> {
        let tasks = self.fakes.store.all_tasks().unwrap();
        self.fakes
            .store
            .all_subtasks()
            .unwrap()
            .into_iter()
            .map(|s| (tasks.iter().find(|t| t.id == s.task).unwrap().title.clone(), s.title))
            .collect()
    }
}

fn pairs(of: &[(&str, &str)]) -> Vec<(String, String)> {
    of.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

#[tokio::test]
async fn a_sub_task_is_a_subtask_of_its_task_and_is_not_in_the_rank() {
    let sync = Sync::new();
    sync.fake.read(everything(
        vec![project("p1", "Holiday")],
        vec![
            task("t-plan", "p1", "Plan the trip"),
            under("t-pack", "t-plan", "Pack"),
            under("t-train", "t-plan", "Book the train"),
        ],
        "token-1",
    ));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["Plan the trip"]);
    assert_eq!(sync.subtasks(), pairs(&[("Plan the trip", "Pack"), ("Plan the trip", "Book the train")]));
    let subtask = sync.fakes.store.all_subtasks().unwrap().remove(0);
    assert_eq!(
        subtask.link,
        Some(Link {
            connector: "acme".into(),
            external_id: "t-pack".into(),
            pending: false,
            replaced: Box::default(),
            deleting: false,
            notice: None
        })
    );
}

#[tokio::test]
async fn a_deeper_task_is_a_subtask_of_its_top_level_task() {
    let sync = Sync::new();
    sync.fake.read(everything(
        vec![project("p1", "Holiday")],
        vec![
            task("t-plan", "p1", "Plan the trip"),
            under("t-seat", "t-train", "Seat reservation"),
            under("t-pack", "t-plan", "Pack"),
            under("t-train", "t-plan", "Book the train"),
        ],
        "token-1",
    ));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["Plan the trip"]);
    assert_eq!(
        sync.subtasks(),
        pairs(&[
            ("Plan the trip", "Pack"),
            ("Plan the trip", "Book the train"),
            ("Plan the trip", "Seat reservation")
        ])
    );
}

fn plan_with_pack(sync: &Sync) {
    sync.fake.read(everything(
        vec![project("p1", "Holiday")],
        vec![task("t-plan", "p1", "Plan the trip"), under("t-pack", "t-plan", "Pack")],
        "token-1",
    ));
}

#[tokio::test]
async fn a_sub_task_delivered_alone_finds_its_task_among_the_local_tasks() {
    let sync = Sync::new();
    plan_with_pack(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(TaskChanges {
        tasks: vec![under("t-train", "t-plan", "Book the train")],
        ..changes("token-2")
    });

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.subtasks(), pairs(&[("Plan the trip", "Pack"), ("Plan the trip", "Book the train")]));
    assert!(sync.fake.asked_ids().is_empty());
}

#[tokio::test]
async fn a_sub_task_under_a_local_subtask_goes_to_that_subtasks_task() {
    let sync = Sync::new();
    plan_with_pack(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(TaskChanges { tasks: vec![under("t-shoes", "t-pack", "Shoes")], ..changes("token-2") });

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.subtasks(), pairs(&[("Plan the trip", "Pack"), ("Plan the trip", "Shoes")]));
}

#[tokio::test]
async fn a_parent_that_is_not_local_and_not_in_the_read_is_asked_for_by_id() {
    let sync = Sync::new();
    sync.fake.read(everything(vec![project("p1", "Holiday")], vec![], "token-1"));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.answer_task("t-plan", Ok(Some(task("t-plan", "p1", "Plan the trip"))));
    sync.fake.read(TaskChanges { tasks: vec![under("t-pack", "t-plan", "Pack")], ..changes("token-2") });

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.asked_ids(), ["t-plan"]);
    assert_eq!(sync.titles(), ["Plan the trip"]);
    assert_eq!(sync.subtasks(), pairs(&[("Plan the trip", "Pack")]));
}

#[tokio::test]
async fn a_parent_that_is_gone_makes_the_sub_task_a_task() {
    let sync = Sync::new();
    sync.fake.read(everything(vec![project("p1", "Holiday")], vec![], "token-1"));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.answer_task("t-gone", Ok(None));
    sync.fake.read(TaskChanges { tasks: vec![under("t-a", "t-gone", "Orphan")], ..changes("token-2") });

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["Orphan"]);
    assert_eq!(sync.point().as_deref(), Some("token-2"));
}

#[tokio::test]
async fn a_sub_task_whose_parent_cannot_be_asked_is_skipped_the_rest_is_applied_and_the_point_stays() {
    let sync = Sync::new();
    sync.fake.read(everything(vec![project("p1", "Holiday")], vec![], "token-1"));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.answer_task("t-down", Err(ExtensionError("status 500".into())));
    let delta = TaskChanges {
        tasks: vec![under("t-b", "t-down", "Unsure"), task("t-ok", "p1", "Fine")],
        ..changes("token-2")
    };
    sync.fake.read(delta.clone());
    sync.fake.read(delta);

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["Fine"]);
    assert_eq!(sync.point().as_deref(), Some("token-1"));
    // The same delta is read again, and it is harmless to apply twice.
    sync.fake.answer_task("t-down", Ok(Some(task("t-down", "p1", "Down"))));
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.titles(), ["Fine", "Down"]);
    assert_eq!(sync.subtasks(), pairs(&[("Down", "Unsure")]));
    assert_eq!(sync.point().as_deref(), Some("token-2"));
    assert_eq!(sync.fake.asked_since(), [None, Some("token-1".to_string()), Some("token-1".to_string())]);
}

#[tokio::test]
async fn a_sub_task_completed_or_deleted_at_the_connector_is_done_or_gone() {
    let sync = Sync::new();
    sync.fake.read(everything(
        vec![project("p1", "Holiday")],
        vec![
            task("t-plan", "p1", "Plan the trip"),
            under("t-pack", "t-plan", "Pack"),
            under("t-train", "t-plan", "Book the train"),
        ],
        "token-1",
    ));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(removing(
        "token-2",
        vec![("t-pack".into(), Removal::Completed), ("t-train".into(), Removal::Deleted)],
    ));

    sync.services.sync.get("acme").unwrap().run().await;

    let left = sync.fakes.store.all_subtasks().unwrap();
    assert_eq!(left.iter().map(|s| (s.title.as_str(), s.done)).collect::<Vec<_>>(), [("Pack", true)]);
}

fn archived(id: &str, name: &str, archived: bool) -> RemoteProject {
    RemoteProject { archived, ..project(id, name) }
}

#[tokio::test]
async fn a_project_archived_at_the_connector_is_an_archived_project_and_its_tasks_are_kept() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    let before = sync.fakes.store.all_tasks().unwrap();
    sync.fake.read(TaskChanges { projects: vec![archived("p1", "Shopping", true)], ..changes("token-2") });

    sync.services.sync.get("acme").unwrap().run().await;

    let projects = sync.fakes.store.projects().unwrap();
    assert!(projects[0].archived);
    assert_eq!(sync.fakes.store.all_tasks().unwrap(), before);
}

#[tokio::test]
async fn in_a_read_of_everything_the_tasks_of_an_archived_project_are_not_asked_for() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    // The archived mark comes with the same read that leaves its tasks out, and also from an earlier read.
    sync.fake.read(everything(vec![archived("p1", "Shopping", true)], vec![], "token-2"));
    sync.fake.read(everything(vec![], vec![], "token-3"));

    sync.services.sync.get("acme").unwrap().run().await;
    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.asked_ids(), Vec::<String>::new());
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
}

#[tokio::test]
async fn a_project_brought_back_at_the_connector_is_not_archived_and_the_next_sync_reads_everything() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(TaskChanges { projects: vec![archived("p1", "Shopping", true)], ..changes("token-2") });
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(TaskChanges { projects: vec![archived("p1", "Shopping", false)], ..changes("token-3") });
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk")],
        "token-4",
    ));

    sync.services.sync.get("acme").unwrap().run().await;
    assert!(!sync.fakes.store.projects().unwrap()[0].archived);
    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.asked_since().last(), Some(&None));
}

fn sixty_open(sync: &Sync) -> Vec<String> {
    let ids: Vec<String> = (0..60).map(|n| format!("t{n}")).collect();
    let tasks = ids.iter().map(|id| task(id, "p1", id)).collect();
    sync.fake.read(everything(vec![project("p1", "Shopping")], tasks, "token-1"));
    for id in &ids {
        sync.fake.answer_task(id, Ok(None));
    }
    ids
}

#[tokio::test]
async fn when_more_tasks_are_missing_than_one_sync_asks_for_the_point_is_cleared_and_the_rest_are_asked_next()
{
    let sync = Sync::new();
    sixty_open(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-2"));
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fakes.store.all_tasks().unwrap().len(), 10);
    assert_eq!(sync.point(), None);
    sync.services.sync.get("acme").unwrap().run().await;
    assert!(sync.fakes.store.all_tasks().unwrap().is_empty());
    assert_eq!(sync.point().as_deref(), Some("token-2"));
    assert_eq!(sync.fake.asked_since(), [None, Some("token-1".to_string()), None]);
}

#[tokio::test]
async fn ids_that_keep_answering_an_error_do_not_keep_the_ones_after_them_from_being_asked() {
    let sync = Sync::new();
    let ids = sixty_open(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    for id in &ids[..50] {
        sync.fake.answer_task(id, Err(ExtensionError("status 403".into())));
    }
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-2"));
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-2"));

    sync.services.sync.get("acme").unwrap().run().await;
    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fakes.store.all_tasks().unwrap().len(), 50);
}

#[tokio::test]
async fn of_130_ids_the_first_120_always_failing_the_last_10_are_asked_by_the_third_sync() {
    let sync = Sync::new();
    let ids: Vec<String> = (0..130).map(|n| format!("t{n}")).collect();
    let tasks = ids.iter().map(|id| task(id, "p1", id)).collect();
    sync.fake.read(everything(vec![project("p1", "Shopping")], tasks, "token-1"));
    sync.services.sync.get("acme").unwrap().run().await;
    for (n, id) in ids.iter().enumerate() {
        let answer = if n < 120 { Err(ExtensionError("status 403".into())) } else { Ok(None) };
        sync.fake.answer_task(id, answer);
    }
    for _ in 0..3 {
        sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-2"));
        sync.services.sync.get("acme").unwrap().run().await;
    }

    assert_eq!(sync.fakes.store.all_tasks().unwrap().len(), 120);
}

#[tokio::test]
async fn a_token_the_extension_refuses_is_named_and_any_other_failure_is_not_answered() {
    let sync = Sync::new();
    // The kind says the Connector refused the credentials; the text of an error says nothing of it.
    for (failure, shown) in [
        (ExtensionError::credentials_refused(), "Acme refused the token."),
        (ExtensionError("status 401".into()), "Acme did not answer."),
        (ExtensionError("status 500".into()), "Acme did not answer."),
    ] {
        sync.fake.read_fails_with(failure.clone());
        sync.services.sync.get("acme").unwrap().run().await;
        assert_eq!(
            sync.services.sync.get("acme").unwrap().status().problem.as_deref(),
            Some(shown),
            "{failure}"
        );
    }
}

#[tokio::test]
async fn a_sync_requested_during_a_sync_keeps_running_true_until_the_second_one_ends() {
    let sync = Sync::new();
    first_read(&sync);
    let hold = sync.fake.hold_next_read();
    let syncing = sync.services.clone();
    let first = tokio::spawn(async move { syncing.sync.get("acme").unwrap().run().await });
    hold.started.notified().await;
    sync.services.sync.get("acme").unwrap().notice();

    hold.released.notify_one();
    first.await.unwrap();

    assert!(sync.services.sync.get("acme").unwrap().status().running);
    sync.services.sync.get("acme").unwrap().woken().await;
    first_read(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    assert!(!sync.services.sync.get("acme").unwrap().status().running);
}

#[tokio::test]
async fn removals_for_an_unknown_reason_beyond_one_syncs_asks_clear_the_point_too() {
    let sync = Sync::new();
    let ids = sixty_open(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(removing("token-2", ids.iter().map(|id| (id.clone(), Removal::Unknown)).collect()));
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-3"));

    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.fakes.store.all_tasks().unwrap().len(), 10);
    assert_eq!(sync.point(), None);
    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fakes.store.all_tasks().unwrap().is_empty());
}

#[tokio::test]
async fn a_sub_task_that_becomes_top_level_takes_its_own_sub_tasks_along_when_only_it_is_delivered() {
    let sync = Sync::new();
    nested(&sync).await;
    sync.fake.read(TaskChanges { tasks: vec![task("t-x", "p1", "X")], ..changes("token-2") });

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["P", "Q", "X"]);
    assert_eq!(sync.subtasks(), pairs(&[("X", "Y"), ("X", "Z")]));
}

#[tokio::test]
async fn a_sub_task_that_moves_under_another_top_level_task_takes_its_own_sub_tasks_along() {
    let sync = Sync::new();
    nested(&sync).await;
    sync.fake.read(TaskChanges { tasks: vec![under("t-x", "t-q", "X")], ..changes("token-2") });

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["P", "Q"]);
    assert_eq!(sync.subtasks(), pairs(&[("Q", "X"), ("Q", "Y"), ("Q", "Z")]));
}

/// X under P, Y under X, Z under Y: all three are Subtasks of the Task P. Q is another top-level task.
async fn nested(sync: &Sync) {
    sync.fake.read(everything(
        vec![project("p1", "Holiday")],
        vec![
            task("t-p", "p1", "P"),
            task("t-q", "p1", "Q"),
            under("t-x", "t-p", "X"),
            under("t-y", "t-x", "Y"),
            under("t-z", "t-y", "Z"),
        ],
        "token-1",
    ));
    sync.services.sync.get("acme").unwrap().run().await;
}

fn shopping_and_inbox(sync: &Sync) {
    sync.fake.read(everything(
        vec![project("p1", "Shopping List"), project("p2", "Inbox")],
        vec![task("t1", "p1", "Buy milk"), task("t2", "p2", "Water the plants")],
        "token-1",
    ));
}

fn keeping(ids: &[&str]) -> Kept {
    Kept::Some(ids.iter().map(|id| id.to_string()).collect())
}

#[tokio::test]
async fn connecting_with_no_token_is_refused_and_stores_nothing() {
    let sync = Sync::on(Fakes::new());

    let change = sync.services.sync.get("acme").unwrap().connect().await.unwrap();

    assert_eq!(change, SyncChange::NoToken);
    assert_eq!(sync.fakes.store.extension_settings("acme").unwrap(), ExtensionSettings::default());
    let view = sync.services.sync.get("acme").unwrap().view().await.unwrap();
    assert!(!view.token_set);
}

#[tokio::test]
async fn with_no_token_stored_nothing_is_read_and_connect_is_refused_though_the_extension_is_there() {
    let sync = Sync::not_connected();
    sync.fakes.store.remove("acme", TOKEN_KEY).unwrap();
    shopping_and_inbox(&sync);
    // The user's answer was stored while a token was there; the token is gone since.
    sync.connected_keeping_all();
    let acme = sync.services.sync.get("acme").unwrap();

    acme.run().await;
    acme.run_if_due().await;
    acme.notice();

    assert!(sync.fake.asked_since().is_empty());
    assert!(!acme.view().await.unwrap().status.running);
    assert!(sync.titles().is_empty());
    assert_eq!(sync.services.sync.connect("acme").await.unwrap(), SyncChange::NoToken);
}

#[tokio::test]
async fn a_token_is_stored_trimmed_and_removed_and_a_blank_one_is_refused() {
    let sync = Sync::not_connected();
    sync.fakes.store.remove("acme", TOKEN_KEY).unwrap();
    let service = &sync.services.sync;

    assert_eq!(service.set_token("acme", "  ").await.unwrap(), SyncChange::Invalid);
    assert_eq!(sync.fakes.store.get("acme", TOKEN_KEY).unwrap(), None);
    let SyncChange::Saved(view) = service.set_token("acme", " abc\n").await.unwrap() else {
        panic!("not saved")
    };
    assert!(view.token_set);
    assert_eq!(sync.fakes.store.get("acme", TOKEN_KEY).unwrap().as_deref(), Some("abc"));
    // The next token replaces it.
    service.set_token("acme", "def").await.unwrap();
    assert_eq!(sync.fakes.store.get("acme", TOKEN_KEY).unwrap().as_deref(), Some("def"));
    let SyncChange::Saved(view) = service.remove_token("acme").await.unwrap() else { panic!("not saved") };
    assert!(!view.token_set);
    assert_eq!(sync.fakes.store.get("acme", TOKEN_KEY).unwrap(), None);
    assert_eq!(service.set_token("nope", "abc").await.unwrap(), SyncChange::UnknownExtension);
    assert_eq!(service.remove_token("nope").await.unwrap(), SyncChange::UnknownExtension);
}

#[tokio::test]
async fn a_connected_extension_with_no_token_takes_one_and_keeps_its_waiting_changes() {
    let sync = Sync::new();
    shopping_and_inbox(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    let item = sync.fakes.store.all_tasks().unwrap().into_iter().find(|t| t.title == "Buy milk").unwrap().id;
    sync.services.tasks.set_task_done(item, true).await.unwrap();
    let waiting = sync.fakes.store.pending_changes().unwrap().len();
    assert_eq!(waiting, 1);
    sync.fakes.store.remove("acme", TOKEN_KEY).unwrap();

    let SyncChange::Saved(view) = sync.services.sync.set_token("acme", "new").await.unwrap() else {
        panic!("refused")
    };

    assert!(view.token_set && view.settings.connected_at.is_some());
    assert_eq!(sync.fakes.store.pending_changes().unwrap().len(), waiting);
    shopping_and_inbox(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    assert!(sync.fake.completed().iter().any(|(id, done, _)| id == "t1" && *done), "the next Sync sent it");
    // With a token stored it is refused again.
    assert_eq!(sync.services.sync.set_token("acme", "other").await.unwrap(), SyncChange::Connected);
}

#[tokio::test]
async fn a_token_for_an_extension_the_build_does_not_have_is_not_taken_but_can_be_removed() {
    let sync = Sync::on(Fakes::new());
    sync.fakes.store.set("gone", TOKEN_KEY, "old").unwrap();

    assert_eq!(sync.services.sync.set_token("gone", "new").await.unwrap(), SyncChange::UnknownExtension);
    assert_eq!(sync.fakes.store.get("gone", TOKEN_KEY).unwrap().as_deref(), Some("old"));
    assert!(matches!(sync.services.sync.remove_token("gone").await.unwrap(), SyncChange::Saved(_)));
    assert_eq!(sync.fakes.store.get("gone", TOKEN_KEY).unwrap(), None);
}

const SITE: [AccountField; 1] = [AccountField {
    key: "site",
    label: "Site",
    note: "",
    check: |entered| match entered.trim() {
        "" => Err("Enter the site.".into()),
        site => Ok(site.to_lowercase()),
    },
}];

/// Not connected, for an Extension that needs a site beside the token.
fn needing_a_site(token: Option<&str>) -> Sync {
    let sync = Sync::not_connected();
    sync.fake.needs_account(&SITE);
    if token.is_none() {
        sync.fakes.store.remove("acme", TOKEN_KEY).unwrap();
    }
    sync
}

fn at(site: &str) -> Vec<(String, String)> {
    vec![("site".into(), site.into())]
}

fn stored(sync: &Sync) -> (Option<String>, Option<String>) {
    let get = |key| sync.fakes.store.get("acme", key).unwrap();
    (get("site"), get(TOKEN_KEY))
}

fn pair(site: &str, token: &str) -> (Option<String>, Option<String>) {
    (Some(site.into()), Some(token.into()))
}

#[tokio::test]
async fn an_account_is_stored_whole_or_not_at_all_and_only_then_can_the_extension_connect() {
    let sync = needing_a_site(None);
    let service = &sync.services.sync;
    let refused = |key, reason: &str| SyncChange::InvalidAccount { key, reason: reason.into() };

    let no_token = refused(TOKEN_KEY, "Enter the token of this account too.");
    assert_eq!(service.set_account("acme", &at("one"), None).await.unwrap(), no_token);
    let no_site = refused("site", "Enter the site.");
    assert_eq!(service.set_account("acme", &[], Some("t1")).await.unwrap(), no_site);
    assert_eq!(service.set_account("acme", &at(" "), Some("t1")).await.unwrap(), no_site);
    assert_eq!(service.set_token("acme", "t1").await.unwrap(), no_site);
    let blank = refused(TOKEN_KEY, "The token is blank.");
    assert_eq!(service.set_account("acme", &at("one"), Some(" ")).await.unwrap(), blank);
    assert_eq!(stored(&sync), (None, None));
    assert_eq!(service.connect("acme").await.unwrap(), SyncChange::NoToken);

    let SyncChange::Saved(view) = service.set_account("acme", &at(" ONE "), Some(" t1\n")).await.unwrap()
    else {
        panic!("not saved")
    };

    assert!(view.token_set);
    assert_eq!(view.account[0].value.as_deref(), Some("one"));
    assert_eq!(stored(&sync), pair("one", "t1"));
    assert!(matches!(service.connect("acme").await.unwrap(), SyncChange::Saved(_)));
}

#[tokio::test]
async fn a_token_stored_without_its_account_is_not_used() {
    let sync = needing_a_site(Some("acme-token"));
    sync.connected_keeping_all();

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.asked_since().is_empty());
    assert!(!sync.services.sync.get("acme").unwrap().view().await.unwrap().token_set);
}

#[tokio::test]
async fn another_account_needs_its_token_and_is_refused_while_connected_or_while_linked_tasks_are_here() {
    let sync = needing_a_site(None);
    let service = &sync.services.sync;
    service.set_account("acme", &at("one"), Some("t1")).await.unwrap();
    service.connect("acme").await.unwrap();
    assert_eq!(service.set_account("acme", &at("two"), Some("t2")).await.unwrap(), SyncChange::Connected);
    assert_eq!(service.set_account("acme", &at("one"), Some("t2")).await.unwrap(), SyncChange::Connected);
    sync.connected_keeping_all();
    first_read(&sync);
    service.get("acme").unwrap().run().await;
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
    service.disconnect("acme").await.unwrap();

    let no_token = service.set_account("acme", &at("two"), None).await.unwrap();
    assert!(matches!(no_token, SyncChange::InvalidAccount { key: TOKEN_KEY, .. }));
    assert_eq!(service.set_account("acme", &at("two"), Some("t2")).await.unwrap(), SyncChange::AccountInUse);
    assert_eq!(stored(&sync), pair("one", "t1"));
    // The same account takes a new token, and Forget setup keeps what the Linked Tasks belong to.
    assert!(matches!(
        service.set_account("acme", &at("one"), Some("t3")).await.unwrap(),
        SyncChange::Saved(_)
    ));
    service.remove_token("acme").await.unwrap();
    assert_eq!(stored(&sync), (Some("one".into()), None));

    service.remove_local("acme").await.unwrap();
    let SyncChange::Saved(view) = service.set_account("acme", &at("two"), Some("t2")).await.unwrap() else {
        panic!("not saved")
    };

    assert_eq!(stored(&sync), pair("two", "t2"));
    assert_eq!((view.settings.kept, view.projects.len()), (Kept::Some(Vec::new()), 0));
    assert_eq!(view.status, SyncStatus::default());
    assert_eq!(sync.fakes.store.sync_point("acme").unwrap(), None);
    service.remove_token("acme").await.unwrap();
    assert_eq!(stored(&sync), (None, None));
}

#[tokio::test]
async fn another_account_waits_for_the_sync_under_way_so_no_request_mixes_two_accounts() {
    let sync = needing_a_site(None);
    let service = &sync.services.sync;
    service.set_account("acme", &at("one"), Some("t1")).await.unwrap();
    service.connect("acme").await.unwrap();
    first_read(&sync);
    let hold = sync.fake.hold_next_read();
    let running = tokio::spawn({
        let acme = service.get("acme").unwrap().clone();
        async move { acme.run().await }
    });
    hold.started.notified().await;
    service.disconnect("acme").await.unwrap();

    let values = at("two");
    let mut change = Box::pin(service.set_account("acme", &values, Some("t2")));
    let early = tokio::time::timeout(std::time::Duration::from_millis(50), &mut change).await;
    assert!(early.is_err());
    assert_eq!(stored(&sync), pair("one", "t1"));

    hold.released.notify_one();
    running.await.unwrap();
    assert!(matches!(change.await.unwrap(), SyncChange::Saved(_)));
    assert_eq!(stored(&sync), pair("two", "t2"));
}

struct BrokenStorage;

impl ExtensionStore for BrokenStorage {
    fn get(&self, _: &str, _: &str) -> Result<Option<String>, pa_application::port::outbound::StoreError> {
        Err(pa_application::port::outbound::StoreError("storage down".into()))
    }
    fn set(&self, _: &str, _: &str, _: &str) -> Result<(), pa_application::port::outbound::StoreError> {
        unreachable!()
    }
    fn remove(&self, _: &str, _: &str) -> Result<(), pa_application::port::outbound::StoreError> {
        unreachable!()
    }
}

#[tokio::test]
async fn a_store_error_on_the_token_check_is_not_taken_for_no_token() {
    let fakes = Fakes::new().with_task_extension();
    let ports = Ports { extension_storage: Arc::new(BrokenStorage), ..fakes.ports() };
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let services = Services::new(ports, support::settings(), tokens).unwrap();

    assert!(services.sync.connect("acme").await.is_err());
    assert_eq!(fakes.store.extension_settings("acme").unwrap(), ExtensionSettings::default());
}

#[tokio::test]
async fn while_connected_the_token_stays_and_disconnecting_keeps_it() {
    let sync = Sync::new();
    let service = &sync.services.sync;

    assert_eq!(service.set_token("acme", "other").await.unwrap(), SyncChange::Connected);
    assert_eq!(service.remove_token("acme").await.unwrap(), SyncChange::Connected);
    assert_eq!(sync.fakes.store.get("acme", TOKEN_KEY).unwrap().as_deref(), Some("acme-token"));

    service.disconnect("acme").await.unwrap();

    assert_eq!(sync.fakes.store.get("acme", TOKEN_KEY).unwrap().as_deref(), Some("acme-token"));
    assert!(service.get("acme").unwrap().view().await.unwrap().token_set);
}

#[tokio::test]
async fn connecting_stores_the_answer_and_starts_a_sync_that_keeps_nothing_and_lists_the_projects() {
    let sync = Sync::not_connected();
    shopping_and_inbox(&sync);

    let SyncChange::Saved(answered) = sync.services.sync.get("acme").unwrap().connect().await.unwrap() else {
        panic!("not saved")
    };
    assert!(answered.status.running);
    assert_eq!(answered.status.synced_at, None);
    sync.services.sync.get("acme").unwrap().run().await;
    let view = sync.services.sync.get("acme").unwrap().view().await.unwrap();

    assert!(!view.status.running);
    assert!(view.token_set);
    assert_eq!(view.settings.connected_at, Some(sync.clock.now()));
    assert_eq!(view.settings.kept, Kept::Some(vec![]));
    assert_eq!(view.settings.interval_minutes, 5);
    let names: Vec<&str> = view.projects.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Inbox", "Shopping List"]);
    assert!(sync.titles().is_empty());
    assert!(sync.fakes.store.projects().unwrap().is_empty());
    assert_eq!(view.status.synced_at, Some(sync.clock.now()));
}

#[tokio::test]
async fn a_project_the_user_did_not_choose_brings_in_nothing() {
    let sync = Sync::not_connected();
    shopping_and_inbox(&sync);
    sync.services.sync.get("acme").unwrap().connect().await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    shopping_and_inbox(&sync);

    sync.services.sync.get("acme").unwrap().save(keeping(&["p1"]), 5, None).await.unwrap();

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["Buy milk"]);
    let projects: Vec<String> = sync.fakes.store.projects().unwrap().into_iter().map(|p| p.title).collect();
    assert_eq!(projects, ["Shopping List"]);
}

#[tokio::test]
async fn each_chosen_project_is_a_local_project_and_keeping_all_takes_a_project_created_later() {
    let sync = Sync::not_connected();
    shopping_and_inbox(&sync);
    sync.services.sync.get("acme").unwrap().connect().await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    shopping_and_inbox(&sync);
    sync.services.sync.get("acme").unwrap().save(keeping(&["p1", "p2"]), 5, None).await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.fakes.store.projects().unwrap().len(), 2);

    shopping_and_inbox(&sync);
    sync.services.sync.get("acme").unwrap().save(Kept::All, 5, None).await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(TaskChanges {
        projects: vec![project("p3", "Garden")],
        tasks: vec![task("t3", "p3", "Mow")],
        ..changes("token-2")
    });
    sync.services.sync.get("acme").unwrap().run().await;

    let projects: Vec<String> = sync.fakes.store.projects().unwrap().into_iter().map(|p| p.title).collect();
    assert_eq!(projects, ["Shopping List", "Inbox", "Garden"]);
}

#[tokio::test]
async fn the_inbox_is_kept_like_any_other_project() {
    let sync = Sync::not_connected();
    shopping_and_inbox(&sync);
    sync.services.sync.get("acme").unwrap().connect().await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    shopping_and_inbox(&sync);

    sync.services.sync.get("acme").unwrap().save(keeping(&["p2"]), 5, None).await.unwrap();

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["Water the plants"]);
    assert_eq!(sync.fakes.store.projects().unwrap()[0].title, "Inbox");
}

#[tokio::test]
async fn saving_the_settings_reads_everything_again_so_the_tasks_of_a_newly_chosen_project_come_in() {
    let sync = Sync::not_connected();
    shopping_and_inbox(&sync);
    sync.services.sync.get("acme").unwrap().connect().await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.point().as_deref(), Some("token-1"));
    shopping_and_inbox(&sync);

    sync.services.sync.get("acme").unwrap().save(keeping(&["p1"]), 5, None).await.unwrap();

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.asked_since().last(), Some(&None));
    assert_eq!(sync.titles(), ["Buy milk"]);
}

#[tokio::test]
async fn a_task_moved_at_the_connector_to_a_project_that_is_not_kept_loses_its_link_and_stays() {
    let sync = Sync::not_connected();
    shopping_and_inbox(&sync);
    sync.services.sync.get("acme").unwrap().connect().await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    shopping_and_inbox(&sync);
    sync.services.sync.get("acme").unwrap().save(keeping(&["p1"]), 5, None).await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(TaskChanges { tasks: vec![task("t1", "p2", "Buy milk")], ..changes("token-2") });

    sync.services.sync.get("acme").unwrap().run().await;

    let milk = sync.task("Buy milk");
    assert_eq!(milk.link, None);
    assert_eq!(sync.fakes.store.all_tasks().unwrap().len(), 1);
}

#[tokio::test]
async fn after_a_disconnect_no_sync_asks_the_extension_and_the_linked_tasks_stay() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.get("acme").unwrap().run().await;

    let view = sync.services.sync.get("acme").unwrap().disconnect().await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    sync.advance(60);
    sync.services.sync.get("acme").unwrap().run_if_due().await;

    assert_eq!(view.settings.connected_at, None);
    assert_eq!(view.settings.kept, Kept::All);
    assert_eq!(sync.fake.asked_since().len(), 1);
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
}

#[tokio::test]
async fn the_interval_the_user_saved_is_the_one_the_loop_waits() {
    let sync = Sync::new();
    for point in ["a", "b", "c", "d"] {
        sync.fake.read(TaskChanges { next: point.into(), ..TaskChanges::default() });
    }
    sync.services.sync.get("acme").unwrap().save(Kept::All, 15, None).await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.fake.asked_since().len(), 1);

    sync.advance(5);
    sync.services.sync.get("acme").unwrap().run_if_due().await;
    assert_eq!(sync.fake.asked_since().len(), 1);
    sync.advance(10);
    sync.services.sync.get("acme").unwrap().run_if_due().await;
    assert_eq!(sync.fake.asked_since().len(), 2);
}

#[tokio::test]
async fn an_interval_outside_one_minute_to_one_day_is_refused_and_so_is_a_save_while_not_connected() {
    let sync = Sync::new();
    for minutes in [0, 1441] {
        assert_eq!(
            sync.services.sync.get("acme").unwrap().save(Kept::All, minutes, None).await.unwrap(),
            SyncChange::Invalid
        );
    }
    assert_eq!(sync.fakes.store.extension_settings("acme").unwrap().interval_minutes, 5);
    for minutes in [1, 1440] {
        assert!(matches!(
            sync.services.sync.get("acme").unwrap().save(Kept::All, minutes, None).await.unwrap(),
            SyncChange::Saved(_)
        ));
    }
    let not_connected = Sync::not_connected();
    assert_eq!(
        not_connected.services.sync.get("acme").unwrap().save(Kept::All, 5, None).await.unwrap(),
        SyncChange::NotConnected
    );
}

/// Connected, with "Shopping List" kept: "Buy milk" is a Linked Task in a linked Project.
async fn keeping_shopping() -> Sync {
    let sync = Sync::not_connected();
    shopping_and_inbox(&sync);
    sync.services.sync.get("acme").unwrap().connect().await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    shopping_and_inbox(&sync);
    sync.services.sync.get("acme").unwrap().save(keeping(&["p1"]), 5, None).await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    sync
}

#[tokio::test]
async fn dropping_a_project_with_no_answer_saves_nothing_and_asks_for_the_choice() {
    let sync = keeping_shopping().await;
    let before = sync.fakes.store.extension_settings("acme").unwrap();

    let change = sync.services.sync.get("acme").unwrap().save(keeping(&["p2"]), 30, None).await.unwrap();

    assert_eq!(change, SyncChange::ChoiceNeeded);
    assert_eq!(sync.fakes.store.extension_settings("acme").unwrap(), before);
    assert_eq!(sync.titles(), ["Buy milk"]);
    assert_eq!(sync.point().as_deref(), Some("token-1"));
    assert_eq!(sync.fake.asked_since().len(), 2);
}

#[tokio::test]
async fn keeping_the_tasks_removes_the_link_and_the_user_can_then_change_them() {
    let sync = keeping_shopping().await;
    let milk = sync.task("Buy milk");
    sync.fake.read(everything(
        vec![project("p1", "Shopping List"), project("p2", "Inbox")],
        vec![task("t2", "p2", "Water the plants")],
        "token-2",
    ));

    sync.services.sync.get("acme").unwrap().save(keeping(&["p2"]), 5, Some(Unkept::Keep)).await.unwrap();

    sync.services.sync.get("acme").unwrap().run().await;

    let edited = sync.services.tasks.edit_task(milk.id, "Buy oat milk", "", None).await.unwrap();
    assert!(matches!(edited, pa_application::port::inbound::TaskEdit::Edited(_)));
    let projects = sync.fakes.store.projects().unwrap();
    assert_eq!(
        projects.iter().map(|p| (p.title.as_str(), p.link.is_some())).collect::<Vec<_>>(),
        [("Shopping List", false), ("Inbox", true)]
    );
    assert_eq!(sync.task("Buy oat milk").link, None);
    assert_eq!(sync.task("Buy oat milk").project, Some(projects[0].id));
}

#[tokio::test]
async fn removing_the_tasks_deletes_more_than_the_cap_of_one_sync_at_once() {
    let sync = Sync::not_connected();
    let tasks =
        |n: usize| (0..n).map(|n| task(&format!("t{n}"), "p1", &format!("Task {n}"))).collect::<Vec<_>>();
    sync.fake.read(everything(vec![project("p1", "Shopping List")], vec![], "token-1"));
    sync.services.sync.get("acme").unwrap().connect().await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(everything(vec![project("p1", "Shopping List")], tasks(60), "token-2"));
    sync.services.sync.get("acme").unwrap().save(keeping(&["p1"]), 5, None).await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.fakes.store.all_tasks().unwrap().len(), 60);
    sync.fake.read(everything(vec![project("p1", "Shopping List")], vec![], "token-3"));

    sync.services.sync.get("acme").unwrap().save(keeping(&[]), 5, Some(Unkept::Remove)).await.unwrap();

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fakes.store.all_tasks().unwrap().is_empty());
    assert!(sync.fakes.store.projects().unwrap().is_empty());
    assert_eq!(sync.fake.asked_ids(), Vec::<String>::new());
}

#[tokio::test]
async fn neither_answer_asks_the_extension_for_anything_but_the_read() {
    for answer in [Unkept::Keep, Unkept::Remove] {
        let sync = keeping_shopping().await;
        sync.fake.read(everything(vec![project("p1", "Shopping List")], vec![], "token-2"));

        sync.services.sync.get("acme").unwrap().save(keeping(&[]), 5, Some(answer)).await.unwrap();

        sync.services.sync.get("acme").unwrap().run().await;

        assert_eq!(sync.fake.asked_since(), [None, None, None]);
        assert!(sync.fake.asked_ids().is_empty());
    }
}

#[tokio::test]
async fn keeping_the_project_again_brings_its_tasks_in_as_new_linked_tasks_next_to_the_ones_that_stayed() {
    let sync = keeping_shopping().await;
    sync.fake.read(everything(vec![project("p1", "Shopping List")], vec![], "token-2"));
    sync.services.sync.get("acme").unwrap().save(keeping(&[]), 5, Some(Unkept::Keep)).await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    shopping_and_inbox(&sync);

    sync.services.sync.get("acme").unwrap().save(keeping(&["p1"]), 5, None).await.unwrap();

    sync.services.sync.get("acme").unwrap().run().await;

    let tasks = sync.fakes.store.all_tasks().unwrap();
    assert_eq!(
        tasks.iter().map(|t| (t.title.as_str(), t.link.is_some())).collect::<Vec<_>>(),
        [("Buy milk", false), ("Buy milk", true)]
    );
    let projects = sync.fakes.store.projects().unwrap();
    assert_eq!(
        projects.iter().map(|p| (p.title.as_str(), p.link.is_some())).collect::<Vec<_>>(),
        [("Shopping List", false), ("Shopping List (Acme)", true)]
    );
    assert_eq!(tasks[1].project, Some(projects[1].id));
}

#[tokio::test]
async fn dropping_a_project_that_was_never_brought_in_needs_no_answer() {
    let sync = Sync::not_connected();
    shopping_and_inbox(&sync);
    sync.services.sync.get("acme").unwrap().connect().await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    // The Sync that follows the choice fails, so no local Project comes of it.
    sync.fake.fail_read("status 500");
    sync.services.sync.get("acme").unwrap().save(keeping(&["p1"]), 5, None).await.unwrap();
    sync.services.sync.get("acme").unwrap().run().await;
    assert!(sync.fakes.store.projects().unwrap().is_empty());
    sync.fake.fail_read("status 500");

    let change = sync.services.sync.get("acme").unwrap().save(keeping(&[]), 5, None).await.unwrap();

    assert!(matches!(change, SyncChange::Saved(_)));
}

#[tokio::test]
async fn saving_and_running_now_answer_while_a_read_is_under_way_and_the_read_made_for_the_old_settings_applies_nothing()
 {
    let sync = Sync::new();
    first_read(&sync);
    let hold = sync.fake.hold_next_read();
    let syncing = sync.services.clone();
    let under_way = tokio::spawn(async move { syncing.sync.get("acme").unwrap().run().await });
    hold.started.notified().await;

    let saved = within_five_seconds(sync.services.sync.get("acme").unwrap().save(keeping(&["p1"]), 10, None))
        .await
        .expect("save waited");
    assert!(matches!(saved.unwrap(), SyncChange::Saved(_)));
    let view = within_five_seconds(sync.services.sync.run_now("acme"))
        .await
        .expect("run now waited")
        .unwrap()
        .unwrap();
    assert!(view.status.running);
    hold.released.notify_one();
    under_way.await.unwrap();

    assert!(sync.titles().is_empty());
    assert_eq!(sync.point(), None);
    // The save asked for a Sync: the one that was woken reads again with the new settings.
    sync.services.sync.get("acme").unwrap().woken().await;
    first_read(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
}

// The user's changes to Linked Tasks reach the Connector (ADR 0049).

/// Connected as the page leaves it, with the Linked Tasks "Buy milk" (with the linked Subtask "Oat") and "Buy bread".
async fn with_milk_and_bread() -> Sync {
    milk_and_bread_on(Sync::new()).await
}

async fn milk_and_bread_on(sync: Sync) -> Sync {
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk"), under("s1", "t1", "Oat"), task("t2", "p1", "Buy bread")],
        "token-1",
    ));
    sync.services.sync.get("acme").unwrap().run().await;
    sync
}

fn done_at_acme(id: &str, title: &str) -> Completion {
    Completion { task: RemoteTask { done: true, ..task(id, "p1", title) }, next: None }
}

impl Sync {
    fn id_of(&self, title: &str) -> pa_domain::model::TaskId {
        self.task(title).id
    }

    fn waiting(&self) -> Vec<(String, bool)> {
        self.fakes
            .store
            .pending_changes()
            .unwrap()
            .into_iter()
            .map(|c| (c.external_id.clone(), c.done_value().unwrap()))
            .collect()
    }

    fn disclosed(&self) -> Vec<pa_domain::connector::Disclosure> {
        DisclosureStore::all(&*self.fakes.store).unwrap()
    }
}

#[tokio::test]
async fn ticking_a_linked_task_stores_a_change_with_a_key_who_made_it_and_when_in_the_same_step_and_marks_it_pending()
 {
    let sync = with_milk_and_bread().await;

    let ticked = sync.services.tasks.set_task_done(sync.id_of("Buy milk"), true).await.unwrap().unwrap();

    assert!(ticked.done && ticked.link.unwrap().pending);
    let stored = sync.fakes.store.pending_changes().unwrap();
    // The open linked Subtask the Task completes is a change of its own, stored before its Task's.
    let seen: Vec<_> = stored
        .iter()
        .map(|c| (c.connector.as_str(), c.external_id.as_str(), c.done_value().unwrap(), c.author))
        .collect();
    assert_eq!(seen, [("acme", "s1", true, Author::User), ("acme", "t1", true, Author::User)]);
    assert!(stored.iter().all(|c| c.made_at == sync.clock.now() && c.key.len() == 36));
    assert_ne!(stored[0].key, stored[1].key);
    let listed = sync.services.tasks.all_tasks().await.unwrap();
    let pending =
        |title: &str| listed.iter().find(|t| t.title == title).unwrap().link.as_ref().unwrap().pending;
    assert!(pending("Buy milk") && !pending("Buy bread"));
    assert!(sync.services.tasks.all_subtasks().await.unwrap()[0].link.as_ref().unwrap().pending);
}

#[tokio::test]
async fn a_change_to_an_item_with_something_to_send_asks_for_a_sync_now_and_another_change_does_not() {
    let sync = with_milk_and_bread().await;
    let tasks = &sync.services.tasks;
    let acme = sync.services.sync.get("acme").unwrap();
    let asked = async || {
        let asked = acme.status().running;
        sync.fake.read(changes("next"));
        acme.run().await;
        asked
    };
    let (milk, bread) = (sync.id_of("Buy milk"), sync.id_of("Buy bread"));
    let shopping = sync.task("Buy milk").project;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0).id;
    assert!(!asked().await);

    tasks.set_subtask_done(oat, true).await.unwrap();
    assert!(asked().await, "a Subtask is ticked");
    tasks.edit_task(bread, "Buy rye bread", "", None).await.unwrap();
    assert!(asked().await, "a Task is edited");
    sync.fake.create_with(Err(ExtensionError("timed out".into())));
    tasks.create_task(shopping, "Buy eggs", "", None).await.unwrap();
    assert!(asked().await, "a Task is created in a linked Project");
    // Its create was not sent. The edit is part of that create, so it stores no change of its own.
    sync.fake.create_with(Err(ExtensionError("timed out".into())));
    tasks.edit_task(sync.id_of("Buy eggs"), "Buy six eggs", "", None).await.unwrap();
    assert!(asked().await, "a Task whose create still waits is edited");
    tasks.delete_task(milk).await.unwrap();
    assert!(asked().await, "a Linked Task is deleted");

    tasks.create_task(None, "Mine", "", None).await.unwrap();
    tasks.set_task_done(sync.id_of("Mine"), true).await.unwrap();
    assert!(!asked().await, "a Task that is not linked");
}

#[tokio::test]
async fn ticking_a_linked_subtask_stores_one_change_for_it_and_a_task_that_is_not_linked_stores_none() {
    let sync = with_milk_and_bread().await;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0);

    let ticked = sync.services.tasks.set_subtask_done(oat.id, true).await.unwrap().unwrap();

    assert!(ticked.done && ticked.link.unwrap().pending);
    assert_eq!(sync.waiting(), [("s1".to_string(), true)]);
    let own = pa_domain::tasks::Task { link: None, ..sync.task("Buy bread") };
    sync.fakes
        .store
        .add_task(&pa_domain::tasks::Task {
            id: pa_domain::model::TaskId::mint(),
            title: "Mine".into(),
            ..own
        })
        .unwrap();
    sync.services.tasks.set_task_done(sync.id_of("Mine"), true).await.unwrap();
    assert_eq!(sync.waiting(), [("s1".to_string(), true)]);
}

#[tokio::test]
async fn the_same_change_again_keeps_the_stored_one_with_its_key_and_the_opposite_one_replaces_it_with_a_new_key()
 {
    let sync = with_milk_and_bread().await;
    let bread = sync.id_of("Buy bread");

    sync.services.tasks.set_task_done(bread, true).await.unwrap();
    let first = sync.fakes.store.pending_changes().unwrap();
    sync.services.tasks.set_task_done(bread, true).await.unwrap();
    assert_eq!(sync.fakes.store.pending_changes().unwrap(), first);

    // Collapse to the last: one reopen is sent, not a close and then a reopen.
    sync.services.tasks.set_task_done(bread, false).await.unwrap();
    let last = sync.fakes.store.pending_changes().unwrap();
    assert_eq!(last.len(), 1);
    assert_eq!(last[0].done_value(), Some(false));
    assert_ne!(last[0].key, first[0].key);
    // Reopening an item that is open with nothing waiting stores nothing.
    sync.fakes.store.remove_change(&last[0].key).unwrap();
    sync.services.tasks.set_task_done(bread, false).await.unwrap();
    assert!(sync.waiting().is_empty());
}

#[tokio::test]
async fn a_sync_sends_the_stored_changes_before_it_reads_oldest_first_and_then_reads_as_before() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy milk"), true).await.unwrap();
    let keys: Vec<String> = sync.fakes.store.pending_changes().unwrap().into_iter().map(|c| c.key).collect();
    sync.fake.complete_with(Ok(Some(done_at_acme("s1", "Oat"))));
    sync.fake.complete_with(Ok(Some(done_at_acme("t1", "Buy milk"))));
    // A failed read does not keep the sends from happening: they come first.
    sync.fake.fail_read("status 500");

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(
        sync.fake.completed(),
        [("s1".to_string(), true, keys[0].clone()), ("t1".to_string(), true, keys[1].clone())]
    );
    assert!(sync.waiting().is_empty());
    assert_eq!(sync.fake.asked_since(), [None, Some("token-1".to_string())]);
}

#[tokio::test]
async fn each_send_writes_a_disclosure_before_the_call_with_no_session_naming_the_command_the_task_and_the_approval()
 {
    let sync = with_milk_and_bread().await;
    let approval = sync.fakes.store.extension_settings("acme").unwrap().consent.unwrap().id;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    // The call fails, and the Disclosure is there all the same: it is written before the call.
    sync.fake.complete_with(Err(ExtensionError("timed out".into())));
    sync.fake.fail_read("status 500");

    sync.services.sync.get("acme").unwrap().run().await;

    let [disclosure] = &sync.disclosed()[..] else { panic!("{:?}", sync.disclosed()) };
    assert_eq!((disclosure.session_id.clone(), disclosure.reply_id), (None, None));
    assert_eq!((disclosure.connector.as_str(), disclosure.tool.as_str()), ("acme", "complete"));
    // What leaves the machine: the id and the key. The title is not sent, so it is not recorded.
    let key = sync.fakes.store.pending_changes().unwrap()[0].key.clone();
    let sent: serde_json::Value = serde_json::from_str(&disclosure.arguments).unwrap();
    assert_eq!(sent, serde_json::json!({ "id": "t2", "key": key }));
    assert_eq!((disclosure.approval_id, disclosure.choice), (approval, ApprovalChoice::Always));
    assert_eq!(disclosure.disclosed_at, sync.clock.now());
}

#[tokio::test]
async fn a_send_that_fails_keeps_the_change_sends_it_again_with_the_same_key_and_the_rest_of_the_sync_runs() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    let key = sync.fakes.store.pending_changes().unwrap()[0].key.clone();
    sync.fake.complete_with(Err(ExtensionError("status 503".into())));
    sync.fake.read(TaskChanges { tasks: vec![task("t3", "p1", "Buy eggs")], ..changes("token-2") });

    sync.services.sync.get("acme").unwrap().run().await;

    // The read ran: its task came in, and the point moved. The change waits.
    assert!(sync.titles().contains(&"Buy eggs".to_string()));
    assert_eq!(sync.point().as_deref(), Some("token-2"));
    assert_eq!(sync.waiting(), [("t2".to_string(), true)]);
    assert_eq!(sync.services.sync.get("acme").unwrap().status().problem, None);

    sync.fake.complete_with(Ok(Some(done_at_acme("t2", "Buy bread"))));
    sync.fake.read(changes("token-3"));
    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.completed(), [("t2".to_string(), true, key.clone()), ("t2".to_string(), true, key)]);
    assert!(sync.waiting().is_empty());
    assert!(sync.task("Buy bread").done);
    assert_eq!(sync.disclosed().len(), 2);
}

#[tokio::test]
async fn a_read_does_not_undo_a_completion_that_is_waiting_to_be_sent() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    sync.fake.complete_with(Err(ExtensionError("timed out".into())));
    // Acme still has it open, and changed its title.
    sync.fake.read(TaskChanges { tasks: vec![task("t2", "p1", "Buy rye bread")], ..changes("token-2") });

    sync.services.sync.get("acme").unwrap().run().await;

    let bread = sync.task("Buy rye bread");
    assert!(bread.done, "the read took the done mark back");
    assert_eq!(sync.waiting(), [("t2".to_string(), true)]);
}

#[tokio::test]
async fn a_read_that_says_completed_does_not_undo_a_reopen_that_is_waiting() {
    let sync = with_milk_and_bread().await;
    let bread = sync.id_of("Buy bread");
    sync.fakes.store.complete_linked("acme", "t2").unwrap();
    sync.services.tasks.set_task_done(bread, false).await.unwrap();
    sync.fake.complete_with(Err(ExtensionError("timed out".into())));
    sync.fake.read(removing("token-2", vec![("t2".into(), Removal::Completed)]));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(!sync.task("Buy bread").done);
}

#[tokio::test]
async fn after_the_send_a_repeating_linked_task_is_not_done_with_its_new_due_day_and_a_next_task_goes_last() {
    let sync = Sync::new();
    let repeating = RemoteTask {
        due: "2026-11-20".parse().ok(),
        repeats: Some("every day".into()),
        ..task("t1", "p1", "Water the plants")
    };
    sync.fake.read(everything(vec![project("p1", "Home")], vec![repeating.clone()], "token-1"));
    sync.services.sync.get("acme").unwrap().run().await;
    let ticked =
        sync.services.tasks.set_task_done(sync.id_of("Water the plants"), true).await.unwrap().unwrap();
    assert!(ticked.done, "the user sees it done until the send");
    sync.fake.complete_with(Ok(Some(Completion {
        task: RemoteTask { due: "2026-11-21".parse().ok(), ..repeating },
        next: Some(task("t9", "p1", "Next one")),
    })));
    sync.fake.read(changes("token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    let water = sync.task("Water the plants");
    assert_eq!(
        (water.done, water.due, water.repeats.as_deref()),
        (false, "2026-11-21".parse().ok(), Some("every day"))
    );
    assert_eq!(sync.titles(), ["Water the plants", "Next one"]);
    assert!(sync.waiting().is_empty());
}

#[tokio::test]
async fn a_task_the_user_completed_here_that_is_gone_at_acme_stays_as_a_local_task_without_its_link() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    sync.fake.complete_with(Ok(None));
    sync.fake.read(changes("token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
    let bread = sync.task("Buy bread");
    assert!(bread.done && bread.link.is_none());
    assert!(sync.waiting().is_empty());
}

#[tokio::test]
async fn a_task_the_user_completed_here_that_a_read_names_as_deleted_stays_as_a_local_task_without_its_link()
{
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    sync.fake.complete_with(Err(ExtensionError("timed out".into())));
    sync.fake.read(removing("token-2", vec![("t2".into(), Removal::Deleted)]));

    sync.services.sync.get("acme").unwrap().run().await;

    let bread = sync.task("Buy bread");
    assert!(bread.done && bread.link.is_none());
    assert!(sync.waiting().is_empty());
}

#[tokio::test]
async fn nothing_is_sent_under_an_answer_to_the_first_text_and_the_change_goes_when_the_user_confirms() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();

    // An answer given when the dialog said "nothing at Acme": connected, but it covers no send.
    let old = ExtensionSettings {
        connected_at: Some(sync.clock.now()),
        consent: None,
        kept: Kept::All,
        interval_minutes: 5,
    };
    sync.fakes.store.save_extension_settings("acme", &old).unwrap();
    sync.fake.read(changes("token-2"));
    sync.services.sync.get("acme").unwrap().run().await;
    assert!(sync.fake.completed().is_empty());
    assert!(sync.disclosed().is_empty());
    assert_eq!(sync.waiting(), [("t2".to_string(), true)]);
    assert!(
        sync.services.sync.get("acme").unwrap().view().await.unwrap().settings.approves_changes().is_none()
    );

    // The user confirms the new text: the same answer is asked again, and the change goes.
    sync.services.sync.get("acme").unwrap().connect().await.unwrap();
    assert_eq!(
        sync.fakes.store.extension_settings("acme").unwrap().consent.map(|c| c.version),
        Some(CONSENT_VERSION)
    );
    sync.fake.complete_with(Ok(Some(done_at_acme("t2", "Buy bread"))));
    sync.fake.read(changes("token-3"));
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.fake.completed().len(), 1);
    assert!(sync.waiting().is_empty());
}

#[tokio::test]
async fn disconnecting_removes_the_stored_changes_keeps_the_items_as_they_are_and_nothing_is_sent_after_a_reconnect()
 {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();

    sync.services.sync.get("acme").unwrap().disconnect().await.unwrap();

    assert!(sync.waiting().is_empty());
    assert!(sync.task("Buy bread").done);
    assert_eq!(sync.point(), None, "the next read after a reconnect is of everything");
    sync.services.sync.get("acme").unwrap().run().await;
    sync.services.sync.get("acme").unwrap().connect().await.unwrap();
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk"), task("t2", "p1", "Buy bread")],
        "token-2",
    ));
    sync.services.sync.get("acme").unwrap().run().await;
    assert!(sync.fake.completed().is_empty());
    assert!(!sync.task("Buy bread").done, "the read after the reconnect puts Acme's state back");
}

#[tokio::test]
async fn a_disconnect_during_a_sync_stops_the_sends_after_the_one_under_way() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy milk"), true).await.unwrap();
    let store = sync.fakes.store.clone();
    sync.fake.during_complete(move || {
        let settings = ExtensionSettings { connected_at: None, ..store.extension_settings("acme").unwrap() };
        store.save_extension_settings("acme", &settings).unwrap();
    });
    sync.fake.complete_with(Ok(Some(done_at_acme("s1", "Oat"))));
    sync.fake.read(changes("token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent: Vec<String> = sync.fake.completed().into_iter().map(|(id, ..)| id).collect();
    assert_eq!(sent, ["s1"]);
    assert_eq!(sync.disclosed().len(), 1);
}

#[tokio::test]
async fn a_change_the_user_replaced_during_a_sync_is_not_sent_with_its_old_key() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy milk"), true).await.unwrap();
    let store = sync.fakes.store.clone();
    sync.fake.during_complete(move || {
        // Tick then untick "Buy milk" while the first send waits: its stored row gets a new key.
        let old = store.pending_changes().unwrap().into_iter().find(|c| c.external_id == "t1").unwrap();
        store.remove_change(&old.key).unwrap();
        store
            .add_change(&PendingChange { change: Change::Done(false), key: "new-key".into(), ..old })
            .unwrap();
    });
    sync.fake.complete_with(Ok(Some(done_at_acme("s1", "Oat"))));
    sync.fake.read(changes("token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent: Vec<String> = sync.fake.completed().into_iter().map(|(id, ..)| id).collect();
    assert_eq!(sent, ["s1"]);
    assert_eq!(sync.disclosed().len(), 1);
    assert_eq!(sync.waiting(), [("t1".to_string(), false)]);
}

/// Ticks "Buy bread" and runs `syncs` Syncs in which the send fails and the read changes nothing.
async fn failing_sends(sync: &Sync, syncs: usize) {
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    for n in 0..syncs {
        sync.fake.complete_with(Err(ExtensionError("timed out".into())));
        sync.fake.read(changes(&format!("token-{n}")));
        sync.services.sync.get("acme").unwrap().run().await;
    }
}

#[tokio::test]
async fn a_change_that_fails_three_times_is_not_sent_again_and_the_settings_page_says_so() {
    let sync = with_milk_and_bread().await;
    assert_eq!(sync.services.sync.get("acme").unwrap().view().await.unwrap().status.problem, None);

    failing_sends(&sync, 3).await;
    // The fourth Sync reads nothing about the item: the change stays, unsent.
    sync.fake.read(changes("token-4"));
    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.completed().len(), 3);
    assert_eq!(sync.disclosed().len(), 3, "no fourth Disclosure");
    assert_eq!(sync.waiting(), [("t2".to_string(), true)]);
    assert_eq!(
        sync.services.sync.get("acme").unwrap().view().await.unwrap().status.problem.as_deref(),
        Some("A change could not be sent to Acme.")
    );
    let listed = sync.services.tasks.all_tasks().await.unwrap();
    assert!(listed.iter().find(|t| t.title == "Buy bread").unwrap().link.as_ref().unwrap().pending);
}

#[tokio::test]
async fn the_problem_names_how_many_changes_were_stopped() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy milk"), true).await.unwrap();
    for n in 0..3 {
        sync.fake.complete_with(Err(ExtensionError("status 503".into())));
        sync.fake.complete_with(Err(ExtensionError("status 503".into())));
        sync.fake.read(changes(&format!("token-{n}")));
        sync.services.sync.get("acme").unwrap().run().await;
    }

    assert_eq!(
        sync.services.sync.get("acme").unwrap().view().await.unwrap().status.problem.as_deref(),
        Some("2 changes could not be sent to Acme.")
    );
}

#[tokio::test]
async fn a_stopped_change_is_removed_when_a_later_read_names_its_item_and_the_item_follows_acme() {
    let sync = with_milk_and_bread().await;
    failing_sends(&sync, 3).await;
    assert!(sync.task("Buy bread").done);

    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk"), task("t2", "p1", "Buy bread")],
        "token-4",
    ));
    sync.services.sync.get("acme").unwrap().run().await;

    assert!(!sync.task("Buy bread").done);
    assert!(sync.waiting().is_empty());
    assert_eq!(sync.services.sync.get("acme").unwrap().view().await.unwrap().status.problem, None);
    assert_eq!(sync.fake.completed().len(), 3);
}

#[tokio::test]
async fn the_user_changing_a_stopped_item_again_stores_a_new_change_with_no_attempts() {
    let sync = with_milk_and_bread().await;
    failing_sends(&sync, 3).await;

    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), false).await.unwrap();

    let [change] = &sync.fakes.store.pending_changes().unwrap()[..] else { panic!() };
    assert_eq!((change.done_value().unwrap(), change.attempts, change.stopped()), (false, 0, false));
    assert_eq!(sync.services.sync.get("acme").unwrap().view().await.unwrap().status.problem, None);
}

#[tokio::test]
async fn a_repeated_value_after_a_send_whose_answer_was_lost_reuses_the_key_so_it_is_carried_out_once() {
    let sync = with_milk_and_bread().await;
    let bread = sync.id_of("Buy bread");
    failing_sends(&sync, 1).await;
    let first = sync.fake.completed()[0].2.clone();

    // Untick and tick again before the next Sync.
    sync.services.tasks.set_task_done(bread, false).await.unwrap();
    let reopen = sync.fakes.store.pending_changes().unwrap()[0].key.clone();
    assert_ne!(reopen, first);
    sync.services.tasks.set_task_done(bread, true).await.unwrap();

    let [again] = &sync.fakes.store.pending_changes().unwrap()[..] else { panic!() };
    assert_eq!((again.done_value().unwrap(), again.key.as_str(), again.attempts), (true, first.as_str(), 0));
    sync.fake.complete_with(Ok(Some(done_at_acme("t2", "Buy bread"))));
    sync.fake.read(changes("token-9"));
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.fake.completed()[1], ("t2".to_string(), true, first));
}

#[tokio::test]
async fn a_change_for_an_item_whose_project_is_no_longer_kept_is_dropped_and_not_sent() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    let settings =
        ExtensionSettings { kept: keeping(&["p9"]), ..sync.fakes.store.extension_settings("acme").unwrap() };
    sync.fakes.store.save_extension_settings("acme", &settings).unwrap();
    sync.fake.read(changes("token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.completed().is_empty());
    assert!(sync.disclosed().is_empty());
    assert!(sync.waiting().is_empty());
}

#[tokio::test]
async fn completing_a_linked_task_that_repeats_leaves_its_subtasks_open_and_stores_only_its_change() {
    let sync = Sync::new();
    let repeating = RemoteTask { repeats: Some("every day".into()), ..task("t1", "p1", "Water the plants") };
    sync.fake.read(everything(
        vec![project("p1", "Home")],
        vec![repeating, under("s1", "t1", "Fill the can")],
        "token-1",
    ));
    sync.services.sync.get("acme").unwrap().run().await;

    sync.services.tasks.set_task_done(sync.id_of("Water the plants"), true).await.unwrap();

    assert_eq!(sync.waiting(), [("t1".to_string(), true)]);
    assert!(sync.fakes.store.all_subtasks().unwrap().iter().all(|s| !s.done));
}

#[tokio::test]
async fn a_change_the_model_makes_to_a_linked_task_is_refused_as_before_and_one_stored_for_the_model_is_never_sent()
 {
    let sync = with_milk_and_bread().await;
    let ask = |arguments: &str| ToolCall {
        id: "c".into(),
        name: "mark_task_done".into(),
        arguments: arguments.into(),
    };

    for arguments in
        [r#"{"task":"Buy bread","done":true}"#, r#"{"task":"Buy milk","subtask":"Oat","done":true}"#]
    {
        let told = sync.services.tasks.answer(ask(arguments)).await.unwrap();
        assert!(told.result.starts_with("Not changed"), "{}", told.result);
    }
    assert!(sync.waiting().is_empty());
    assert!(!sync.task("Buy bread").done);

    // Later tickets store a change of the model's and ask the user first; this one never sends it.
    sync.fakes
        .store
        .add_change(&PendingChange {
            connector: "acme".into(),
            external_id: "t2".into(),
            change: Change::Done(true),
            key: "model-key".into(),
            author: Author::Model,
            made_at: sync.clock.now(),
            attempts: 0,
            tried: None,
            tried_edit: Replaced::default(),
        })
        .unwrap();
    sync.fake.read(changes("token-2"));
    sync.services.sync.get("acme").unwrap().run().await;
    assert!(sync.fake.completed().is_empty());
    assert_eq!(sync.waiting(), [("t2".to_string(), true)]);
}

#[tokio::test]
async fn a_change_whose_item_is_no_longer_linked_is_dropped_and_sent_to_no_one() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    sync.fakes.store.unlink_linked("acme", "t2").unwrap();
    sync.fake.read(changes("token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.completed().is_empty());
    assert!(sync.waiting().is_empty());
}

#[tokio::test]
async fn connecting_stores_the_version_of_the_text_and_an_approval_id_that_a_new_answer_replaces() {
    let sync = Sync::not_connected();

    sync.services.sync.get("acme").unwrap().connect().await.unwrap();
    let first = sync.fakes.store.extension_settings("acme").unwrap().consent.unwrap();
    sync.services.sync.get("acme").unwrap().connect().await.unwrap();
    let second = sync.fakes.store.extension_settings("acme").unwrap().consent.unwrap();

    assert_eq!((first.version, second.version), (CONSENT_VERSION, CONSENT_VERSION));
    assert_ne!(first.id, second.id);
}

fn within_five_seconds<T>(
    work: impl std::future::Future<Output = T>,
) -> tokio::time::Timeout<impl std::future::Future<Output = T>> {
    tokio::time::timeout(std::time::Duration::from_secs(5), work)
}

// The user's edits of text and due day reach the Connector, and both sides merge by field (ADR 0049).

fn day(d: u32) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::from_ymd_opt(2026, 12, d)
}

impl Sync {
    async fn edit(&self, title: &str, new_title: &str, description: &str, due: Option<chrono::NaiveDate>) {
        let id = self.id_of(title);
        self.services.tasks.edit_task(id, new_title, description, due).await.unwrap();
    }

    fn edit_rows(&self) -> Vec<PendingChange> {
        self.fakes.store.pending_changes().unwrap().into_iter().filter(|c| c.change == Change::Edit).collect()
    }

    fn item(&self, id: &str) -> pa_application::port::outbound::LinkedItem {
        self.fakes.store.linked("acme").unwrap().into_iter().find(|i| i.external_id == id).unwrap()
    }
}

fn titled(title: &str) -> TaskChange {
    TaskChange { title: Some(Was { was: "Buy milk".into(), now: title.into() }), ..TaskChange::default() }
}

#[tokio::test]
async fn a_first_read_of_everything_stores_the_agreed_values_and_replaces_nothing() {
    let sync = with_milk_and_bread().await;

    for id in ["t1", "s1", "t2"] {
        let item = sync.item(id);
        assert_eq!(
            item.agreed,
            Some(Fields { title: item.title.clone(), description: String::new(), due: None })
        );
        assert!(item.replaced.is_empty());
    }
    assert!(sync.edit_rows().is_empty());
}

#[tokio::test]
async fn an_edit_is_sent_after_the_read_with_only_the_fields_that_differ_and_their_agreed_values() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    let key = sync.edit_rows()[0].key.clone();
    sync.fake.read(changes("token-2"));
    sync.fake.change_with(Ok(Some(task("t1", "p1", "Buy oat milk"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.changed(), [("t1".to_string(), titled("Buy oat milk"), key)]);
    assert_eq!(sync.fake.asked_since().len(), 2, "the read came first");
    assert!(sync.edit_rows().is_empty());
    let item = sync.item("t1");
    assert_eq!(item.agreed.unwrap().title, "Buy oat milk");
    assert_eq!(item.title, "Buy oat milk");
    assert!(sync.fakes.store.all_tasks().unwrap().iter().all(|t| !t.link.as_ref().unwrap().pending));
}

#[tokio::test]
async fn when_the_read_fails_no_edit_is_sent_and_it_waits() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    sync.fake.fail_read("status 500");

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.changed().is_empty());
    assert_eq!(sync.edit_rows().len(), 1);
    assert!(sync.disclosed().is_empty());
}

#[tokio::test]
async fn a_title_changed_here_and_a_description_changed_at_the_connector_are_both_kept_on_both_sides() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    let at_acme = RemoteTask { description: "2 litres".into(), ..task("t1", "p1", "Buy milk") };
    sync.fake.read(TaskChanges { tasks: vec![at_acme], ..changes("token-2") });
    sync.fake.change_with(Ok(Some(RemoteTask {
        description: "2 litres".into(),
        ..task("t1", "p1", "Buy oat milk")
    })));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.changed().len(), 1);
    assert_eq!(sync.fake.changed()[0].1, titled("Buy oat milk"), "only the title is sent");
    let milk = sync.task("Buy oat milk");
    assert_eq!(milk.description, "2 litres");
    let item = sync.item("t1");
    assert_eq!(
        item.agreed,
        Some(Fields { title: "Buy oat milk".into(), description: "2 litres".into(), due: None })
    );
    assert!(item.replaced.is_empty() && sync.edit_rows().is_empty());
}

#[tokio::test]
async fn a_title_changed_on_both_sides_takes_the_connectors_and_stores_the_users_as_replaced_and_sends_nothing()
 {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Mine", "", None).await;
    sync.fake.read(TaskChanges { tasks: vec![task("t1", "p1", "Theirs")], ..changes("token-2") });

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.changed().is_empty());
    let item = sync.item("t1");
    assert_eq!(item.title, "Theirs");
    assert_eq!(item.replaced, Replaced { title: Some("Mine".into()), ..Replaced::default() });
    assert!(sync.edit_rows().is_empty());
    assert_eq!(item.agreed.unwrap().title, "Theirs");
    let listed = sync.services.tasks.all_tasks().await.unwrap();
    let shown = listed.iter().find(|t| t.title == "Theirs").unwrap();
    assert!(!shown.link.as_ref().unwrap().pending && !shown.link.as_ref().unwrap().replaced.is_empty());

    // The user changes the item again: the mark goes.
    sync.edit("Theirs", "Theirs, edited", "", None).await;
    assert!(sync.item("t1").replaced.is_empty());
}

#[tokio::test]
async fn a_title_changed_on_both_sides_to_the_same_value_replaces_nothing_and_ends_the_edit() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Same", "", None).await;
    sync.fake.read(TaskChanges { tasks: vec![task("t1", "p1", "Same")], ..changes("token-2") });

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.changed().is_empty() && sync.edit_rows().is_empty());
    assert!(sync.item("t1").replaced.is_empty());
}

#[tokio::test]
async fn an_edit_whose_send_timed_out_and_was_carried_out_is_not_sent_again_after_the_read_shows_it() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    sync.fake.read(changes("token-2"));
    sync.fake.change_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.fake.changed().len(), 1);
    assert_eq!(sync.edit_rows()[0].attempts, 1);

    sync.fake.read(TaskChanges { tasks: vec![task("t1", "p1", "Buy oat milk")], ..changes("token-3") });
    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.changed().len(), 1, "no second send");
    assert!(sync.edit_rows().is_empty());
    assert_eq!(sync.item("t1").agreed.unwrap().title, "Buy oat milk");
}

#[tokio::test]
async fn a_send_that_timed_out_is_sent_again_with_the_same_key_when_the_read_does_not_show_it() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    for point in ["token-2", "token-3"] {
        sync.fake.read(changes(point));
    }
    sync.fake.change_with(Err(ExtensionError("timed out".into())));
    sync.fake.change_with(Ok(Some(task("t1", "p1", "Buy oat milk"))));

    sync.services.sync.get("acme").unwrap().run().await;
    sync.services.sync.get("acme").unwrap().run().await;

    let keys: Vec<String> = sync.fake.changed().into_iter().map(|(_, _, key)| key).collect();
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0], keys[1]);
    assert!(sync.edit_rows().is_empty());
}

#[tokio::test]
async fn the_syncs_own_write_coming_back_in_the_next_read_changes_nothing_and_marks_nothing_replaced() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    sync.fake.read(changes("token-2"));
    sync.fake.change_with(Ok(Some(task("t1", "p1", "Buy oat milk"))));
    sync.services.sync.get("acme").unwrap().run().await;

    sync.fake.read(TaskChanges { tasks: vec![task("t1", "p1", "Buy oat milk")], ..changes("token-3") });
    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.changed().len(), 1);
    let item = sync.item("t1");
    assert_eq!((item.title.as_str(), item.replaced.is_empty()), ("Buy oat milk", true));
    assert!(sync.edit_rows().is_empty());
}

#[tokio::test]
async fn what_the_connector_made_of_the_text_is_what_both_sides_then_hold() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk ", "", None).await;
    sync.fake.read(changes("token-2"));
    sync.fake.change_with(Ok(Some(task("t1", "p1", "Buy oat milk"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.item("t1").title, "Buy oat milk");
    assert_eq!(sync.item("t1").agreed.unwrap().title, "Buy oat milk");
}

#[tokio::test]
async fn an_edit_made_while_its_send_was_under_way_survives_the_answer() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "First", "", None).await;
    let store = sync.fakes.store.clone();
    sync.fake.during_complete(move || {
        let old = store.pending_changes().unwrap().into_iter().find(|c| c.change == Change::Edit).unwrap();
        let id = store.all_tasks().unwrap().into_iter().find(|t| t.title == "First").unwrap().id;
        store.edit_task(id, "Second", "", None).unwrap();
        store.remove_change(&old.key).unwrap();
        store.add_change(&PendingChange { key: "newer".into(), ..old }).unwrap();
    });
    sync.fake.read(changes("token-2"));
    sync.fake.change_with(Ok(Some(task("t1", "p1", "First"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.item("t1").title, "Second");
    assert_eq!(sync.item("t1").agreed.unwrap().title, "First");
    let rows = sync.edit_rows();
    assert_eq!(rows.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["newer"]);
}

#[tokio::test]
async fn an_edit_back_to_the_old_value_made_while_its_send_was_under_way_is_stored_again() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "First", "", None).await;
    let store = sync.fakes.store.clone();
    sync.fake.during_complete(move || {
        // What `edit_task` does for a user who types the old title back: the waiting change is removed.
        let old = store.pending_changes().unwrap().into_iter().find(|c| c.change == Change::Edit).unwrap();
        let id = store.all_tasks().unwrap().into_iter().find(|t| t.title == "First").unwrap().id;
        store.edit_task(id, "Buy milk", "", None).unwrap();
        store.remove_change(&old.key).unwrap();
    });
    sync.fake.read(changes("token-2"));
    sync.fake.change_with(Ok(Some(task("t1", "p1", "First"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.item("t1").title, "Buy milk");
    assert_eq!(sync.edit_rows().len(), 1, "Acme holds First, so the old title is still to be sent");
}

#[tokio::test]
async fn the_disclosure_of_an_edit_is_written_before_the_call_names_change_and_holds_only_the_fields_sent() {
    let sync = with_milk_and_bread().await;
    let approval = sync.fakes.store.extension_settings("acme").unwrap().consent.unwrap().id;
    sync.edit("Buy milk", "Buy oat milk", "", day(3)).await;
    let key = sync.edit_rows()[0].key.clone();
    sync.fake.read(changes("token-2"));
    // The call fails, and the Disclosure is there all the same.
    sync.fake.change_with(Err(ExtensionError("timed out".into())));

    sync.services.sync.get("acme").unwrap().run().await;

    let disclosed = sync.disclosed();
    assert_eq!(disclosed.len(), 1);
    let d = &disclosed[0];
    assert_eq!(
        (d.tool.as_str(), d.session_id.is_none(), d.reply_id.is_none(), d.approval_id),
        ("change", true, true, approval)
    );
    assert_eq!((d.connector.as_str(), d.choice), ("acme", ApprovalChoice::Always));
    let arguments: serde_json::Value = serde_json::from_str(&d.arguments).unwrap();
    assert_eq!(
        arguments,
        serde_json::json!({ "id": "t1", "key": key, "title": "Buy oat milk", "due": "2026-12-03" })
    );
}

#[tokio::test]
async fn an_edit_and_a_delete_at_the_connector_keep_the_task_here_without_its_link() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    sync.fake.read(removing("token-2", vec![("t1".into(), Removal::Deleted)]));

    sync.services.sync.get("acme").unwrap().run().await;

    let kept = sync.task("Buy oat milk");
    assert!(kept.link.is_none());
    assert!(sync.edit_rows().is_empty() && sync.fake.changed().is_empty());
}

#[tokio::test]
async fn a_send_that_says_the_task_is_gone_keeps_the_task_here_without_its_link() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    sync.fake.read(changes("token-2"));
    sync.fake.change_with(Ok(None));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.task("Buy oat milk").link.is_none());
    assert!(sync.edit_rows().is_empty());
}

#[tokio::test]
async fn an_edit_the_connector_refuses_three_times_is_left_unsent_and_the_item_then_takes_the_connectors_values()
 {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    for n in 0..4 {
        sync.fake.read(changes(&format!("token-{n}")));
        sync.fake.change_with(Err(ExtensionError("command refused".into())));
    }

    for _ in 0..3 {
        sync.services.sync.get("acme").unwrap().run().await;
    }
    assert_eq!(sync.fake.changed().len(), 3);
    assert!(sync.edit_rows()[0].stopped());
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.fake.changed().len(), 3, "not sent a fourth time");

    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk")],
        "token-9",
    ));
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.item("t1").title, "Buy milk");
    assert!(sync.edit_rows().is_empty());
    assert_eq!(sync.fake.changed().len(), 3);
}

#[tokio::test]
async fn under_the_answer_to_an_older_text_nothing_is_sent_until_the_user_confirms_and_then_both_kinds_go() {
    let sync = with_milk_and_bread().await;
    let old = Consent { id: ApprovalId::mint(), version: 1 };
    let settings =
        ExtensionSettings { consent: Some(old), ..sync.fakes.store.extension_settings("acme").unwrap() };
    sync.fakes.store.save_extension_settings("acme", &settings).unwrap();
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    sync.fake.read(changes("token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.completed().is_empty() && sync.fake.changed().is_empty());
    assert!(sync.disclosed().is_empty());
    assert_eq!(sync.fakes.store.pending_changes().unwrap().len(), 2);

    sync.services.sync.get("acme").unwrap().connect().await.unwrap();
    sync.fake.read(changes("token-3"));
    sync.fake.complete_with(Ok(Some(done_at_acme("t2", "Buy bread"))));
    sync.fake.change_with(Ok(Some(task("t1", "p1", "Buy oat milk"))));
    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!((sync.fake.completed().len(), sync.fake.changed().len()), (1, 1));
}

#[tokio::test]
async fn an_edit_whose_item_is_no_longer_in_a_kept_project_is_dropped_and_sends_nothing() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    let settings = ExtensionSettings {
        kept: Kept::Some(vec!["p2".into()]),
        ..sync.fakes.store.extension_settings("acme").unwrap()
    };
    sync.fakes.store.save_extension_settings("acme", &settings).unwrap();
    sync.fake.read(changes("token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.changed().is_empty() && sync.disclosed().is_empty());
    assert!(sync.edit_rows().is_empty());
}

#[tokio::test]
async fn a_model_edit_in_a_kept_project_is_never_sent() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    let row = sync.edit_rows().remove(0);
    sync.fakes.store.remove_change(&row.key).unwrap();
    sync.fakes.store.add_change(&PendingChange { author: Author::Model, ..row }).unwrap();
    sync.fake.read(changes("token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.changed().is_empty() && sync.disclosed().is_empty());
}

#[tokio::test]
async fn disconnecting_removes_the_waiting_edits_with_the_completions() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();

    sync.services.sync.get("acme").unwrap().disconnect().await.unwrap();

    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
}

// The due day.

#[tokio::test]
async fn a_due_day_changed_here_is_sent_and_one_changed_on_both_sides_takes_the_connectors() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy milk", "", day(3)).await;
    sync.edit("Buy bread", "Buy bread", "", day(4)).await;
    sync.fake.read(TaskChanges {
        tasks: vec![RemoteTask { due: day(9), ..task("t2", "p1", "Buy bread") }],
        ..changes("token-2")
    });
    sync.fake.change_with(Ok(Some(RemoteTask { due: day(3), ..task("t1", "p1", "Buy milk") })));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent = sync.fake.changed();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, "t1");
    assert_eq!(sent[0].1, TaskChange { due: Some(Was { was: None, now: day(3) }), ..TaskChange::default() });
    assert_eq!(sync.item("t1").due, day(3));
    let bread = sync.item("t2");
    assert_eq!(bread.due, day(9));
    assert_eq!(bread.replaced, Replaced { due: Some(day(4)), ..Replaced::default() });
    assert!(sync.edit_rows().is_empty());
}

#[tokio::test]
async fn clearing_a_due_day_here_is_sent_as_a_change_to_no_day() {
    let sync = Sync::new();
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![RemoteTask { due: day(2), ..task("t1", "p1", "Buy milk") }],
        "token-1",
    ));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.edit("Buy milk", "Buy milk", "", None).await;
    sync.fake.read(changes("token-2"));
    sync.fake.change_with(Ok(Some(task("t1", "p1", "Buy milk"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(
        sync.fake.changed()[0].1,
        TaskChange { due: Some(Was { was: day(2), now: None }), ..TaskChange::default() }
    );
    assert_eq!(sync.item("t1").due, None);
}

#[tokio::test]
async fn no_due_day_is_sent_for_a_task_that_became_repeating_at_the_connector_since() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", day(5)).await;
    let repeating = RemoteTask { repeats: Some("every day".into()), ..task("t1", "p1", "Buy milk") };
    sync.fake.read(TaskChanges { tasks: vec![repeating], ..changes("token-2") });
    let answer = RemoteTask { repeats: Some("every day".into()), ..task("t1", "p1", "Buy oat milk") };
    sync.fake.change_with(Ok(Some(answer)));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent = sync.fake.changed();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, titled("Buy oat milk"), "the title only");
    let item = sync.item("t1");
    assert_eq!((item.due, item.repeats.as_deref()), (None, Some("every day")));
    assert_eq!(item.replaced, Replaced { due: Some(day(5)), ..Replaced::default() });
}

// Review fixes of the edit send: what a stopped change, a refusal and a lost answer leave, and what waits.

#[tokio::test]
async fn a_stopped_completion_does_not_hold_back_a_newer_edit_of_the_same_item() {
    let sync = with_milk_and_bread().await;
    failing_sends(&sync, 3).await;
    sync.edit("Buy bread", "Buy rye bread", "", None).await;
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk"), task("t2", "p1", "Buy bread")],
        "token-5",
    ));
    sync.fake.change_with(Ok(Some(task("t2", "p1", "Buy rye bread"))));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent = sync.fake.changed();
    assert_eq!(sent.len(), 1, "the edit is sent");
    assert_eq!(sent[0].1.title, Some(Was { was: "Buy bread".into(), now: "Buy rye bread".into() }));
    assert_eq!(sync.item("t2").title, "Buy rye bread");
    assert!(sync.item("t2").replaced.is_empty());
    assert!(!sync.task("Buy rye bread").done, "the stopped completion is gone and the item follows Acme");
}

#[tokio::test]
async fn an_edit_that_stopped_names_the_users_text_as_replaced_when_the_item_takes_the_connectors() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "with a note", day(5)).await;
    for n in 0..3 {
        sync.fake.read(changes(&format!("token-{n}")));
        sync.fake.change_with(Err(ExtensionError("command refused".into())));
        sync.services.sync.get("acme").unwrap().run().await;
    }

    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk")],
        "token-9",
    ));
    sync.services.sync.get("acme").unwrap().run().await;

    let item = sync.item("t1");
    assert_eq!((item.title.as_str(), item.description.as_str(), item.due), ("Buy milk", "", None));
    assert_eq!(
        item.replaced,
        Replaced {
            title: Some("Buy oat milk".into()),
            description: Some("with a note".into()),
            due: Some(day(5))
        }
    );
    assert!(sync.edit_rows().is_empty());
}

#[tokio::test]
async fn a_due_day_the_connector_refuses_for_good_is_replaced_at_once_and_the_other_fields_stay_sent() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", day(5)).await;
    sync.fake.read(changes("token-2"));
    // The Extension wrote the title and left the due day out: its answer still has no due day.
    sync.fake.change_with(Ok(Some(task("t1", "p1", "Buy oat milk"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.changed().len(), 1, "refused once, not tried three times");
    let item = sync.item("t1");
    assert_eq!((item.title.as_str(), item.due), ("Buy oat milk", None));
    assert_eq!(item.replaced, Replaced { due: Some(day(5)), ..Replaced::default() });
    assert!(sync.edit_rows().is_empty());
    sync.fake.read(changes("token-3"));
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.fake.changed().len(), 1, "nothing more is sent");
}

#[tokio::test]
async fn the_syncs_own_write_whose_answer_was_lost_is_not_a_conflict_with_the_next_edit() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    sync.fake.read(changes("token-2"));
    sync.fake.change_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.edit("Buy oat milk", "Buy soy milk", "", None).await;
    // The first write did reach Acme: the read delivers it.
    sync.fake.read(TaskChanges { tasks: vec![task("t1", "p1", "Buy oat milk")], ..changes("token-3") });
    sync.fake.change_with(Ok(Some(task("t1", "p1", "Buy soy milk"))));

    sync.services.sync.get("acme").unwrap().run().await;

    let item = sync.item("t1");
    assert_eq!(item.title, "Buy soy milk");
    assert!(item.replaced.is_empty(), "no conflict note");
    let sent = sync.fake.changed();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1].1.title, Some(Was { was: "Buy oat milk".into(), now: "Buy soy milk".into() }));
    assert!(sync.edit_rows().is_empty());
}

#[tokio::test]
async fn an_edit_of_a_sub_task_that_the_read_skipped_waits_for_the_next_sync() {
    let sync = Sync::new();
    sync.fake.read(everything(vec![project("p1", "Holiday")], vec![task("t-b", "p1", "Unsure")], "token-1"));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.edit("Unsure", "Sure", "", None).await;
    sync.fake.answer_task("t-down", Err(ExtensionError("status 500".into())));
    sync.fake.read(TaskChanges { tasks: vec![under("t-b", "t-down", "Unsure")], ..changes("token-2") });

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.changed().is_empty(), "not sent while its changes at Acme are not merged");
    assert_eq!(sync.edit_rows().len(), 1);
    // The parent can be read at the next Sync: the same read comes again, is merged, and the edit goes.
    sync.fake.answer_task("t-down", Ok(Some(task("t-down", "p1", "Parent"))));
    sync.fake.read(TaskChanges { tasks: vec![under("t-b", "t-down", "Unsure")], ..changes("token-3") });
    sync.fake.change_with(Ok(Some(under("t-b", "t-down", "Sure"))));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent = sync.fake.changed();
    assert_eq!(sent.len(), 1, "sent at the next Sync");
    assert_eq!((sent[0].0.as_str(), sent[0].1.title.as_ref().unwrap().now.as_str()), ("t-b", "Sure"));
    assert!(sync.edit_rows().is_empty());
}

#[tokio::test]
async fn saving_a_title_with_the_values_the_form_opened_with_keeps_what_a_sync_changed_meanwhile() {
    let sync = with_milk_and_bread().await;
    let milk = sync.id_of("Buy milk");
    let opened = Fields { title: "Buy milk".into(), description: String::new(), due: None };
    // While the form is open a Sync brings in a new description.
    sync.fake.read(TaskChanges {
        tasks: vec![RemoteTask { description: "organic".into(), ..task("t1", "p1", "Buy milk") }],
        ..changes("token-2")
    });
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.item("t1").description, "organic");

    sync.services.tasks.edit_task_with_base(milk, "Buy oat milk", "", None, Some(&opened)).await.unwrap();

    assert_eq!(sync.item("t1").description, "organic", "the old description is not written back");
    sync.fake.read(changes("token-3"));
    sync.fake.change_with(Ok(Some(RemoteTask {
        description: "organic".into(),
        ..task("t1", "p1", "Buy oat milk")
    })));
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.fake.changed().len(), 1);
    assert_eq!(sync.fake.changed()[0].1, titled("Buy oat milk"), "only the title is sent");
}

#[tokio::test]
async fn a_change_made_while_not_connected_changes_the_item_and_is_not_sent_after_a_connect() {
    let sync = with_milk_and_bread().await;
    sync.services.sync.get("acme").unwrap().disconnect().await.unwrap();
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty(), "nothing is stored to send");
    assert!(sync.task("Buy bread").done && sync.task("Buy oat milk").link.is_some());

    sync.services.sync.get("acme").unwrap().connect().await.unwrap();
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk"), task("t2", "p1", "Buy bread")],
        "token-2",
    ));
    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.completed().is_empty() && sync.fake.changed().is_empty());
    assert!(!sync.task("Buy bread").done, "Acme's state is back");
    assert_eq!(sync.item("t1").title, "Buy milk");
    assert!(sync.item("t1").replaced.is_empty());
}

// ---- Create (ADR 0049): a Task or Subtask the user adds in a kept Project gets a counterpart.

impl Sync {
    fn project_id(&self) -> pa_domain::model::ProjectId {
        self.fakes.store.projects().unwrap()[0].id
    }

    /// The user adds a Task to the linked Project "Shopping".
    async fn add_task(&self, title: &str) -> pa_domain::tasks::Task {
        match self.services.tasks.create_task(Some(self.project_id()), title, "", None).await.unwrap() {
            pa_application::port::inbound::TaskCreation::Created(task) => task,
            other => panic!("{other:?}"),
        }
    }

    async fn add_subtask(&self, task: pa_domain::model::TaskId, title: &str) -> pa_domain::tasks::Subtask {
        match self.services.tasks.create_subtask(task, title, "", None).await.unwrap() {
            pa_application::port::inbound::SubtaskCreation::Created(subtask) => *subtask,
            other => panic!("{other:?}"),
        }
    }

    fn rows(&self, kind: Change) -> Vec<PendingChange> {
        self.fakes.store.pending_changes().unwrap().into_iter().filter(|c| c.change == kind).collect()
    }

    fn visible_titles(&self) -> Vec<String> {
        futures_lite_block(self.services.tasks.all_tasks()).into_iter().map(|t| t.title).collect()
    }

    fn linked_count(&self, id: &str) -> usize {
        self.fakes.store.linked("acme").unwrap().iter().filter(|i| i.external_id == id).count()
    }
}

fn futures_lite_block<T>(
    future: impl std::future::Future<Output = Result<T, pa_application::port::outbound::StoreError>>,
) -> T {
    tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(future)).unwrap()
}

fn new_task(project: &str, title: &str) -> pa_domain::tasks::NewTask {
    pa_domain::tasks::NewTask {
        project_id: project.into(),
        parent: None,
        title: title.into(),
        description: String::new(),
        due: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_create_is_sent_after_the_read_with_the_project_and_no_rank_and_the_task_is_linked_when_answered() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    let key = sync.rows(Change::Create)[0].key.clone();
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Ok(Some(task("n1", "p1", "Eggs"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.created(), [(new_task("p1", "Eggs"), key)]);
    assert_eq!(sync.fake.asked_since().len(), 2, "the read came first");
    assert!(sync.rows(Change::Create).is_empty());
    let item = sync.item("n1");
    assert_eq!(item.local_id, eggs.id.to_string());
    assert_eq!(item.agreed, Some(Fields { title: "Eggs".into(), description: String::new(), due: None }));
    let listed = sync.fakes.store.all_tasks().unwrap();
    let linked = listed.iter().find(|t| t.id == eggs.id).unwrap();
    assert_eq!(linked.link.as_ref().unwrap().external_id, "n1");
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread", "Eggs"], "its Rank did not change");
    assert!(sync.rows(Change::Edit).is_empty() && sync.rows(Change::Done(true)).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_disclosure_of_a_create_is_written_before_the_call_names_create_and_holds_what_is_sent() {
    let sync = with_milk_and_bread().await;
    sync.add_task("Eggs").await;
    let key = sync.rows(Change::Create)[0].key.clone();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (store, at_call) = (sync.fakes.store.clone(), seen.clone());
    sync.fake.during_complete(move || {
        *at_call.lock().unwrap() = DisclosureStore::all(&*store).unwrap();
    });
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Ok(Some(task("n1", "p1", "Eggs"))));

    sync.services.sync.get("acme").unwrap().run().await;

    let before_the_call = seen.lock().unwrap().clone();
    assert_eq!(before_the_call.len(), 1);
    let disclosure = &before_the_call[0];
    assert_eq!((disclosure.tool.as_str(), disclosure.connector.as_str()), ("create", "acme"));
    assert!(disclosure.session_id.is_none() && disclosure.reply_id.is_none());
    let arguments: serde_json::Value = serde_json::from_str(&disclosure.arguments).unwrap();
    assert_eq!(
        arguments,
        serde_json::json!({ "key": key, "project_id": "p1", "title": "Eggs", "description": "" })
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_create_whose_answer_was_lost_is_sent_again_with_the_same_key_and_linked_once() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    let key = sync.rows(Change::Create)[0].key.clone();
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Err(ExtensionError("timed out".into())));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.rows(Change::Create).len(), 1);
    assert_eq!(sync.rows(Change::Create)[0].attempts, 1);
    assert!(sync.fakes.store.all_tasks().unwrap().iter().all(|t| t.id != eggs.id || t.link.is_none()));
    sync.fake.read(changes("token-3"));
    sync.fake.create_with(Ok(Some(task("n1", "p1", "Eggs"))));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent = sync.fake.created();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].1, key);
    assert_eq!(sent[1].1, key, "the same key: the connector makes one task");
    assert_eq!(sync.linked_count("n1"), 1);
    assert_eq!(sync.titles().iter().filter(|t| *t == "Eggs").count(), 1);
    assert!(sync.rows(Change::Create).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_that_delivers_the_new_task_before_the_link_is_written_makes_one_item_that_keeps_the_rank() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    // The create was carried out although its answer was lost: the read now brings the task in as a new one.
    sync.fake.read(TaskChanges { tasks: vec![task("n1", "p1", "Eggs")], ..changes("token-3") });
    sync.fake.create_with(Ok(Some(task("n1", "p1", "Eggs"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["Buy milk", "Buy bread", "Eggs"]);
    assert_eq!(sync.linked_count("n1"), 1);
    assert_eq!(sync.item("n1").local_id, eggs.id.to_string(), "the original stays, the copy goes");
    assert!(sync.rows(Change::Create).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_that_delivers_the_new_task_after_the_link_is_written_changes_nothing() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Ok(Some(task("n1", "p1", "Eggs"))));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(TaskChanges { tasks: vec![task("n1", "p1", "Eggs")], ..changes("token-3") });

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["Buy milk", "Buy bread", "Eggs"]);
    assert_eq!(sync.item("n1").local_id, eggs.id.to_string());
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
    assert_eq!(sync.fake.created().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_edited_while_its_create_waits_is_created_with_the_latest_values() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.services.tasks.edit_task(eggs.id, "Free range eggs", "a dozen", None).await.unwrap();
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Ok(Some(RemoteTask {
        description: "a dozen".into(),
        ..task("n1", "p1", "Free range eggs")
    })));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent = sync.fake.created();
    assert_eq!((sent[0].0.title.as_str(), sent[0].0.description.as_str()), ("Free range eggs", "a dozen"));
    assert!(sync.rows(Change::Edit).is_empty(), "nothing is left to send");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_edited_while_its_create_was_under_way_gets_an_edit_after_the_link() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    let store = sync.fakes.store.clone();
    let id = eggs.id;
    sync.fake.during_complete(move || {
        // The user edits while the create is under way.
        store.edit_task(id, "Eggs, free range", "", None).unwrap();
    });
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Ok(Some(task("n1", "p1", "Eggs"))));
    sync.fake.change_with(Ok(Some(task("n1", "p1", "Eggs, free range"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.created()[0].0.title, "Eggs");
    let changed = sync.fake.changed();
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].0, "n1");
    assert_eq!(changed[0].1.title.as_ref().unwrap().now, "Eggs, free range");
    assert_eq!(sync.item("n1").agreed.unwrap().title, "Eggs, free range");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_completed_while_its_create_waits_gets_a_completion_after_the_link() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.services.tasks.set_task_done(eggs.id, true).await.unwrap();
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Ok(Some(task("n1", "p1", "Eggs"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.rows(Change::Done(true)).len(), 1);
    assert_eq!(sync.rows(Change::Done(true))[0].external_id, "n1");
    assert!(sync.fake.completed().is_empty(), "completions go before the read: the next Sync sends it");
    sync.fake.complete_with(Ok(Some(done_at_acme("n1", "Eggs"))));
    sync.fake.read(changes("token-3"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(
        sync.fake.completed().iter().map(|(id, done, _)| (id.as_str(), *done)).collect::<Vec<_>>(),
        [("n1", true)]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_deleted_before_its_create_is_sent_sends_nothing() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.services.tasks.delete_task(eggs.id).await.unwrap();
    sync.fake.read(changes("token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.created().is_empty() && sync.fake.deleted().is_empty());
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_deleted_while_its_create_may_have_been_sent_is_deleted_at_the_connector_once_linked() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.services.tasks.delete_task(eggs.id).await.unwrap();
    assert!(!sync.visible_titles().contains(&"Eggs".to_string()), "hidden");
    sync.fake.read(changes("token-3"));
    sync.fake.create_with(Ok(Some(task("n1", "p1", "Eggs"))));
    sync.fake.answer_task("n1", Ok(Some(task("n1", "p1", "Eggs"))));
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.created().len(), 2);
    assert_eq!(sync.fake.deleted().iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["n1"]);
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"], "gone here too");
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_create_that_never_succeeded_for_a_task_the_user_deleted_meanwhile_deletes_it_here_and_sends_nothing_more()
 {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.services.tasks.delete_task(eggs.id).await.unwrap();
    sync.fake.read(changes("token-3"));
    sync.fake.create_with(Ok(None));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty());
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_deleted_while_its_create_fails_again_stays_hidden_and_is_deleted_at_the_connector_once_linked()
 {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.services.tasks.delete_task(eggs.id).await.unwrap();
    sync.fake.read(changes("token-3"));
    sync.fake.create_with(Err(ExtensionError("timed out".into())));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.rows(Change::Delete).len(), 1, "the delete is kept while the create is");
    assert_eq!(sync.rows(Change::Create).len(), 1);
    assert!(!sync.visible_titles().contains(&"Eggs".to_string()), "nothing is shown again");
    sync.fake.read(changes("token-4"));
    sync.fake.create_with(Ok(Some(task("n1", "p1", "Eggs"))));
    sync.fake.answer_task("n1", Ok(Some(task("n1", "p1", "Eggs"))));
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.deleted().iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["n1"]);
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"], "gone here too");
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_deleted_while_its_create_waits_is_removed_here_when_the_create_is_dropped_and_nothing_is_sent()
 {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.services.tasks.delete_task(eggs.id).await.unwrap();
    assert!(!sync.visible_titles().contains(&"Eggs".to_string()), "hidden from the delete on");
    sync.services.sync.get("acme").unwrap().save(Kept::Some(vec![]), 5, Some(Unkept::Keep)).await.unwrap();
    sync.fake.read(changes("token-3"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.created().len(), 1, "no second try");
    assert!(sync.fake.deleted().is_empty());
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"], "removed here as the user asked");
    assert!(!sync.visible_titles().contains(&"Eggs".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_deleted_while_its_create_is_stored_is_removed_here_when_the_user_disconnects() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.services.tasks.delete_task(eggs.id).await.unwrap();
    assert!(!sync.visible_titles().contains(&"Eggs".to_string()), "hidden from the delete on");

    sync.services.sync.get("acme").unwrap().disconnect().await.unwrap();

    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
    assert!(sync.fake.deleted().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_subtask_waits_until_its_task_has_an_id_and_names_it_as_parent() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.add_subtask(eggs.id, "A dozen").await;
    let soy = sync.add_subtask(sync.id_of("Buy milk"), "Soy").await;
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Ok(Some(task("n1", "p1", "Eggs"))));
    sync.fake.create_with(Ok(Some(under("n2", "n1", "A dozen"))));
    sync.fake.create_with(Ok(Some(under("s9", "t1", "Soy"))));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent: Vec<(Option<String>, String)> =
        sync.fake.created().into_iter().map(|(n, _)| (n.parent, n.title)).collect();
    assert_eq!(
        sent,
        [(None, "Eggs".into()), (Some("n1".into()), "A dozen".into()), (Some("t1".into()), "Soy".into()),],
        "the Task is created before its Subtask, which names the id it got"
    );
    assert!(sync.rows(Change::Create).is_empty());
    assert_eq!(sync.item("s9").local_id, soy.id.to_string());
    assert_eq!(sync.linked_count("n2"), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_subtask_is_not_created_while_its_task_has_no_id() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.add_subtask(eggs.id, "A dozen").await;
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Err(ExtensionError("status 500".into())));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.created().len(), 1, "only the Task was tried");
    assert_eq!(sync.rows(Change::Create).len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_create_for_a_project_that_is_no_longer_kept_is_dropped_and_the_task_stays() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.services.sync.get("acme").unwrap().save(Kept::Some(vec![]), 5, Some(Unkept::Keep)).await.unwrap();
    sync.fake.read(changes("token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.created().is_empty());
    assert!(sync.rows(Change::Create).is_empty());
    let kept = sync.fakes.store.all_tasks().unwrap().into_iter().find(|t| t.id == eggs.id).unwrap();
    assert!(kept.link.is_none());
    assert!(!sync.visible_titles().is_empty() && sync.visible_titles().contains(&"Eggs".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_create_for_a_project_that_was_archived_waits() {
    let sync = with_milk_and_bread().await;
    sync.add_task("Eggs").await;
    sync.fake.read(TaskChanges {
        projects: vec![RemoteProject { archived: true, ..project("p1", "Shopping") }],
        ..changes("token-2")
    });

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.created().is_empty());
    assert_eq!(sync.rows(Change::Create).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_create_the_connector_cannot_place_ends_and_the_task_stays_here_not_waiting() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Ok(None));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.rows(Change::Create).is_empty());
    let kept =
        futures_lite_block(sync.services.tasks.all_tasks()).into_iter().find(|t| t.id == eggs.id).unwrap();
    assert!(kept.link.is_none() && kept.unsent.is_none() && !kept.waiting());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_create_that_fails_three_times_stops_and_the_task_still_shows_as_not_sent() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    for n in 2..=5 {
        sync.fake.read(changes(&format!("token-{n}")));
        sync.fake.create_with(Err(ExtensionError("status 500".into())));
        sync.services.sync.get("acme").unwrap().run().await;
    }

    assert_eq!(sync.fake.created().len(), 3, "the fourth Sync sends nothing");
    let shown =
        futures_lite_block(sync.services.tasks.all_tasks()).into_iter().find(|t| t.id == eggs.id).unwrap();
    assert!(shown.unsent.is_some());
    let view = sync.services.sync.get("acme").unwrap().view().await.unwrap();
    assert_eq!(view.status.problem.as_deref(), Some("A change could not be sent to Acme."));
    assert_eq!(
        sync.fake.asked_since().len(),
        5,
        "the stopped create does not turn every read into a read of everything"
    );
    assert_eq!(sync.fake.asked_since()[4], Some("token-4".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_moved_into_a_linked_project_by_the_user_is_never_created_there() {
    let sync = with_milk_and_bread().await;
    let own = match sync.services.tasks.create_task(None, "Mine", "", None).await.unwrap() {
        pa_application::port::inbound::TaskCreation::Created(task) => task,
        other => panic!("{other:?}"),
    };
    sync.services.tasks.assign_task(own.id, Some(sync.project_id())).await.unwrap();
    sync.fake.read(changes("token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
    assert!(sync.fake.created().is_empty());
    let shown =
        futures_lite_block(sync.services.tasks.all_tasks()).into_iter().find(|t| t.id == own.id).unwrap();
    assert!(shown.unsent.is_none() && shown.link.is_none(), "the client says 'only here' for it");
}

#[tokio::test(flavor = "multi_thread")]
async fn under_an_older_answer_to_the_dialog_no_create_or_delete_is_sent_until_the_user_confirms() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    let stale = ExtensionSettings {
        consent: Some(Consent { id: ApprovalId::mint(), version: CONSENT_VERSION - 1 }),
        ..sync.fakes.store.extension_settings("acme").unwrap()
    };
    sync.fakes.store.save_extension_settings("acme", &stale).unwrap();
    sync.fake.read(changes("token-2"));
    sync.fake.answer_task("t2", Ok(Some(task("t2", "p1", "Buy bread"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.created().is_empty() && sync.fake.deleted().is_empty());
    assert!(sync.disclosed().is_empty());
    assert_eq!(sync.rows(Change::Create).len(), 1);
    assert_eq!(sync.rows(Change::Delete).len(), 1);
    assert!(!sync.visible_titles().contains(&"Buy bread".to_string()), "still hidden");
    assert!(sync.visible_titles().contains(&eggs.title));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_create_or_delete_a_model_made_is_never_sent() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    let create = sync.rows(Change::Create)[0].clone();
    sync.fakes.store.remove_change(&create.key).unwrap();
    sync.fakes.store.add_change(&PendingChange { author: Author::Model, ..create }).unwrap();
    sync.fakes
        .store
        .add_change(&PendingChange {
            external_id: "t2".into(),
            change: Change::Delete,
            key: "model-delete".into(),
            author: Author::Model,
            ..sync.rows(Change::Create)[0].clone()
        })
        .unwrap();
    sync.fake.read(changes("token-2"));
    sync.fake.answer_task("t2", Ok(Some(task("t2", "p1", "Buy bread"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.created().is_empty() && sync.fake.deleted().is_empty());
    assert!(sync.disclosed().is_empty());
    let _ = eggs;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_disconnect_removes_the_creates_and_the_deletes_and_a_hidden_task_shows_again() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    assert!(!sync.visible_titles().contains(&"Buy bread".to_string()));

    sync.services.sync.get("acme").unwrap().disconnect().await.unwrap();

    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
    let shown = futures_lite_block(sync.services.tasks.all_tasks());
    assert!(shown.iter().any(|t| t.title == "Buy bread"), "it comes back visible");
    let kept = shown.iter().find(|t| t.id == eggs.id).unwrap();
    assert!(kept.unsent.is_none() && kept.link.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edited_task_deleted_at_the_connector_is_created_again_with_the_values_here() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy bread", "Buy rye bread", "", None).await;
    let bread = sync.id_of("Buy rye bread");
    sync.fake.read(removing("token-2", vec![("t2".into(), Removal::Deleted)]));
    sync.fake.create_with(Ok(Some(task("n7", "p1", "Buy rye bread"))));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent = sync.fake.created();
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].0.title.as_str(), sent[0].0.project_id.as_str()), ("Buy rye bread", "p1"));
    assert_eq!(sync.titles(), ["Buy milk", "Buy rye bread"]);
    assert_eq!(sync.item("n7").local_id, bread.to_string(), "linked to the new id, in its place");
    assert_eq!(sync.linked_count("t2"), 0);
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edit_answered_with_gone_creates_the_task_again() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    sync.fake.read(changes("token-2"));
    sync.fake.change_with(Ok(None));
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.linked_count("t1"), 0, "kept here, without its link");
    // The Task and its open Subtask Oat.
    assert_eq!(sync.rows(Change::Create).len(), 2);
    sync.fake.read(changes("token-3"));
    sync.fake.create_with(Ok(Some(task("n8", "p1", "Buy oat milk"))));
    sync.fake.create_with(Ok(Some(under("n9", "n8", "Oat"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.created().len(), 2);
    assert_eq!(sync.fake.created()[0].0.title, "Buy oat milk");
    assert_eq!(sync.linked_count("t1"), 0);
    assert_eq!(sync.linked_count("n8"), 1);
}

// ---- Delete (ADR 0049, decision D6)

fn unchanged_bread() -> Result<Option<RemoteTask>, ExtensionError> {
    Ok(Some(task("t2", "p1", "Buy bread")))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_is_sent_after_the_task_was_read_and_found_unchanged_and_then_deleted_here() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    let key = sync.rows(Change::Delete)[0].key.clone();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (store, at_call) = (sync.fakes.store.clone(), seen.clone());
    sync.fake.during_complete(move || {
        *at_call.lock().unwrap() = DisclosureStore::all(&*store).unwrap();
    });
    sync.fake.read(changes("token-2"));
    sync.fake.answer_task("t2", unchanged_bread());
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.asked_since().len(), 2);
    assert_eq!(sync.fake.asked_ids(), ["t2"], "read again just before");
    assert_eq!(sync.fake.deleted(), [("t2".to_string(), key.clone())]);
    assert_eq!(sync.titles(), ["Buy milk"]);
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
    let before = seen.lock().unwrap().clone();
    assert_eq!(before.len(), 1, "the Disclosure is written before the call");
    assert_eq!((before[0].tool.as_str(), before[0].session_id.is_none()), ("delete", true));
    let mut arguments: serde_json::Value = serde_json::from_str(&before[0].arguments).unwrap();
    let described = arguments.as_object_mut().unwrap().remove("described");
    assert_eq!(arguments, serde_json::json!({ "id": "t2", "key": key }), "what is sent is exact");
    assert_eq!(described, Some(serde_json::json!({ "title": "Buy bread", "subtasks": 0 })));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_disclosure_of_a_delete_describes_what_went_with_it_apart_from_what_was_sent() {
    let sync = nested_milk().await;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0);
    sync.services.tasks.delete_subtask(oat.id).await.unwrap();
    sync.fake.read(changes("token-2"));
    sync.fake.answer_task("s1", Ok(Some(under("s1", "t1", "Oat"))));
    sync.fake.delete_with(Ok(()));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.services.tasks.delete_task(sync.id_of("Buy milk")).await.unwrap();
    sync.fake.read(changes("token-3"));
    sync.fake.answer_task("t1", Ok(Some(task("t1", "p1", "Buy milk"))));
    sync.fake.delete_with(Ok(()));
    sync.services.sync.get("acme").unwrap().run().await;

    let mut described: Vec<serde_json::Value> = sync
        .disclosed()
        .iter()
        .map(|d| serde_json::from_str::<serde_json::Value>(&d.arguments).unwrap()["described"].clone())
        .collect();
    described.sort_by_key(|d| d["title"].to_string());
    let mut sent: Vec<String> = sync.fake.deleted().into_iter().map(|(id, _)| id).collect();
    sent.sort();
    assert_eq!(sent, ["s1", "t1"], "both deletes were sent");

    assert_eq!(
        described,
        [
            serde_json::json!({ "title": "Buy milk", "subtasks": 0 }),
            serde_json::json!({ "title": "Oat", "subtasks": 1 }),
        ],
        "a Subtask lists the ones below it; Barista went with Oat, so Buy milk has none left"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn deleting_a_linked_task_deletes_its_subtasks_here_as_the_connector_does() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.delete_task(sync.id_of("Buy milk")).await.unwrap();
    sync.fake.read(changes("token-2"));
    sync.fake.answer_task("t1", Ok(Some(task("t1", "p1", "Buy milk"))));
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.deleted().len(), 1);
    assert_eq!(sync.titles(), ["Buy bread"]);
    assert!(sync.fakes.store.all_subtasks().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_here_and_a_field_changed_at_the_connector_in_the_same_read_keep_the_task_and_send_no_delete()
 {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    sync.fake.read(TaskChanges { tasks: vec![task("t2", "p1", "Buy rye bread")], ..changes("token-2") });
    sync.fake.answer_task("t2", Ok(Some(task("t2", "p1", "Buy rye bread"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty());
    assert!(sync.rows(Change::Delete).is_empty());
    let shown = futures_lite_block(sync.services.tasks.all_tasks());
    let back = shown.iter().find(|t| t.title == "Buy rye bread").expect("back, with the connector's title");
    let link = back.link.as_ref().unwrap();
    assert_eq!(link.notice, Some(pa_domain::tasks::Notice::ChangedAtConnector));
    assert!(!link.deleting && !link.pending);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_here_and_a_change_found_by_reading_the_one_task_keep_the_task_and_send_no_delete() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    sync.fake.read(changes("token-2"));
    sync.fake.answer_task(
        "t2",
        Ok(Some(RemoteTask { description: "rye".into(), ..task("t2", "p1", "Buy bread") })),
    );

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty());
    let shown = futures_lite_block(sync.services.tasks.all_tasks());
    let back = shown.iter().find(|t| t.title == "Buy bread").unwrap();
    assert_eq!(back.description, "rye");
    assert_eq!(back.link.as_ref().unwrap().notice, Some(pa_domain::tasks::Notice::ChangedAtConnector));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_here_and_a_completion_at_the_connector_keep_the_task_done_and_send_no_delete() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    sync.fake.read(removing("token-2", vec![("t2".into(), Removal::Completed)]));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty());
    let shown = futures_lite_block(sync.services.tasks.all_tasks());
    let back = shown.iter().find(|t| t.title == "Buy bread").unwrap();
    assert!(back.done);
    assert_eq!(back.link.as_ref().unwrap().notice, Some(pa_domain::tasks::Notice::ChangedAtConnector));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_here_and_a_delete_at_the_connector_delete_it_here_and_send_nothing() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    sync.fake.read(removing("token-2", vec![("t2".into(), Removal::Deleted)]));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty());
    assert_eq!(sync.titles(), ["Buy milk"]);
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_for_a_task_the_connector_no_longer_has_deletes_it_here_and_sends_nothing() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    sync.fake.read(changes("token-2"));
    sync.fake.answer_task("t2", Ok(None));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty());
    assert_eq!(sync.titles(), ["Buy milk"]);
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_whose_task_cannot_be_read_waits_and_the_task_stays_hidden() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    sync.fake.read(changes("token-2"));
    sync.fake.answer_task("t2", Err(ExtensionError("status 500".into())));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty());
    assert_eq!(sync.rows(Change::Delete).len(), 1);
    assert_eq!(sync.rows(Change::Delete)[0].attempts, 0);
    assert!(!sync.visible_titles().contains(&"Buy bread".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_whose_answer_was_lost_is_not_sent_again_once_the_task_is_gone() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    sync.fake.read(changes("token-2"));
    sync.fake.answer_task("t2", unchanged_bread());
    sync.fake.delete_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.rows(Change::Delete)[0].attempts, 1);
    sync.fake.read(changes("token-3"));
    sync.fake.answer_task("t2", Ok(None));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.deleted().len(), 1);
    assert_eq!(sync.titles(), ["Buy milk"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_that_fails_three_times_brings_the_task_back_with_a_notice_and_is_not_sent_again() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    sync.fake.answer_task("t2", unchanged_bread());
    for n in 2..=5 {
        sync.fake.read(changes(&format!("token-{n}")));
        if n <= 4 {
            sync.fake.delete_with(Err(ExtensionError("status 500".into())));
        }
        sync.services.sync.get("acme").unwrap().run().await;
    }

    assert_eq!(sync.fake.deleted().len(), 3);
    assert!(sync.rows(Change::Delete).is_empty());
    let shown = futures_lite_block(sync.services.tasks.all_tasks());
    let back = shown.iter().find(|t| t.title == "Buy bread").expect("visible again");
    let link = back.link.as_ref().unwrap();
    assert_eq!(link.notice, Some(pa_domain::tasks::Notice::DeleteFailed));
    assert!(!link.deleting && !link.pending);
    // The user can dismiss the notice, or delete again.
    let dismissed = sync.services.tasks.dismiss_replaced_task(back.id).await.unwrap().unwrap();
    assert_eq!(dismissed.link.unwrap().notice, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn more_than_fifty_deletes_send_fifty_and_the_rest_wait() {
    let sync = Sync::new();
    let many: Vec<RemoteTask> = (0..60).map(|n| task(&format!("t{n}"), "p1", &format!("Task {n}"))).collect();
    sync.fake.read(everything(vec![project("p1", "Shopping")], many.clone(), "token-1"));
    sync.services.sync.get("acme").unwrap().run().await;
    for task in sync.fakes.store.all_tasks().unwrap() {
        sync.services.tasks.delete_task(task.id).await.unwrap();
    }
    sync.fake.read(changes("token-2"));
    for task in &many {
        sync.fake.answer_task(&task.id, Ok(Some(task.clone())));
        sync.fake.delete_with(Ok(()));
    }

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.deleted().len(), 50);
    assert_eq!(sync.titles().len(), 10);
    assert_eq!(sync.rows(Change::Delete).len(), 10, "the rest wait for the next Sync");
    assert!(sync.visible_titles().is_empty(), "and stay hidden");
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_the_tasks_of_a_project_that_is_no_longer_kept_sends_no_delete() {
    for unkept in [Unkept::Remove, Unkept::Keep] {
        let sync = with_milk_and_bread().await;
        sync.services.sync.get("acme").unwrap().save(Kept::Some(vec![]), 5, Some(unkept)).await.unwrap();
        sync.fake.read(changes("token-2"));

        sync.services.sync.get("acme").unwrap().run().await;

        assert!(sync.fake.deleted().is_empty(), "{unkept:?}");
        assert!(sync.disclosed().is_empty());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_for_a_task_whose_project_is_no_longer_kept_is_dropped_and_the_task_shows_again() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    sync.services.sync.get("acme").unwrap().save(Kept::Some(vec![]), 5, Some(Unkept::Keep)).await.unwrap();
    sync.fake.read(changes("token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty());
    assert!(sync.rows(Change::Delete).is_empty());
    let shown = futures_lite_block(sync.services.tasks.all_tasks());
    assert!(shown.iter().any(|t| t.title == "Buy bread" && t.link.is_none()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_is_never_sent_for_an_item_whose_link_was_removed() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    sync.fakes.store.unlink_linked("acme", "t2").unwrap();
    sync.fake.read(changes("token-2"));
    sync.fake.answer_task("t2", unchanged_bread());

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty());
    assert!(sync.fake.asked_ids().is_empty(), "nothing is even asked for an unlinked item");
    assert!(sync.rows(Change::Delete).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_is_sent_for_the_subtask_only() {
    let sync = with_milk_and_bread().await;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0);
    sync.services.tasks.delete_subtask(oat.id).await.unwrap();
    sync.fake.read(changes("token-2"));
    sync.fake.answer_task("s1", Ok(Some(under("s1", "t1", "Oat"))));
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.deleted().iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["s1"]);
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
    assert!(sync.fakes.store.all_subtasks().unwrap().is_empty());
}

// ---- A delete here is not sent when a task below the item changed or was added at the Connector (review M2).

/// Connected with "Buy milk" (t1), its sub-task "Oat" (s1) and below that "Barista" (s3).
async fn nested_milk() -> Sync {
    let sync = Sync::new();
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk"), under("s1", "t1", "Oat"), under("s3", "s1", "Barista")],
        "token-1",
    ));
    sync.services.sync.get("acme").unwrap().run().await;
    sync
}

impl Sync {
    fn subtask_titles(&self) -> Vec<String> {
        self.fakes.store.all_subtasks().unwrap().into_iter().map(|s| s.title).collect()
    }

    fn notice_of(&self, task: &str) -> Option<pa_domain::tasks::Notice> {
        futures_lite_block(self.services.tasks.all_tasks())
            .into_iter()
            .find(|t| t.title == task)
            .unwrap_or_else(|| panic!("{task} is shown"))
            .link
            .unwrap()
            .notice
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_of_a_task_whose_sub_task_was_edited_at_the_connector_is_not_sent_and_the_task_comes_back() {
    let sync = nested_milk().await;
    sync.services.tasks.delete_task(sync.id_of("Buy milk")).await.unwrap();
    sync.fake.read(TaskChanges { tasks: vec![under("s1", "t1", "Oat milk")], ..changes("token-2") });
    sync.fake.answer_task("t1", Ok(Some(task("t1", "p1", "Buy milk"))));
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty(), "the sub-tasks would have gone with it");
    assert!(sync.rows(Change::Delete).is_empty());
    assert_eq!(sync.notice_of("Buy milk"), Some(pa_domain::tasks::Notice::ChangedAtConnector));
    assert_eq!(sync.subtask_titles(), ["Oat milk", "Barista"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_of_a_task_that_got_a_new_sub_task_at_the_connector_is_not_sent_and_the_task_comes_back() {
    let sync = nested_milk().await;
    sync.services.tasks.delete_task(sync.id_of("Buy milk")).await.unwrap();
    sync.fake.read(TaskChanges { tasks: vec![under("s9", "t1", "Soy")], ..changes("token-2") });
    sync.fake.answer_task("t1", Ok(Some(task("t1", "p1", "Buy milk"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty());
    assert_eq!(sync.notice_of("Buy milk"), Some(pa_domain::tasks::Notice::ChangedAtConnector));
    assert!(sync.subtask_titles().contains(&"Soy".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_two_levels_below_a_deleted_task_keeps_it_too() {
    let sync = nested_milk().await;
    sync.services.tasks.delete_task(sync.id_of("Buy milk")).await.unwrap();
    sync.fake.read(TaskChanges { tasks: vec![under("s3", "s1", "Barista oat")], ..changes("token-2") });
    sync.fake.answer_task("t1", Ok(Some(task("t1", "p1", "Buy milk"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty());
    assert_eq!(sync.notice_of("Buy milk"), Some(pa_domain::tasks::Notice::ChangedAtConnector));
    assert!(sync.subtask_titles().contains(&"Barista oat".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_of_a_sub_task_whose_child_changed_at_the_connector_is_not_sent_and_it_comes_back() {
    let sync = nested_milk().await;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0);
    sync.services.tasks.delete_subtask(oat.id).await.unwrap();
    sync.fake.read(TaskChanges { tasks: vec![under("s3", "s1", "Barista oat")], ..changes("token-2") });
    sync.fake.answer_task("s1", Ok(Some(under("s1", "t1", "Oat"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty());
    assert!(sync.rows(Change::Delete).is_empty());
    let shown = futures_lite_block(sync.services.tasks.all_subtasks());
    assert_eq!(shown.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["Oat", "Barista oat"]);
    assert_eq!(
        shown[0].link.as_ref().unwrap().notice,
        Some(pa_domain::tasks::Notice::ChangedAtConnector),
        "it says it changed at Acme"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_of_everything_that_delivers_the_sub_tasks_unchanged_does_not_hold_the_delete_back() {
    let sync = nested_milk().await;
    sync.services.tasks.delete_task(sync.id_of("Buy milk")).await.unwrap();
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk"), under("s1", "t1", "Oat"), under("s3", "s1", "Barista")],
        "token-2",
    ));
    sync.fake.answer_task("t1", Ok(Some(task("t1", "p1", "Buy milk"))));
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.deleted().len(), 1);
    assert!(sync.titles().is_empty());
}

// ---- Deleting a Subtask takes the Subtasks below it at the Connector along (review M3).

#[tokio::test(flavor = "multi_thread")]
async fn a_subtask_lists_the_subtasks_below_it_and_deleting_it_hides_them_with_it() {
    let sync = nested_milk().await;
    let [oat, barista] = <[_; 2]>::try_from(futures_lite_block(sync.services.tasks.all_subtasks())).unwrap();
    assert_eq!((oat.below.as_slice(), barista.below.as_slice()), ([barista.id].as_slice(), [].as_slice()));

    let deleted = sync.services.tasks.delete_subtask(oat.id).await.unwrap().unwrap();

    assert_eq!(deleted.below, [barista.id], "the answer names what goes with it");
    assert!(futures_lite_block(sync.services.tasks.all_subtasks()).is_empty(), "both are hidden");
    assert_eq!(sync.rows(Change::Delete).len(), 1);
    assert_eq!(
        sync.subtask_titles(),
        ["Oat", "Barista"],
        "and both are still here until the Connector answered"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_subtasks_below_a_deleted_subtask_are_removed_here_when_the_connector_deleted_it() {
    let sync = nested_milk().await;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0);
    sync.services.tasks.delete_subtask(oat.id).await.unwrap();
    sync.fake.read(changes("token-2"));
    sync.fake.answer_task("s1", Ok(Some(under("s1", "t1", "Oat"))));
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.deleted().iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["s1"]);
    assert!(sync.subtask_titles().is_empty(), "Barista went with Oat, at the Connector and here");
    assert_eq!(sync.titles(), ["Buy milk"]);
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_completion_waiting_for_a_subtask_below_a_deleted_subtask_is_not_sent_and_is_dropped_with_it() {
    let sync = nested_milk().await;
    let [oat, barista] = <[_; 2]>::try_from(sync.fakes.store.all_subtasks().unwrap()).unwrap();
    sync.services.tasks.set_subtask_done(barista.id, true).await.unwrap();

    sync.services.tasks.delete_subtask(oat.id).await.unwrap();

    assert_eq!(sync.rows(Change::Done(true)).len(), 1, "kept until the delete is carried out");
    sync.fake.read(changes("token-2"));
    sync.fake.answer_task("s1", Ok(Some(under("s1", "t1", "Oat"))));
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.completed().is_empty(), "it goes with its parent");
    assert_eq!(sync.fake.deleted().iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["s1"]);
    sync.services.sync.get("acme").unwrap().run().await;
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
}

// ---- A delete that replaced a waiting completion is compared with what both sides agreed on (review S4).

#[tokio::test(flavor = "multi_thread")]
async fn completing_a_task_and_deleting_it_before_the_sync_sends_the_delete() {
    let sync = with_milk_and_bread().await;
    let bread = sync.id_of("Buy bread");
    sync.services.tasks.set_task_done(bread, true).await.unwrap();
    sync.services.tasks.delete_task(bread).await.unwrap();
    assert!(sync.rows(Change::Done(true)).is_empty(), "the delete replaced the completion");
    sync.fake.read(changes("token-2"));
    sync.fake.answer_task("t2", unchanged_bread());
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.deleted().iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["t2"]);
    assert_eq!(sync.titles(), ["Buy milk"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn completing_a_subtask_and_deleting_it_before_the_sync_sends_the_delete_even_after_one_failed_try() {
    let sync = with_milk_and_bread().await;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0);
    sync.services.tasks.set_subtask_done(oat.id, true).await.unwrap();
    sync.services.tasks.delete_subtask(oat.id).await.unwrap();
    sync.fake.read(changes("token-2"));
    sync.fake.answer_task("s1", Ok(Some(under("s1", "t1", "Oat"))));
    sync.fake.delete_with(Err(ExtensionError("status 500".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(changes("token-3"));
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.deleted().len(), 2, "the second try is not refused as a change at Acme");
    assert!(sync.subtask_titles().is_empty());
}

// ---- A copy of a task whose create answer was lost (review S5).

#[tokio::test(flavor = "multi_thread")]
async fn deleting_the_visible_copy_of_a_task_whose_create_answer_was_lost_keeps_the_original_and_sends_no_delete()
 {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    // The create was carried out: the read shows Acme's copy next to the original.
    sync.fake.read(TaskChanges { tasks: vec![task("n1", "p1", "Eggs")], ..changes("token-3") });
    sync.fake.create_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    let copy = sync
        .fakes
        .store
        .all_tasks()
        .unwrap()
        .into_iter()
        .find(|t| t.link.as_ref().is_some_and(|l| l.external_id == "n1"))
        .expect("the copy")
        .id;
    sync.services.tasks.delete_task(copy).await.unwrap();
    sync.fake.read(changes("token-4"));
    sync.fake.create_with(Ok(Some(task("n1", "p1", "Eggs"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty(), "the user wanted one of the two gone, not the only one");
    assert!(sync.rows(Change::Delete).is_empty());
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread", "Eggs"]);
    assert_eq!(sync.item("n1").local_id, eggs.id.to_string());
    assert!(sync.visible_titles().contains(&"Eggs".to_string()));
}

// ---- A disconnect during a create (review G1).

#[tokio::test(flavor = "multi_thread")]
async fn a_create_answered_after_the_user_disconnected_links_the_item_and_writes_nothing() {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    let services = sync.services.clone();
    sync.fake.during_complete(move || {
        futures_lite_block(services.sync.get("acme").unwrap().disconnect());
    });
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Ok(Some(task("n1", "p1", "Eggs"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.created().len(), 1);
    assert_eq!(sync.linked_count("n1"), 1, "the task exists at Acme: a later connect must not make another");
    assert_eq!(sync.item("n1").local_id, eggs.id.to_string());
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread", "Eggs"]);
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
}

// ---- A Task deleted at the Connector that has a change of the user's below it (review S6, S7).

#[tokio::test(flavor = "multi_thread")]
async fn a_subtask_added_here_to_a_task_that_is_deleted_at_the_connector_keeps_both_and_creates_them_again() {
    let sync = with_milk_and_bread().await;
    let rye = sync.add_subtask(sync.id_of("Buy bread"), "Rye").await;
    let bread = sync.id_of("Buy bread");
    sync.fake.read(removing("token-2", vec![("t2".into(), Removal::Deleted)]));
    sync.fake.create_with(Ok(Some(task("n7", "p1", "Buy bread"))));
    sync.fake.create_with(Ok(Some(under("n8", "n7", "Rye"))));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent: Vec<(Option<String>, String)> =
        sync.fake.created().into_iter().map(|(n, _)| (n.parent, n.title)).collect();
    assert_eq!(sent, [(None, "Buy bread".into()), (Some("n7".into()), "Rye".into())]);
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
    assert_eq!(sync.item("n7").local_id, bread.to_string());
    assert_eq!(sync.item("n8").local_id, rye.id.to_string());
    assert_eq!(sync.linked_count("t2"), 0);
    assert!(sync.rows(Change::Create).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_subtask_edited_here_under_a_task_that_is_deleted_at_the_connector_keeps_both_and_creates_them_again()
 {
    let sync = with_milk_and_bread().await;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0);
    sync.services.tasks.edit_subtask(oat.id, "Oat drink", "", None).await.unwrap();
    sync.fake
        .read(removing("token-2", vec![("t1".into(), Removal::Deleted), ("s1".into(), Removal::Deleted)]));
    sync.fake.create_with(Ok(Some(task("n7", "p1", "Buy milk"))));
    sync.fake.create_with(Ok(Some(under("n8", "n7", "Oat drink"))));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent: Vec<(Option<String>, String)> =
        sync.fake.created().into_iter().map(|(n, _)| (n.parent, n.title)).collect();
    assert_eq!(sent, [(None, "Buy milk".into()), (Some("n7".into()), "Oat drink".into())]);
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
    assert_eq!(sync.item("n8").local_id, oat.id.to_string());
    assert_eq!(sync.subtask_titles(), ["Oat drink"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_subtasks_follow_a_task_that_is_created_again_after_an_edit_and_a_delete_at_the_connector() {
    let sync = nested_milk().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    let [oat, barista] = <[_; 2]>::try_from(sync.fakes.store.all_subtasks().unwrap()).unwrap();
    // The read names the sub-tasks as deleted before their Task.
    sync.fake.read(removing(
        "token-2",
        vec![
            ("s3".into(), Removal::Deleted),
            ("s1".into(), Removal::Deleted),
            ("t1".into(), Removal::Deleted),
        ],
    ));
    sync.fake.create_with(Ok(Some(task("n7", "p1", "Buy oat milk"))));
    sync.fake.create_with(Ok(Some(under("n8", "n7", "Oat"))));
    sync.fake.create_with(Ok(Some(under("n9", "n7", "Barista"))));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent: Vec<(Option<String>, String)> =
        sync.fake.created().into_iter().map(|(n, _)| (n.parent, n.title)).collect();
    assert_eq!(
        sent,
        [
            (None, "Buy oat milk".into()),
            (Some("n7".into()), "Oat".into()),
            (Some("n7".into()), "Barista".into())
        ],
        "created again under the new task, not removed by their own tombstones"
    );
    assert_eq!(sync.item("n8").local_id, oat.id.to_string());
    assert_eq!(sync.item("n9").local_id, barista.id.to_string());
    assert_eq!(sync.subtask_titles(), ["Oat", "Barista"]);
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
}

// ---- Second review of the delete and create path (X1 to X4).

#[tokio::test(flavor = "multi_thread")]
async fn a_subtask_the_user_deleted_is_not_created_again_when_its_task_is_deleted_at_the_connector() {
    let sync = with_milk_and_bread().await;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0);
    sync.services.tasks.delete_subtask(oat.id).await.unwrap();
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    sync.fake
        .read(removing("token-2", vec![("t1".into(), Removal::Deleted), ("s1".into(), Removal::Deleted)]));
    sync.fake.create_with(Ok(Some(task("n7", "p1", "Buy oat milk"))));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent: Vec<String> = sync.fake.created().into_iter().map(|(n, _)| n.title).collect();
    assert_eq!(sent, ["Buy oat milk"], "the Task only");
    assert!(sync.subtask_titles().is_empty());
    assert!(sync.fake.deleted().is_empty());
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_subtasks_below_a_deleted_subtask_are_not_created_again_either() {
    let sync = nested_milk().await;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0);
    sync.services.tasks.delete_subtask(oat.id).await.unwrap();
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    sync.fake.read(removing(
        "token-2",
        vec![
            ("s3".into(), Removal::Deleted),
            ("s1".into(), Removal::Deleted),
            ("t1".into(), Removal::Deleted),
        ],
    ));
    sync.fake.create_with(Ok(Some(task("n7", "p1", "Buy oat milk"))));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent: Vec<String> = sync.fake.created().into_iter().map(|(n, _)| n.title).collect();
    assert_eq!(sent, ["Buy oat milk"]);
    assert!(sync.subtask_titles().is_empty());
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_completion_replaced_by_a_delete_is_sent_when_the_delete_is_not_carried_out() {
    let sync = with_milk_and_bread().await;
    let bread = sync.id_of("Buy bread");
    sync.services.tasks.set_task_done(bread, true).await.unwrap();
    let key = sync.rows(Change::Done(true))[0].key.clone();
    sync.services.tasks.delete_task(bread).await.unwrap();
    sync.fake.read(TaskChanges { tasks: vec![under("s9", "t2", "Rye")], ..changes("token-2") });
    sync.fake.answer_task("t2", unchanged_bread());

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty());
    assert_eq!(sync.notice_of("Buy bread"), Some(pa_domain::tasks::Notice::ChangedAtConnector));
    assert!(sync.task("Buy bread").done, "done here");
    assert_eq!(sync.rows(Change::Done(true)).len(), 1);
    sync.fake.read(changes("token-3"));
    sync.fake.complete_with(Ok(Some(done_at_acme("t2", "Buy bread"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.completed(), [("t2".to_string(), true, key)]);
    assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edit_of_a_subtask_that_went_with_a_deleted_task_is_sent_when_the_delete_is_not_carried_out() {
    let sync = with_milk_and_bread().await;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0);
    sync.services.tasks.edit_subtask(oat.id, "Oat drink", "", None).await.unwrap();
    sync.services.tasks.delete_task(sync.id_of("Buy milk")).await.unwrap();
    sync.fake.read(TaskChanges { tasks: vec![under("s9", "t1", "Soy")], ..changes("token-2") });
    sync.fake.answer_task("t1", Ok(Some(task("t1", "p1", "Buy milk"))));
    sync.fake.change_with(Ok(Some(under("s1", "t1", "Oat drink"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty());
    let sent = sync.fake.changed();
    assert_eq!(sent.len(), 1, "the edit was not lost");
    assert_eq!((sent[0].0.as_str(), sent[0].1.title.as_ref().unwrap().now.as_str()), ("s1", "Oat drink"));
}

/// "Eggs" was created here, its answer was lost and the read shows Acme's copy "n1" next to it.
async fn eggs_with_a_copy() -> (Sync, pa_domain::tasks::Task, pa_domain::model::TaskId) {
    let sync = with_milk_and_bread().await;
    let eggs = sync.add_task("Eggs").await;
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.fake.read(TaskChanges { tasks: vec![task("n1", "p1", "Eggs")], ..changes("token-3") });
    sync.fake.create_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    let copy = sync
        .fakes
        .store
        .all_tasks()
        .unwrap()
        .into_iter()
        .find(|t| t.link.as_ref().is_some_and(|l| l.external_id == "n1"))
        .expect("the copy")
        .id;
    (sync, eggs, copy)
}

#[tokio::test(flavor = "multi_thread")]
async fn deleting_the_original_of_two_visible_duplicates_keeps_one_task_and_sends_no_delete() {
    let (sync, eggs, _) = eggs_with_a_copy().await;
    sync.services.tasks.delete_task(eggs.id).await.unwrap();
    sync.fake.read(changes("token-4"));
    sync.fake.create_with(Ok(Some(task("n1", "p1", "Eggs"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty());
    assert!(sync.rows(Change::Delete).is_empty());
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread", "Eggs"]);
    assert_eq!(sync.visible_titles().iter().filter(|t| *t == "Eggs").count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn deleting_both_duplicates_deletes_the_task_at_the_connector() {
    let (sync, eggs, copy) = eggs_with_a_copy().await;
    sync.services.tasks.delete_task(copy).await.unwrap();
    sync.services.tasks.delete_task(eggs.id).await.unwrap();
    sync.fake.read(changes("token-4"));
    sync.fake.create_with(Ok(Some(task("n1", "p1", "Eggs"))));
    sync.fake.answer_task("n1", Ok(Some(task("n1", "p1", "Eggs"))));
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.deleted().iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["n1"]);
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_delete_is_sent_in_a_sync_in_which_an_ask_for_a_missing_task_failed() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    // Oat is not in the read of everything: it may be completed at Acme, so it is asked for.
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk"), task("t2", "p1", "Buy bread")],
        "token-2",
    ));
    sync.fake.answer_task("s1", Err(ExtensionError("status 500".into())));
    sync.fake.answer_task("t2", unchanged_bread());
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty(), "the picture is incomplete");
    assert_eq!(sync.rows(Change::Delete).len(), 1);
    sync.fake.read(changes("token-3"));
    sync.fake.answer_task("s1", Ok(Some(under("s1", "t1", "Oat"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.deleted().iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["t2"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_delete_is_sent_in_a_sync_in_which_more_tasks_were_missing_than_can_be_asked_for() {
    let sync = Sync::new();
    let mut all: Vec<RemoteTask> =
        (0..60).map(|n| task(&format!("t{n}"), "p1", &format!("Task {n}"))).collect();
    all.push(task("t60", "p1", "Buy bread"));
    sync.fake.read(everything(vec![project("p1", "Shopping")], all.clone(), "token-1"));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    for task in &all {
        sync.fake.answer_task(&task.id, Ok(Some(task.clone())));
    }
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![all[60].clone()], "token-2"));
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.deleted().is_empty(), "the picture is incomplete");
    assert_eq!(sync.rows(Change::Delete).len(), 1);
    sync.fake.read(changes("token-3"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.deleted().iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["t60"]);
}

// The Connector asks to slow down (its request limit): nothing is lost, nothing is counted, nothing more is sent.

#[tokio::test]
async fn a_slow_down_keeps_every_change_counts_no_attempt_makes_one_call_per_sync_and_the_changes_go_when_it_ends()
 {
    let sync = with_milk_and_bread().await;
    // The Task and its Subtask: two changes wait.
    sync.services.tasks.set_task_done(sync.id_of("Buy milk"), true).await.unwrap();

    for n in 1..=3 {
        sync.advance(5);
        sync.fake.complete_with(Err(ExtensionError::slow_down()));
        sync.services.sync.get("acme").unwrap().run_if_due().await;

        assert_eq!(sync.fake.completed().len(), n, "one call per Sync");
        let rows = sync.fakes.store.pending_changes().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|c| c.attempts == 0 && !c.stopped()));
        let problem = sync.services.sync.get("acme").unwrap().status().problem.unwrap();
        assert!(problem.contains("slow down") && problem.contains("wait"), "{problem}");
    }
    // The refused attempts were disclosed before the calls.
    assert_eq!(sync.disclosed().len(), 3);

    sync.advance(5);
    sync.fake.complete_with(Ok(Some(done_at_acme("s1", "Oat"))));
    sync.fake.complete_with(Ok(Some(done_at_acme("t1", "Buy milk"))));
    sync.fake.read(changes("token-2"));
    sync.services.sync.get("acme").unwrap().run_if_due().await;

    assert!(sync.waiting().is_empty());
    assert_eq!(sync.fake.completed().len(), 5);
    assert_eq!(sync.services.sync.get("acme").unwrap().status().problem, None);
}

#[tokio::test]
async fn a_request_to_sync_at_once_after_a_slow_down_is_ignored_until_the_next_interval_tick() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    sync.fake.complete_with(Err(ExtensionError::slow_down()));
    sync.services.sync.get("acme").unwrap().run().await;
    // A request made before the slow-down ended its Sync is still woken: it does not send.
    sync.services.sync.get("acme").unwrap().run().await;
    sync.services.sync.get("acme").unwrap().notice();

    assert!(!sync.services.sync.get("acme").unwrap().status().running);
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.fake.completed().len(), 1);
}

#[tokio::test]
async fn a_read_that_asks_to_slow_down_keeps_everything_and_stores_no_point() {
    let sync = with_milk_and_bread().await;
    sync.fake.read_fails_with(ExtensionError::slow_down());

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.point().as_deref(), Some("token-1"));
    assert!(sync.services.sync.get("acme").unwrap().status().problem.unwrap().contains("slow down"));
    assert_eq!(sync.titles().len(), 2);
}

#[tokio::test]
async fn a_slow_down_on_a_create_and_on_a_delete_counts_no_attempt() {
    let sync = with_milk_and_bread().await;
    sync.fake.read(changes("token-2"));
    sync.fake.create_with(Err(ExtensionError::slow_down()));
    sync.add_task("Eggs").await;
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.rows(Change::Create)[0].attempts, 0);
    assert_eq!(sync.fake.created().len(), 1);

    let milk = sync.id_of("Buy milk");
    sync.services.tasks.delete_task(milk).await.unwrap();
    sync.advance(5);
    sync.fake.read(changes("token-3"));
    sync.fake.create_with(Ok(None));
    sync.fake.answer_task("t1", Ok(Some(task("t1", "p1", "Buy milk"))));
    sync.fake.delete_with(Err(ExtensionError::slow_down()));
    sync.services.sync.get("acme").unwrap().run_if_due().await;

    assert_eq!(sync.rows(Change::Delete)[0].attempts, 0);
}

#[tokio::test]
async fn a_stopped_completion_whose_task_is_completed_at_acme_is_asked_for_and_removed_and_the_next_sync_reads_the_changes()
 {
    let sync = with_milk_and_bread().await;
    failing_sends(&sync, 3).await;
    // A read of everything does not list a completed task.
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk"), under("s1", "t1", "Oat")],
        "token-4",
    ));
    sync.fake.answer_task("t2", Ok(Some(RemoteTask { done: true, ..task("t2", "p1", "Buy bread") })));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.waiting().is_empty());
    assert!(sync.task("Buy bread").done);
    assert_eq!(sync.fake.asked_ids(), ["t2"]);
    assert_eq!(sync.services.sync.get("acme").unwrap().status().problem, None);

    sync.fake.read(changes("token-5"));
    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.fake.asked_since().last().unwrap().as_deref(), Some("token-4"));
}

#[tokio::test]
async fn a_completion_for_an_item_of_an_archived_project_waits() {
    let sync = with_milk_and_bread().await;
    sync.fake.read(TaskChanges { projects: vec![archived("p1", "Shopping", true)], ..changes("token-2") });
    sync.services.sync.get("acme").unwrap().run().await;
    // The Project is archived here, so the user cannot make the change: it was stored before.
    sync.fakes
        .store
        .add_change(&PendingChange {
            connector: "acme".into(),
            external_id: "t2".into(),
            change: Change::Done(true),
            key: "k-bread".into(),
            author: Author::User,
            made_at: sync.clock.now(),
            attempts: 0,
            tried: None,
            tried_edit: Replaced::default(),
        })
        .unwrap();
    sync.fake.read(changes("token-3"));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.fake.completed().is_empty());
    assert_eq!(sync.waiting(), [("t2".to_string(), true)]);
    assert_eq!(sync.fakes.store.pending_changes().unwrap()[0].attempts, 0);
}

// Findings of the review of the task-sync stack (PER-155).

#[tokio::test]
async fn a_task_whose_ask_failed_after_a_read_of_everything_is_asked_again_by_a_later_sync() {
    let sync = Sync::new();
    three_open(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    // The user's new choice clears the point, so the next Sync reads everything. C is gone at the Connector, and
    // the request for it fails once.
    sync.services.sync.get("acme").unwrap().save(keeping(&["p1"]), 5, None).await.unwrap();
    let open_two = || vec![task("tA", "p1", "A"), task("tB", "p1", "B")];
    sync.fake.answer_task("tC", Err(ExtensionError("status 500".into())));
    sync.fake.read(everything(vec![project("p1", "Shopping")], open_two(), "token-2"));
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(sync.titles(), ["A", "B", "C"]);

    // Now the Connector answers for C: it is deleted. Its answer to the next read depends on the point it is asked
    // from: since token-2 nothing changed; with no point, everything, without C.
    sync.fake.answer_task("tC", Ok(None));
    match sync.point().as_deref() {
        Some("token-2") => sync.fake.read(changes("token-3")),
        _ => sync.fake.read(everything(vec![project("p1", "Shopping")], open_two(), "token-3")),
    }
    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.titles(), ["A", "B"], "C stays although the Connector no longer has it");
}

#[tokio::test]
async fn a_sync_under_way_when_the_user_disconnects_asks_the_connector_for_no_task_after_it() {
    let sync = Sync::new();
    three_open(&sync);
    sync.services.sync.get("acme").unwrap().run().await;
    // The next read is of everything and leaves B and C out, so the Sync would ask for each of them.
    sync.fake.answer_task("tB", Ok(None));
    sync.fake.answer_task("tC", Ok(None));
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![task("tA", "p1", "A")], "token-2"));
    let hold = sync.fake.hold_next_read();
    let syncing = sync.services.clone();
    let under_way = tokio::spawn(async move { syncing.sync.get("acme").unwrap().run().await });
    hold.started.notified().await;

    sync.services.sync.get("acme").unwrap().disconnect().await.unwrap();
    hold.released.notify_one();
    under_way.await.unwrap();

    assert_eq!(
        sync.fake.asked_ids(),
        Vec::<String>::new(),
        "requests went to the Connector after the disconnect"
    );
    assert_eq!(sync.titles(), ["A", "B", "C"]);
}

#[tokio::test]
async fn a_stopped_completion_of_a_task_that_is_completed_at_the_connector_too_is_removed_and_the_reads_go_back_to_the_point()
 {
    let sync = with_milk_and_bread().await;
    failing_sends(&sync, 3).await;
    // The Connector has "Buy bread" completed as well (closed in its app): a read of everything holds only open tasks, so
    // it leaves it out, and asked for by id it answers it done.
    sync.fake.answer_task("t2", Ok(Some(RemoteTask { done: true, ..task("t2", "p1", "Buy bread") })));
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk"), under("s1", "t1", "Oat")],
        "token-4",
    ));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(sync.task("Buy bread").done);
    assert!(sync.waiting().is_empty(), "the stopped change is never removed: {:?}", sync.waiting());
    assert_eq!(sync.services.sync.get("acme").unwrap().view().await.unwrap().status.problem, None);
    sync.fake.read(changes("token-5"));
    sync.services.sync.get("acme").unwrap().run().await;
    assert_eq!(
        sync.fake.asked_since().last(),
        Some(&Some("token-4".to_string())),
        "every Sync reads everything"
    );
}

#[tokio::test]
async fn the_answer_of_a_move_keeps_a_waiting_change_marked_pending() {
    let sync = with_milk_and_bread().await;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0);
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    sync.services.tasks.set_subtask_done(oat.id, true).await.unwrap();

    // The client puts the answer of a move in place of its lists.
    let tasks = sync.services.tasks.move_task(sync.id_of("Buy milk"), 1).await.unwrap().unwrap();
    let subtasks = sync.services.tasks.move_subtask(oat.id, 0).await.unwrap().unwrap();

    let bread = tasks.iter().find(|t| t.title == "Buy bread").unwrap();
    assert_eq!(sync.waiting(), [("t2".to_string(), true), ("s1".to_string(), true)]);
    assert_eq!(
        (bread.link.as_ref().unwrap().pending, subtasks[0].link.as_ref().unwrap().pending),
        (true, true),
        "the answer of a move says the waiting changes were sent"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_after_an_edit_whose_answer_was_lost_is_sent_when_only_that_edit_came_back() {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy bread", "Buy rye bread", "", None).await;
    sync.fake.read(changes("token-2"));
    sync.fake.change_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.services.tasks.delete_task(sync.id_of("Buy rye bread")).await.unwrap();
    // The edit did reach the Connector and nothing else changed there: the read delivers the Sync's own write.
    sync.fake.read(TaskChanges { tasks: vec![task("t2", "p1", "Buy rye bread")], ..changes("token-3") });
    sync.fake.answer_task("t2", Ok(Some(task("t2", "p1", "Buy rye bread"))));
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(
        sync.fake.deleted().len(),
        1,
        "the Sync's own write is no change at the Connector: the delete is sent"
    );
    assert_eq!(sync.titles(), ["Buy milk"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edit_answered_with_gone_creates_the_task_again_with_its_open_subtasks() {
    let sync = with_milk_and_bread().await;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0);
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    sync.fake.read(changes("token-2"));
    sync.fake.change_with(Ok(None));
    sync.services.sync.get("acme").unwrap().run().await;
    // The Connector deleted the sub-task with its task: the next read names both.
    sync.fake
        .read(removing("token-3", vec![("t1".into(), Removal::Deleted), ("s1".into(), Removal::Deleted)]));
    sync.fake.create_with(Ok(Some(task("n8", "p1", "Buy oat milk"))));
    sync.fake.create_with(Ok(Some(under("n9", "n8", "Oat"))));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent: Vec<(Option<String>, String)> =
        sync.fake.created().into_iter().map(|(n, _)| (n.parent, n.title)).collect();
    assert_eq!(
        sent,
        [(None, "Buy oat milk".into()), (Some("n8".into()), "Oat".into())],
        "the open Subtask is created again under the new task"
    );
    assert_eq!(sync.subtask_titles(), ["Oat"], "the open Subtask is kept here");
    assert_eq!(sync.item("n9").local_id, oat.id.to_string());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_completion_replaced_by_a_delete_that_fails_three_times_is_stored_again_and_sent() {
    let sync = with_milk_and_bread().await;
    let bread = sync.id_of("Buy bread");
    sync.services.tasks.set_task_done(bread, true).await.unwrap();
    let key = sync.rows(Change::Done(true))[0].key.clone();
    sync.services.tasks.delete_task(bread).await.unwrap();
    sync.fake.answer_task("t2", unchanged_bread());
    for n in 2..=4 {
        sync.fake.read(changes(&format!("token-{n}")));
        sync.fake.delete_with(Err(ExtensionError("status 500".into())));
        sync.services.sync.get("acme").unwrap().run().await;
    }
    assert_eq!(sync.fake.deleted().len(), 3);
    sync.fake.read(changes("token-5"));
    sync.fake.complete_with(Ok(Some(done_at_acme("t2", "Buy bread"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.notice_of("Buy bread"), Some(pa_domain::tasks::Notice::DeleteFailed));
    assert!(sync.task("Buy bread").done, "done here");
    assert_eq!(
        sync.fake.completed(),
        [("t2".to_string(), true, key)],
        "the user's completion is not lost with the delete"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_of_a_subtask_moved_under_another_task_at_the_connector_is_not_sent_and_it_comes_back() {
    let sync = with_milk_and_bread().await;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0);
    sync.services.tasks.delete_subtask(oat.id).await.unwrap();
    // At the Connector, Oat was moved from Buy milk to Buy bread.
    sync.fake.read(TaskChanges { tasks: vec![under("s1", "t2", "Oat")], ..changes("token-2") });
    sync.fake.answer_task("s1", Ok(Some(under("s1", "t2", "Oat"))));
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert!(
        sync.fake.deleted().is_empty(),
        "a task moved at the Connector was changed there: no delete is sent"
    );
    let shown = futures_lite_block(sync.services.tasks.all_subtasks());
    assert_eq!(shown.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["Oat"]);
    assert_eq!(shown[0].link.as_ref().unwrap().notice, Some(pa_domain::tasks::Notice::ChangedAtConnector));
}

#[tokio::test]
async fn an_edit_back_to_the_agreed_value_after_a_send_whose_answer_was_lost_is_sent_when_that_send_comes_back()
 {
    let sync = with_milk_and_bread().await;
    sync.edit("Buy milk", "Buy oat milk", "", None).await;
    sync.fake.read(changes("token-2"));
    sync.fake.change_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    // The user changes their mind and types the old title back.
    sync.edit("Buy oat milk", "Buy milk", "", None).await;
    // The first write did reach the Connector: the read delivers the Sync's own write.
    sync.fake.read(TaskChanges { tasks: vec![task("t1", "p1", "Buy oat milk")], ..changes("token-3") });
    sync.fake.change_with(Ok(Some(task("t1", "p1", "Buy milk"))));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(sync.item("t1").title, "Buy milk", "the user's last title stays");
    let sent = sync.fake.changed();
    assert_eq!(sent.len(), 2, "the old title is sent back to the Connector");
    assert_eq!(sent[1].1.title.as_ref().map(|t| t.now.as_str()), Some("Buy milk"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_disconnect_while_a_delete_is_sent_asks_the_connector_for_no_task_for_the_deletes_after_it() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.delete_task(sync.id_of("Buy bread")).await.unwrap();
    sync.services.tasks.delete_task(sync.id_of("Buy milk")).await.unwrap();
    let store = sync.fakes.store.clone();
    sync.fake.during_complete(move || {
        let settings = ExtensionSettings { connected_at: None, ..store.extension_settings("acme").unwrap() };
        store.save_extension_settings("acme", &settings).unwrap();
    });
    sync.fake.answer_task("t2", unchanged_bread());
    sync.fake.answer_task("t1", Ok(Some(task("t1", "p1", "Buy milk"))));
    sync.fake.delete_with(Ok(()));
    sync.fake.read(changes("token-2"));

    sync.services.sync.get("acme").unwrap().run().await;

    let sent: Vec<String> = sync.fake.deleted().into_iter().map(|(id, _)| id).collect();
    assert_eq!(sent, ["t2"]);
    assert_eq!(sync.fake.asked_ids(), ["t2"], "a request went to the Connector after the disconnect");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_of_a_task_is_sent_when_only_the_edit_of_its_subtask_came_back() {
    let sync = with_milk_and_bread().await;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0);
    sync.services.tasks.edit_subtask(oat.id, "Oat flavoured", "", None).await.unwrap();
    sync.fake.read(changes("token-2"));
    sync.fake.change_with(Err(ExtensionError("timed out".into())));
    sync.services.sync.get("acme").unwrap().run().await;
    sync.services.tasks.delete_task(sync.id_of("Buy milk")).await.unwrap();
    // The edit did reach the Connector and nothing else changed there: the read delivers the Sync's own write.
    sync.fake.read(TaskChanges { tasks: vec![under("s1", "t1", "Oat flavoured")], ..changes("token-3") });
    sync.fake.answer_task("t1", Ok(Some(task("t1", "p1", "Buy milk"))));
    sync.fake.delete_with(Ok(()));

    sync.services.sync.get("acme").unwrap().run().await;

    assert_eq!(
        sync.fake.deleted().len(),
        1,
        "the Sync's own write below the Task is no change: the delete is sent"
    );
    assert_eq!(sync.titles(), ["Buy bread"]);
}

#[tokio::test]
async fn a_no_credential_extension_can_connect_without_a_stored_token() {
    let fakes = Fakes::new();
    let clock = Arc::new(TestClock(Mutex::new("2026-11-19T08:00:00Z".parse().unwrap())));
    let ports = Ports {
        clock: clock.clone(),
        task_extensions: vec![RegisteredExtension {
            description: ExtensionDescription {
                id: "local-app".into(),
                name: "Local App".into(),
                no_credential: true,
                shared: false,
            },
            client: Some(Arc::new(FakeTaskExtension::default())),
        }],
        ..fakes.ports()
    };
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let services = Arc::new(Services::new(ports, support::settings(), tokens).unwrap());

    let view_before = services.sync.get("local-app").unwrap().view().await.unwrap();
    assert!(view_before.token_set, "no_credential means token is considered set");

    let result = services.sync.get("local-app").unwrap().connect().await.unwrap();

    assert!(matches!(result, SyncChange::Saved(_)), "connect succeeds without a token");
    let view = services.sync.get("local-app").unwrap().view().await.unwrap();
    assert!(view.settings.connected_at.is_some(), "connected_at is recorded");
    assert!(view.token_set, "token still considered set after connect");
}

#[tokio::test]
async fn a_no_credential_extension_is_ready_without_a_token() {
    let fakes = Fakes::new();
    let clock = Arc::new(TestClock(Mutex::new("2026-11-19T08:00:00Z".parse().unwrap())));
    let fake_ext = Arc::new(FakeTaskExtension::default());
    fake_ext.read(TaskChanges {
        everything: true,
        projects: Vec::new(),
        tasks: Vec::new(),
        next: "all".into(),
        ..TaskChanges::default()
    });
    let ports = Ports {
        clock: clock.clone(),
        task_extensions: vec![RegisteredExtension {
            description: ExtensionDescription {
                id: "local-app".into(),
                name: "Local App".into(),
                no_credential: true,
                shared: false,
            },
            client: Some(fake_ext.clone() as Arc<_>),
        }],
        ..fakes.ports()
    };
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let services = Arc::new(Services::new(ports, support::settings(), tokens).unwrap());
    let ext_settings = ExtensionSettings {
        connected_at: Some(clock.now()),
        consent: Some(Consent { id: ApprovalId::mint(), version: CONSENT_VERSION }),
        kept: Kept::All,
        interval_minutes: 5,
    };
    fakes.store.save_extension_settings("local-app", &ext_settings).unwrap();

    services.sync.get("local-app").unwrap().run().await;

    assert!(!fake_ext.asked_since().is_empty(), "sync ran without a token");
}

// ---- A shared Connector (ADR 0093): a task that is gone there can be someone else's now.

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_task_that_is_gone_at_a_shared_connector_stays_here_unlinked_and_is_never_created_again() {
    for gone_in_the_read in [true, false] {
        let sync = milk_and_bread_on(Sync::shared()).await;
        sync.edit("Buy milk", "Buy oat milk", "", None).await;
        sync.add_subtask(sync.id_of("Buy bread"), "Rye").await;
        if gone_in_the_read {
            let gone = ["t1", "s1", "t2"].map(|id| (id.to_string(), Removal::Deleted));
            sync.fake.read(removing("token-2", gone.to_vec()));
        } else {
            sync.fake.read(removing("token-2", vec![("t2".into(), Removal::Deleted)]));
            sync.fake.change_with(Ok(None));
        }

        sync.services.sync.get("acme").unwrap().run().await;

        assert!(sync.fake.created().is_empty(), "{gone_in_the_read}");
        assert_eq!(sync.titles(), ["Buy oat milk", "Buy bread"]);
        assert_eq!(sync.linked_count("t1") + sync.linked_count("t2"), 0);
        assert!(sync.subtask_titles().contains(&"Rye".to_string()));
        assert!(sync.fakes.store.pending_changes().unwrap().is_empty());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_subtask_whose_task_went_to_someone_else_becomes_a_task_of_its_own_and_keeps_the_users_edit() {
    let sync = milk_and_bread_on(Sync::shared()).await;
    let oat = sync.fakes.store.all_subtasks().unwrap().remove(0);
    sync.services.tasks.edit_subtask(oat.id, "Oat drink", "", None).await.unwrap();
    sync.fake.answer_task("t1", Ok(None));
    sync.fake.change_with(Ok(Some(under("s1", "t1", "Oat drink"))));
    let mut ids = Vec::new();
    for title in ["Oat", "Oat drink", "Oat drink"] {
        let tasks = vec![under("s1", "t1", title), task("t2", "p1", "Buy bread")];
        sync.fake.read(everything(vec![project("p1", "Shopping")], tasks, "token"));

        sync.services.sync.get("acme").unwrap().run().await;

        assert_eq!(sync.titles(), ["Buy bread", "Oat drink"]);
        assert!(sync.subtask_titles().is_empty());
        ids.push(sync.id_of("Oat drink"));
    }
    assert!(ids.iter().all(|id| *id == ids[0]));
    assert_eq!(sync.fake.changed().len(), 1);
    assert!(sync.fake.created().is_empty());
}
