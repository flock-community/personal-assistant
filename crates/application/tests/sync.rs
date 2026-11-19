mod support;

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Utc};
use pa_application::port::inbound::Tasks;
use pa_application::port::outbound::{Clock, ExtensionError, SyncStore, TaskStore};
use pa_application::service::{Ports, Services};
use pa_application::testing::{FakeTaskExtension, Fakes};
use pa_domain::context::TokenCounter;
use pa_domain::tasks::{ExtensionSettings, Kept, Link, RemoteProject, RemoteTask, Removal, TaskChanges};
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

    fn on(fakes: Fakes) -> Self {
        let clock = Arc::new(TestClock(Mutex::new("2026-11-19T08:00:00Z".parse().unwrap())));
        let ports = Ports { clock: clock.clone(), ..fakes.ports() };
        let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
        let services = Arc::new(Services::new(ports, support::settings(), tokens).unwrap());
        let fake = fakes.task_extension.clone();
        Self { fake: fake.unwrap_or_default(), fakes, clock, services }
    }

    fn connected_keeping_all(&self) {
        let settings =
            ExtensionSettings { connected_at: Some(self.clock.now()), kept: Kept::All, interval_minutes: 5 };
        self.fakes.store.save_extension_settings("todoist", &settings).unwrap();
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

    sync.services.sync.run().await;

    let projects = sync.fakes.store.projects().unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].title, "Shopping");
    assert_eq!(projects[0].link, Some(Link { connector: "todoist".into(), external_id: "p1".into() }));
    let tasks = sync.fakes.store.all_tasks().unwrap();
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
    assert!(tasks.iter().all(|t| t.project == Some(projects[0].id) && t.link.is_some()));
    assert_eq!(sync.fakes.store.sync_point("todoist").unwrap().as_deref(), Some("token-1"));
}

#[tokio::test]
async fn the_next_sync_asks_for_the_changes_since_the_stored_point() {
    let sync = Sync::new();
    first_read(&sync);
    sync.fake.read(TaskChanges { next: "token-2".into(), ..TaskChanges::default() });

    sync.services.sync.run().await;
    sync.services.sync.run().await;

    assert_eq!(sync.fake.asked_since(), [None, Some("token-1".to_string())]);
    assert_eq!(sync.fakes.store.sync_point("todoist").unwrap().as_deref(), Some("token-2"));
}

#[tokio::test]
async fn a_failed_read_changes_nothing_and_keeps_the_point() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.run().await;
    sync.fake.fail_read("status 500");

    sync.services.sync.run().await;

    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
    assert_eq!(sync.fakes.store.sync_point("todoist").unwrap().as_deref(), Some("token-1"));
}

#[tokio::test]
async fn with_no_extension_or_while_not_connected_a_sync_asks_the_extension_nothing() {
    let without = Sync::on(Fakes::new());
    without.services.sync.run().await;
    without.services.sync.run_if_due().await;
    assert!(without.fakes.store.all_tasks().unwrap().is_empty());

    let not_connected = Sync::not_connected();
    first_read(&not_connected);
    not_connected.services.sync.run().await;
    not_connected.services.sync.run_if_due().await;
    assert!(not_connected.fake.asked_since().is_empty());
    assert!(not_connected.fakes.store.all_tasks().unwrap().is_empty());
}

#[tokio::test]
async fn a_sync_runs_when_the_interval_has_passed_and_not_before() {
    let sync = Sync::new();
    for point in ["a", "b", "c"] {
        sync.fake.read(TaskChanges { next: point.into(), ..TaskChanges::default() });
    }

    sync.services.sync.run_if_due().await;
    assert_eq!(sync.fake.asked_since().len(), 1);
    sync.advance(4);
    sync.services.sync.run_if_due().await;
    assert_eq!(sync.fake.asked_since().len(), 1);
    sync.advance(1);
    sync.services.sync.run_if_due().await;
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
        self.fakes.store.sync_point("todoist").unwrap()
    }
}

#[tokio::test]
async fn a_task_changed_at_the_connector_is_rewritten_and_keeps_its_rank() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.run().await;
    let bread = sync.task("Buy bread").id;
    sync.services.tasks.move_task(bread, 0).await.unwrap();
    sync.fake.read(TaskChanges {
        tasks: vec![RemoteTask { description: "wholegrain".into(), ..task("t2", "p1", "Buy rye bread") }],
        ..changes("token-2")
    });

    sync.services.sync.run().await;

    assert_eq!(sync.titles(), ["Buy rye bread", "Buy milk"]);
    assert_eq!(sync.task("Buy rye bread").description, "wholegrain");
    assert_eq!(sync.task("Buy rye bread").id, bread);
}

#[tokio::test]
async fn a_task_completed_at_the_connector_is_marked_done() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.run().await;
    sync.fake.read(TaskChanges {
        tasks: vec![RemoteTask { done: true, ..task("t1", "p1", "Buy milk") }],
        removed: vec![("t2".into(), Removal::Completed)],
        ..changes("token-2")
    });

    sync.services.sync.run().await;

    assert!(sync.task("Buy milk").done);
    assert!(sync.task("Buy bread").done);
}

#[tokio::test]
async fn a_task_the_connector_names_as_deleted_is_deleted() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.run().await;
    sync.fake.read(removing("token-2", vec![("t1".into(), Removal::Deleted)]));

    sync.services.sync.run().await;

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
    sync.services.sync.run().await;
    assert_eq!(sync.task("Water").repeats.as_deref(), Some("every day"));
    sync.fake.read(TaskChanges { tasks: vec![watering(day(21))], ..changes("token-2") });

    sync.services.sync.run().await;

    let water = sync.task("Water");
    assert_eq!((water.done, water.due, water.repeats.as_deref()), (false, day(21), Some("every day")));
}

#[tokio::test]
async fn a_new_linked_task_goes_last_in_the_rank_and_moving_it_asks_the_extension_nothing() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.run().await;
    sync.fake.read(TaskChanges { tasks: vec![task("t3", "p1", "Buy eggs")], ..changes("token-2") });
    sync.services.sync.run().await;
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread", "Buy eggs"]);
    let asked = sync.fake.asked_since().len();

    sync.services.tasks.move_task(sync.task("Buy eggs").id, 0).await.unwrap();

    assert_eq!(sync.fake.asked_since().len(), asked);
    assert!(sync.fake.asked_ids().is_empty());
    sync.fake
        .read(TaskChanges { tasks: vec![task("t3", "p1", "Buy free-range eggs")], ..changes("token-3") });
    sync.services.sync.run().await;
    assert_eq!(sync.titles(), ["Buy free-range eggs", "Buy milk", "Buy bread"]);
}

#[tokio::test]
async fn a_sync_deletes_at_most_the_set_number_and_the_next_sync_deletes_the_rest() {
    let sync = Sync::new();
    let tasks: Vec<RemoteTask> =
        (0..60).map(|n| task(&format!("t{n}"), "p1", &format!("Task {n}"))).collect();
    sync.fake.read(everything(vec![project("p1", "Shopping")], tasks, "token-1"));
    sync.services.sync.run().await;
    let named: Vec<(String, Removal)> = (0..60).map(|n| (format!("t{n}"), Removal::Deleted)).collect();
    sync.fake.read(removing("token-2", named.clone()));
    sync.fake.read(removing("token-2", named));

    sync.services.sync.run().await;

    assert_eq!(sync.fakes.store.all_tasks().unwrap().len(), 10);
    assert_eq!(sync.point().as_deref(), Some("token-1"));
    assert_eq!(sync.services.sync.status().deletes_waiting, 10);
    sync.services.sync.run().await;
    assert!(sync.fakes.store.all_tasks().unwrap().is_empty());
    assert_eq!(sync.point().as_deref(), Some("token-2"));
    assert_eq!(sync.services.sync.status().deletes_waiting, 0);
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
    sync.services.sync.run().await;
    sync.fake.answer_task("tA", Ok(Some(RemoteTask { done: true, ..task("tA", "p1", "A") })));
    sync.fake.answer_task("tB", Ok(None));
    sync.fake.answer_task("tC", Err(ExtensionError("status 500".into())));
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-2"));

    sync.services.sync.run().await;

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
    sync.services.sync.run().await;
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-2"));

    sync.services.sync.run().await;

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
    sync.services.sync.run().await;
    sync.fake.answer_task("t2", Ok(None));
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![task("t1", "p1", "Kept")], "token-9"));

    sync.services.sync.run().await;

    assert_eq!(sync.fake.asked_since(), [None, Some("token-1".to_string())]);
    assert_eq!(sync.fake.asked_ids(), ["t2"]);
    assert_eq!(sync.titles(), ["Kept"]);
}

#[tokio::test]
async fn a_removal_for_an_unknown_reason_is_asked_for_before_anything_changes() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.run().await;
    sync.fake.answer_task("t1", Err(ExtensionError("status 500".into())));
    sync.fake.answer_task("t2", Ok(Some(RemoteTask { done: true, ..task("t2", "p1", "Buy bread") })));
    sync.fake
        .read(removing("token-2", vec![("t1".into(), Removal::Unknown), ("t2".into(), Removal::Unknown)]));

    sync.services.sync.run().await;

    assert_eq!(sync.fake.asked_ids(), ["t1", "t2"]);
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
    assert!(!sync.task("Buy milk").done);
    assert!(sync.task("Buy bread").done);
}

#[tokio::test]
async fn a_project_deleted_at_the_connector_goes_after_its_tasks_and_a_task_that_is_not_linked_in_it_stays_in_none()
 {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.run().await;
    let shopping = sync.fakes.store.projects().unwrap()[0].id;
    let mine = sync.services.tasks.create_task(Some(shopping), "Mine", "", None).await.unwrap();
    assert!(matches!(mine, pa_application::port::inbound::TaskCreation::Created(_)));
    sync.fake.read(TaskChanges {
        removed_projects: vec!["p1".into()],
        removed: vec![("t1".into(), Removal::Deleted), ("t2".into(), Removal::Deleted)],
        ..changes("token-2")
    });

    sync.services.sync.run().await;

    assert!(sync.fakes.store.projects().unwrap().is_empty());
    assert_eq!(sync.titles(), ["Mine"]);
    assert_eq!(sync.task("Mine").project, None);
    assert!(sync.fakes.store.connector_projects("todoist").unwrap().is_empty());
}

#[tokio::test]
async fn every_project_of_the_connector_is_stored_by_id_and_name_whether_kept_or_not() {
    let sync = Sync::not_connected();
    let settings = ExtensionSettings {
        connected_at: Some(sync.clock.now()),
        kept: Kept::Some(vec!["p1".into()]),
        interval_minutes: 5,
    };
    sync.fakes.store.save_extension_settings("todoist", &settings).unwrap();
    sync.fake.read(everything(
        vec![project("p1", "Shopping"), project("p2", "Inbox")],
        vec![task("t1", "p1", "Buy milk"), task("t2", "p2", "Elsewhere")],
        "token-1",
    ));

    sync.services.sync.run().await;

    let stored: Vec<(String, String)> =
        sync.fakes.store.connector_projects("todoist").unwrap().into_iter().map(|p| (p.id, p.name)).collect();
    assert_eq!(stored, [("p2".into(), "Inbox".into()), ("p1".into(), "Shopping".into())]);
    assert_eq!(sync.titles(), ["Buy milk"]);
}

#[tokio::test]
async fn a_failed_read_sets_the_problem_and_a_later_read_clears_it() {
    let sync = Sync::new();
    sync.fake.fail_read("status 500");
    sync.fake.read(changes("token-1"));

    sync.services.sync.run().await;
    let failed = sync.services.sync.status();
    assert_eq!(failed.problem.as_deref(), Some("Todoist did not answer."));
    assert_eq!(failed.synced_at, None);

    sync.services.sync.run().await;
    let status = sync.services.sync.status();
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

    sync.services.sync.run().await;

    assert_eq!(sync.titles(), ["Plan the trip"]);
    assert_eq!(sync.subtasks(), pairs(&[("Plan the trip", "Pack"), ("Plan the trip", "Book the train")]));
    let subtask = sync.fakes.store.all_subtasks().unwrap().remove(0);
    assert_eq!(subtask.link, Some(Link { connector: "todoist".into(), external_id: "t-pack".into() }));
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

    sync.services.sync.run().await;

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
    sync.services.sync.run().await;
    sync.fake.read(TaskChanges {
        tasks: vec![under("t-train", "t-plan", "Book the train")],
        ..changes("token-2")
    });

    sync.services.sync.run().await;

    assert_eq!(sync.subtasks(), pairs(&[("Plan the trip", "Pack"), ("Plan the trip", "Book the train")]));
    assert!(sync.fake.asked_ids().is_empty());
}

#[tokio::test]
async fn a_sub_task_under_a_local_subtask_goes_to_that_subtasks_task() {
    let sync = Sync::new();
    plan_with_pack(&sync);
    sync.services.sync.run().await;
    sync.fake.read(TaskChanges { tasks: vec![under("t-shoes", "t-pack", "Shoes")], ..changes("token-2") });

    sync.services.sync.run().await;

    assert_eq!(sync.subtasks(), pairs(&[("Plan the trip", "Pack"), ("Plan the trip", "Shoes")]));
}

#[tokio::test]
async fn a_parent_that_is_not_local_and_not_in_the_read_is_asked_for_by_id() {
    let sync = Sync::new();
    sync.fake.read(everything(vec![project("p1", "Holiday")], vec![], "token-1"));
    sync.services.sync.run().await;
    sync.fake.answer_task("t-plan", Ok(Some(task("t-plan", "p1", "Plan the trip"))));
    sync.fake.read(TaskChanges { tasks: vec![under("t-pack", "t-plan", "Pack")], ..changes("token-2") });

    sync.services.sync.run().await;

    assert_eq!(sync.fake.asked_ids(), ["t-plan"]);
    assert_eq!(sync.titles(), ["Plan the trip"]);
    assert_eq!(sync.subtasks(), pairs(&[("Plan the trip", "Pack")]));
}

#[tokio::test]
async fn a_parent_that_is_gone_makes_the_sub_task_a_task_and_one_that_cannot_be_asked_fails_the_sync() {
    let sync = Sync::new();
    sync.fake.read(everything(vec![project("p1", "Holiday")], vec![], "token-1"));
    sync.services.sync.run().await;
    sync.fake.answer_task("t-gone", Ok(None));
    sync.fake.answer_task("t-down", Err(ExtensionError("status 500".into())));
    sync.fake.read(TaskChanges { tasks: vec![under("t-a", "t-gone", "Orphan")], ..changes("token-2") });
    sync.fake.read(TaskChanges { tasks: vec![under("t-b", "t-down", "Unsure")], ..changes("token-3") });

    sync.services.sync.run().await;
    assert_eq!(sync.titles(), ["Orphan"]);
    sync.services.sync.run().await;

    assert_eq!(sync.titles(), ["Orphan"]);
    assert_eq!(sync.point().as_deref(), Some("token-2"));
    assert!(sync.services.sync.status().problem.is_some());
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
    sync.services.sync.run().await;
    sync.fake.read(removing(
        "token-2",
        vec![("t-pack".into(), Removal::Completed), ("t-train".into(), Removal::Deleted)],
    ));

    sync.services.sync.run().await;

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
    sync.services.sync.run().await;
    let before = sync.fakes.store.all_tasks().unwrap();
    sync.fake.read(TaskChanges { projects: vec![archived("p1", "Shopping", true)], ..changes("token-2") });

    sync.services.sync.run().await;

    let projects = sync.fakes.store.projects().unwrap();
    assert!(projects[0].archived);
    assert_eq!(sync.fakes.store.all_tasks().unwrap(), before);
}

#[tokio::test]
async fn in_a_read_of_everything_the_tasks_of_an_archived_project_are_not_asked_for() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.run().await;
    // The archived mark comes with the same read that leaves its tasks out, and also from an earlier read.
    sync.fake.read(everything(vec![archived("p1", "Shopping", true)], vec![], "token-2"));
    sync.fake.read(everything(vec![], vec![], "token-3"));

    sync.services.sync.run().await;
    sync.services.sync.run().await;

    assert_eq!(sync.fake.asked_ids(), Vec::<String>::new());
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
}

#[tokio::test]
async fn a_project_brought_back_at_the_connector_is_not_archived_and_the_next_sync_reads_everything() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.run().await;
    sync.fake.read(TaskChanges { projects: vec![archived("p1", "Shopping", true)], ..changes("token-2") });
    sync.services.sync.run().await;
    sync.fake.read(TaskChanges { projects: vec![archived("p1", "Shopping", false)], ..changes("token-3") });
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk")],
        "token-4",
    ));

    sync.services.sync.run().await;
    assert!(!sync.fakes.store.projects().unwrap()[0].archived);
    sync.services.sync.run().await;

    assert_eq!(sync.fake.asked_since().last(), Some(&None));
}
