mod support;

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Utc};
use pa_application::port::inbound::{SyncChange, TaskSync, Tasks};
use pa_application::port::outbound::{Clock, DisclosureStore, ExtensionError, SyncStore, TaskStore};
use pa_application::service::TaskTaint;
use pa_application::service::{Ports, Services};
use pa_application::testing::{FakeTaskExtension, Fakes};
use pa_domain::connector::{ApprovalChoice, ToolCall};
use pa_domain::context::TokenCounter;
use pa_domain::model::ApprovalId;
use pa_domain::tasks::{
    Author, CONSENT_VERSION, Completion, Consent, ExtensionSettings, Kept, Link, PendingChange,
    RemoteProject, RemoteTask, Removal, TaskChanges, Unkept,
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

    fn on(fakes: Fakes) -> Self {
        let clock = Arc::new(TestClock(Mutex::new("2026-11-19T08:00:00Z".parse().unwrap())));
        let ports = Ports { clock: clock.clone(), ..fakes.ports() };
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
    assert_eq!(
        projects[0].link,
        Some(Link { connector: "todoist".into(), external_id: "p1".into(), pending: false })
    );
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
        consent: None,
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
    assert_eq!(
        subtask.link,
        Some(Link { connector: "todoist".into(), external_id: "t-pack".into(), pending: false })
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
async fn a_parent_that_is_gone_makes_the_sub_task_a_task() {
    let sync = Sync::new();
    sync.fake.read(everything(vec![project("p1", "Holiday")], vec![], "token-1"));
    sync.services.sync.run().await;
    sync.fake.answer_task("t-gone", Ok(None));
    sync.fake.read(TaskChanges { tasks: vec![under("t-a", "t-gone", "Orphan")], ..changes("token-2") });

    sync.services.sync.run().await;

    assert_eq!(sync.titles(), ["Orphan"]);
    assert_eq!(sync.point().as_deref(), Some("token-2"));
}

#[tokio::test]
async fn a_sub_task_whose_parent_cannot_be_asked_is_skipped_the_rest_is_applied_and_the_point_stays() {
    let sync = Sync::new();
    sync.fake.read(everything(vec![project("p1", "Holiday")], vec![], "token-1"));
    sync.services.sync.run().await;
    sync.fake.answer_task("t-down", Err(ExtensionError("status 500".into())));
    let delta = TaskChanges {
        tasks: vec![under("t-b", "t-down", "Unsure"), task("t-ok", "p1", "Fine")],
        ..changes("token-2")
    };
    sync.fake.read(delta.clone());
    sync.fake.read(delta);

    sync.services.sync.run().await;

    assert_eq!(sync.titles(), ["Fine"]);
    assert_eq!(sync.point().as_deref(), Some("token-1"));
    // The same delta is read again, and it is harmless to apply twice.
    sync.fake.answer_task("t-down", Ok(Some(task("t-down", "p1", "Down"))));
    sync.services.sync.run().await;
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
    sync.services.sync.run().await;
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-2"));
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-2"));

    sync.services.sync.run().await;

    assert_eq!(sync.fakes.store.all_tasks().unwrap().len(), 10);
    assert_eq!(sync.point(), None);
    sync.services.sync.run().await;
    assert!(sync.fakes.store.all_tasks().unwrap().is_empty());
    assert_eq!(sync.point().as_deref(), Some("token-2"));
    assert_eq!(sync.fake.asked_since(), [None, Some("token-1".to_string()), None]);
}

#[tokio::test]
async fn ids_that_keep_answering_an_error_do_not_keep_the_ones_after_them_from_being_asked() {
    let sync = Sync::new();
    let ids = sixty_open(&sync);
    sync.services.sync.run().await;
    for id in &ids[..50] {
        sync.fake.answer_task(id, Err(ExtensionError("status 403".into())));
    }
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-2"));
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-2"));

    sync.services.sync.run().await;
    sync.services.sync.run().await;

    assert_eq!(sync.fakes.store.all_tasks().unwrap().len(), 50);
}

#[tokio::test]
async fn of_130_ids_the_first_120_always_failing_the_last_10_are_asked_by_the_third_sync() {
    let sync = Sync::new();
    let ids: Vec<String> = (0..130).map(|n| format!("t{n}")).collect();
    let tasks = ids.iter().map(|id| task(id, "p1", id)).collect();
    sync.fake.read(everything(vec![project("p1", "Shopping")], tasks, "token-1"));
    sync.services.sync.run().await;
    for (n, id) in ids.iter().enumerate() {
        let answer = if n < 120 { Err(ExtensionError("status 403".into())) } else { Ok(None) };
        sync.fake.answer_task(id, answer);
    }
    for _ in 0..3 {
        sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-2"));
        sync.services.sync.run().await;
    }

    assert_eq!(sync.fakes.store.all_tasks().unwrap().len(), 120);
}

#[tokio::test]
async fn a_token_the_extension_refuses_is_named_and_any_other_failure_is_not_answered() {
    let sync = Sync::new();
    for (failure, shown) in [
        ("status 401", "Todoist refused the token."),
        ("status 403", "Todoist refused the token."),
        ("status 500", "Todoist did not answer."),
    ] {
        sync.fake.fail_read(failure);
        sync.services.sync.run().await;
        assert_eq!(sync.services.sync.status().problem.as_deref(), Some(shown), "{failure}");
    }
}

#[tokio::test]
async fn a_sync_requested_during_a_sync_keeps_running_true_until_the_second_one_ends() {
    let sync = Sync::new();
    first_read(&sync);
    let hold = sync.fake.hold_next_read();
    let syncing = sync.services.clone();
    let first = tokio::spawn(async move { syncing.sync.run().await });
    hold.started.notified().await;
    sync.services.sync.notice();

    hold.released.notify_one();
    first.await.unwrap();

    assert!(sync.services.sync.status().running);
    sync.services.sync.woken().await;
    first_read(&sync);
    sync.services.sync.run().await;
    assert!(!sync.services.sync.status().running);
}

#[tokio::test]
async fn removals_for_an_unknown_reason_beyond_one_syncs_asks_clear_the_point_too() {
    let sync = Sync::new();
    let ids = sixty_open(&sync);
    sync.services.sync.run().await;
    sync.fake.read(removing("token-2", ids.iter().map(|id| (id.clone(), Removal::Unknown)).collect()));
    sync.fake.read(everything(vec![project("p1", "Shopping")], vec![], "token-3"));

    sync.services.sync.run().await;
    assert_eq!(sync.fakes.store.all_tasks().unwrap().len(), 10);
    assert_eq!(sync.point(), None);
    sync.services.sync.run().await;

    assert!(sync.fakes.store.all_tasks().unwrap().is_empty());
}

#[tokio::test]
async fn a_sub_task_that_becomes_top_level_takes_its_own_sub_tasks_along_when_only_it_is_delivered() {
    let sync = Sync::new();
    nested(&sync).await;
    sync.fake.read(TaskChanges { tasks: vec![task("t-x", "p1", "X")], ..changes("token-2") });

    sync.services.sync.run().await;

    assert_eq!(sync.titles(), ["P", "Q", "X"]);
    assert_eq!(sync.subtasks(), pairs(&[("X", "Y"), ("X", "Z")]));
}

#[tokio::test]
async fn a_sub_task_that_moves_under_another_top_level_task_takes_its_own_sub_tasks_along() {
    let sync = Sync::new();
    nested(&sync).await;
    sync.fake.read(TaskChanges { tasks: vec![under("t-x", "t-q", "X")], ..changes("token-2") });

    sync.services.sync.run().await;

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
    sync.services.sync.run().await;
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

    let change = sync.services.sync.connect().await.unwrap();

    assert_eq!(change, SyncChange::NoToken);
    assert_eq!(sync.fakes.store.extension_settings("todoist").unwrap(), ExtensionSettings::default());
    let view = sync.services.sync.view().await.unwrap();
    assert!(!view.token_set);
}

#[tokio::test]
async fn connecting_stores_the_answer_and_starts_a_sync_that_keeps_nothing_and_lists_the_projects() {
    let sync = Sync::not_connected();
    shopping_and_inbox(&sync);

    let SyncChange::Saved(answered) = sync.services.sync.connect().await.unwrap() else {
        panic!("not saved")
    };
    assert!(answered.status.running);
    assert_eq!(answered.status.synced_at, None);
    sync.services.sync.run().await;
    let view = sync.services.sync.view().await.unwrap();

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
    sync.services.sync.connect().await.unwrap();
    sync.services.sync.run().await;
    shopping_and_inbox(&sync);

    sync.services.sync.save(keeping(&["p1"]), 5, None).await.unwrap();

    sync.services.sync.run().await;

    assert_eq!(sync.titles(), ["Buy milk"]);
    let projects: Vec<String> = sync.fakes.store.projects().unwrap().into_iter().map(|p| p.title).collect();
    assert_eq!(projects, ["Shopping List"]);
}

#[tokio::test]
async fn each_chosen_project_is_a_local_project_and_keeping_all_takes_a_project_created_later() {
    let sync = Sync::not_connected();
    shopping_and_inbox(&sync);
    sync.services.sync.connect().await.unwrap();
    sync.services.sync.run().await;
    shopping_and_inbox(&sync);
    sync.services.sync.save(keeping(&["p1", "p2"]), 5, None).await.unwrap();
    sync.services.sync.run().await;
    assert_eq!(sync.fakes.store.projects().unwrap().len(), 2);

    shopping_and_inbox(&sync);
    sync.services.sync.save(Kept::All, 5, None).await.unwrap();
    sync.services.sync.run().await;
    sync.fake.read(TaskChanges {
        projects: vec![project("p3", "Garden")],
        tasks: vec![task("t3", "p3", "Mow")],
        ..changes("token-2")
    });
    sync.services.sync.run().await;

    let projects: Vec<String> = sync.fakes.store.projects().unwrap().into_iter().map(|p| p.title).collect();
    assert_eq!(projects, ["Shopping List", "Inbox", "Garden"]);
}

#[tokio::test]
async fn the_inbox_is_kept_like_any_other_project() {
    let sync = Sync::not_connected();
    shopping_and_inbox(&sync);
    sync.services.sync.connect().await.unwrap();
    sync.services.sync.run().await;
    shopping_and_inbox(&sync);

    sync.services.sync.save(keeping(&["p2"]), 5, None).await.unwrap();

    sync.services.sync.run().await;

    assert_eq!(sync.titles(), ["Water the plants"]);
    assert_eq!(sync.fakes.store.projects().unwrap()[0].title, "Inbox");
}

#[tokio::test]
async fn saving_the_settings_reads_everything_again_so_the_tasks_of_a_newly_chosen_project_come_in() {
    let sync = Sync::not_connected();
    shopping_and_inbox(&sync);
    sync.services.sync.connect().await.unwrap();
    sync.services.sync.run().await;
    assert_eq!(sync.point().as_deref(), Some("token-1"));
    shopping_and_inbox(&sync);

    sync.services.sync.save(keeping(&["p1"]), 5, None).await.unwrap();

    sync.services.sync.run().await;

    assert_eq!(sync.fake.asked_since().last(), Some(&None));
    assert_eq!(sync.titles(), ["Buy milk"]);
}

#[tokio::test]
async fn a_task_moved_at_the_connector_to_a_project_that_is_not_kept_loses_its_link_and_stays() {
    let sync = Sync::not_connected();
    shopping_and_inbox(&sync);
    sync.services.sync.connect().await.unwrap();
    sync.services.sync.run().await;
    shopping_and_inbox(&sync);
    sync.services.sync.save(keeping(&["p1"]), 5, None).await.unwrap();
    sync.services.sync.run().await;
    sync.fake.read(TaskChanges { tasks: vec![task("t1", "p2", "Buy milk")], ..changes("token-2") });

    sync.services.sync.run().await;

    let milk = sync.task("Buy milk");
    assert_eq!(milk.link, None);
    assert_eq!(sync.fakes.store.all_tasks().unwrap().len(), 1);
}

#[tokio::test]
async fn after_a_disconnect_no_sync_asks_the_extension_and_the_linked_tasks_stay() {
    let sync = Sync::new();
    first_read(&sync);
    sync.services.sync.run().await;

    let view = sync.services.sync.disconnect().await.unwrap();
    sync.services.sync.run().await;
    sync.advance(60);
    sync.services.sync.run_if_due().await;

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
    sync.services.sync.save(Kept::All, 15, None).await.unwrap();
    sync.services.sync.run().await;
    assert_eq!(sync.fake.asked_since().len(), 1);

    sync.advance(5);
    sync.services.sync.run_if_due().await;
    assert_eq!(sync.fake.asked_since().len(), 1);
    sync.advance(10);
    sync.services.sync.run_if_due().await;
    assert_eq!(sync.fake.asked_since().len(), 2);
}

#[tokio::test]
async fn an_interval_outside_one_minute_to_one_day_is_refused_and_so_is_a_save_while_not_connected() {
    let sync = Sync::new();
    for minutes in [0, 1441] {
        assert_eq!(sync.services.sync.save(Kept::All, minutes, None).await.unwrap(), SyncChange::Invalid);
    }
    assert_eq!(sync.fakes.store.extension_settings("todoist").unwrap().interval_minutes, 5);
    for minutes in [1, 1440] {
        assert!(matches!(
            sync.services.sync.save(Kept::All, minutes, None).await.unwrap(),
            SyncChange::Saved(_)
        ));
    }
    let not_connected = Sync::not_connected();
    assert_eq!(not_connected.services.sync.save(Kept::All, 5, None).await.unwrap(), SyncChange::NotConnected);
}

/// Connected, with "Shopping List" kept: "Buy milk" is a Linked Task in a linked Project.
async fn keeping_shopping() -> Sync {
    let sync = Sync::not_connected();
    shopping_and_inbox(&sync);
    sync.services.sync.connect().await.unwrap();
    sync.services.sync.run().await;
    shopping_and_inbox(&sync);
    sync.services.sync.save(keeping(&["p1"]), 5, None).await.unwrap();
    sync.services.sync.run().await;
    sync
}

#[tokio::test]
async fn dropping_a_project_with_no_answer_saves_nothing_and_asks_for_the_choice() {
    let sync = keeping_shopping().await;
    let before = sync.fakes.store.extension_settings("todoist").unwrap();

    let change = sync.services.sync.save(keeping(&["p2"]), 30, None).await.unwrap();

    assert_eq!(change, SyncChange::ChoiceNeeded);
    assert_eq!(sync.fakes.store.extension_settings("todoist").unwrap(), before);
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

    sync.services.sync.save(keeping(&["p2"]), 5, Some(Unkept::Keep)).await.unwrap();

    sync.services.sync.run().await;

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
    sync.services.sync.connect().await.unwrap();
    sync.services.sync.run().await;
    sync.fake.read(everything(vec![project("p1", "Shopping List")], tasks(60), "token-2"));
    sync.services.sync.save(keeping(&["p1"]), 5, None).await.unwrap();
    sync.services.sync.run().await;
    assert_eq!(sync.fakes.store.all_tasks().unwrap().len(), 60);
    sync.fake.read(everything(vec![project("p1", "Shopping List")], vec![], "token-3"));

    sync.services.sync.save(keeping(&[]), 5, Some(Unkept::Remove)).await.unwrap();

    sync.services.sync.run().await;

    assert!(sync.fakes.store.all_tasks().unwrap().is_empty());
    assert!(sync.fakes.store.projects().unwrap().is_empty());
    assert_eq!(sync.fake.asked_ids(), Vec::<String>::new());
}

#[tokio::test]
async fn neither_answer_asks_the_extension_for_anything_but_the_read() {
    for answer in [Unkept::Keep, Unkept::Remove] {
        let sync = keeping_shopping().await;
        sync.fake.read(everything(vec![project("p1", "Shopping List")], vec![], "token-2"));

        sync.services.sync.save(keeping(&[]), 5, Some(answer)).await.unwrap();

        sync.services.sync.run().await;

        assert_eq!(sync.fake.asked_since(), [None, None, None]);
        assert!(sync.fake.asked_ids().is_empty());
    }
}

#[tokio::test]
async fn keeping_the_project_again_brings_its_tasks_in_as_new_linked_tasks_next_to_the_ones_that_stayed() {
    let sync = keeping_shopping().await;
    sync.fake.read(everything(vec![project("p1", "Shopping List")], vec![], "token-2"));
    sync.services.sync.save(keeping(&[]), 5, Some(Unkept::Keep)).await.unwrap();
    sync.services.sync.run().await;
    shopping_and_inbox(&sync);

    sync.services.sync.save(keeping(&["p1"]), 5, None).await.unwrap();

    sync.services.sync.run().await;

    let tasks = sync.fakes.store.all_tasks().unwrap();
    assert_eq!(
        tasks.iter().map(|t| (t.title.as_str(), t.link.is_some())).collect::<Vec<_>>(),
        [("Buy milk", false), ("Buy milk", true)]
    );
    let projects = sync.fakes.store.projects().unwrap();
    assert_eq!(
        projects.iter().map(|p| (p.title.as_str(), p.link.is_some())).collect::<Vec<_>>(),
        [("Shopping List", false), ("Shopping List (Todoist)", true)]
    );
    assert_eq!(tasks[1].project, Some(projects[1].id));
}

#[tokio::test]
async fn dropping_a_project_that_was_never_brought_in_needs_no_answer() {
    let sync = Sync::not_connected();
    shopping_and_inbox(&sync);
    sync.services.sync.connect().await.unwrap();
    sync.services.sync.run().await;
    // The Sync that follows the choice fails, so no local Project comes of it.
    sync.fake.fail_read("status 500");
    sync.services.sync.save(keeping(&["p1"]), 5, None).await.unwrap();
    sync.services.sync.run().await;
    assert!(sync.fakes.store.projects().unwrap().is_empty());
    sync.fake.fail_read("status 500");

    let change = sync.services.sync.save(keeping(&[]), 5, None).await.unwrap();

    assert!(matches!(change, SyncChange::Saved(_)));
}

#[tokio::test]
async fn saving_and_running_now_answer_while_a_read_is_under_way_and_the_read_made_for_the_old_settings_applies_nothing()
 {
    let sync = Sync::new();
    first_read(&sync);
    let hold = sync.fake.hold_next_read();
    let syncing = sync.services.clone();
    let under_way = tokio::spawn(async move { syncing.sync.run().await });
    hold.started.notified().await;

    let saved =
        within_five_seconds(sync.services.sync.save(keeping(&["p1"]), 10, None)).await.expect("save waited");
    assert!(matches!(saved.unwrap(), SyncChange::Saved(_)));
    let view = within_five_seconds(sync.services.sync.run_now()).await.expect("run now waited").unwrap();
    assert!(view.status.running);
    hold.released.notify_one();
    under_way.await.unwrap();

    assert!(sync.titles().is_empty());
    assert_eq!(sync.point(), None);
    // The save asked for a Sync: the one that was woken reads again with the new settings.
    sync.services.sync.woken().await;
    first_read(&sync);
    sync.services.sync.run().await;
    assert_eq!(sync.titles(), ["Buy milk", "Buy bread"]);
}

// The user's changes to Linked Tasks reach the Connector (ADR 0049).

/// Connected as the page leaves it, with the Linked Tasks "Buy milk" (with the linked Subtask "Oat") and "Buy bread".
async fn with_milk_and_bread() -> Sync {
    let sync = Sync::new();
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk"), under("s1", "t1", "Oat"), task("t2", "p1", "Buy bread")],
        "token-1",
    ));
    sync.services.sync.run().await;
    sync
}

fn done_at_todoist(id: &str, title: &str) -> Completion {
    Completion { task: RemoteTask { done: true, ..task(id, "p1", title) }, next: None }
}

impl Sync {
    fn id_of(&self, title: &str) -> pa_domain::model::TaskId {
        self.task(title).id
    }

    fn waiting(&self) -> Vec<(String, bool)> {
        self.fakes.store.pending_changes().unwrap().into_iter().map(|c| (c.external_id, c.done)).collect()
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
    let seen: Vec<_> =
        stored.iter().map(|c| (c.connector.as_str(), c.external_id.as_str(), c.done, c.author)).collect();
    assert_eq!(seen, [("todoist", "s1", true, Author::User), ("todoist", "t1", true, Author::User)]);
    assert!(stored.iter().all(|c| c.made_at == sync.clock.now() && c.key.len() == 36));
    assert_ne!(stored[0].key, stored[1].key);
    let listed = sync.services.tasks.all_tasks().await.unwrap();
    let pending =
        |title: &str| listed.iter().find(|t| t.title == title).unwrap().link.as_ref().unwrap().pending;
    assert!(pending("Buy milk") && !pending("Buy bread"));
    assert!(sync.services.tasks.all_subtasks().await.unwrap()[0].link.as_ref().unwrap().pending);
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
    assert!(!last[0].done);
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
    sync.fake.complete_with(Ok(Some(done_at_todoist("s1", "Oat"))));
    sync.fake.complete_with(Ok(Some(done_at_todoist("t1", "Buy milk"))));
    // A failed read does not keep the sends from happening: they come first.
    sync.fake.fail_read("status 500");

    sync.services.sync.run().await;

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
    let approval = sync.fakes.store.extension_settings("todoist").unwrap().consent.unwrap().id;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    // The call fails, and the Disclosure is there all the same: it is written before the call.
    sync.fake.complete_with(Err(ExtensionError("timed out".into())));
    sync.fake.fail_read("status 500");

    sync.services.sync.run().await;

    let [disclosure] = &sync.disclosed()[..] else { panic!("{:?}", sync.disclosed()) };
    assert_eq!((disclosure.session_id.clone(), disclosure.reply_id), (None, None));
    assert_eq!((disclosure.connector.as_str(), disclosure.tool.as_str()), ("todoist", "complete"));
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

    sync.services.sync.run().await;

    // The read ran: its task came in, and the point moved. The change waits.
    assert!(sync.titles().contains(&"Buy eggs".to_string()));
    assert_eq!(sync.point().as_deref(), Some("token-2"));
    assert_eq!(sync.waiting(), [("t2".to_string(), true)]);
    assert_eq!(sync.services.sync.status().problem, None);

    sync.fake.complete_with(Ok(Some(done_at_todoist("t2", "Buy bread"))));
    sync.fake.read(changes("token-3"));
    sync.services.sync.run().await;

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
    // Todoist still has it open, and changed its title.
    sync.fake.read(TaskChanges { tasks: vec![task("t2", "p1", "Buy rye bread")], ..changes("token-2") });

    sync.services.sync.run().await;

    let bread = sync.task("Buy rye bread");
    assert!(bread.done, "the read took the done mark back");
    assert_eq!(sync.waiting(), [("t2".to_string(), true)]);
}

#[tokio::test]
async fn a_read_that_says_completed_does_not_undo_a_reopen_that_is_waiting() {
    let sync = with_milk_and_bread().await;
    let bread = sync.id_of("Buy bread");
    sync.fakes.store.complete_linked("todoist", "t2").unwrap();
    sync.services.tasks.set_task_done(bread, false).await.unwrap();
    sync.fake.complete_with(Err(ExtensionError("timed out".into())));
    sync.fake.read(removing("token-2", vec![("t2".into(), Removal::Completed)]));

    sync.services.sync.run().await;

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
    sync.services.sync.run().await;
    let ticked =
        sync.services.tasks.set_task_done(sync.id_of("Water the plants"), true).await.unwrap().unwrap();
    assert!(ticked.done, "the user sees it done until the send");
    sync.fake.complete_with(Ok(Some(Completion {
        task: RemoteTask { due: "2026-11-21".parse().ok(), ..repeating },
        next: Some(task("t9", "p1", "Next one")),
    })));
    sync.fake.read(changes("token-2"));

    sync.services.sync.run().await;

    let water = sync.task("Water the plants");
    assert_eq!(
        (water.done, water.due, water.repeats.as_deref()),
        (false, "2026-11-21".parse().ok(), Some("every day"))
    );
    assert_eq!(sync.titles(), ["Water the plants", "Next one"]);
    assert!(sync.waiting().is_empty());
}

#[tokio::test]
async fn a_task_the_user_completed_here_that_is_gone_at_todoist_stays_as_a_local_task_without_its_link() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    sync.fake.complete_with(Ok(None));
    sync.fake.read(changes("token-2"));

    sync.services.sync.run().await;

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

    sync.services.sync.run().await;

    let bread = sync.task("Buy bread");
    assert!(bread.done && bread.link.is_none());
    assert!(sync.waiting().is_empty());
}

#[tokio::test]
async fn nothing_is_sent_under_an_answer_to_the_first_text_and_the_change_goes_when_the_user_confirms() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();

    // An answer given when the dialog said "nothing at Todoist": connected, but it covers no send.
    let old = ExtensionSettings {
        connected_at: Some(sync.clock.now()),
        consent: None,
        kept: Kept::All,
        interval_minutes: 5,
    };
    sync.fakes.store.save_extension_settings("todoist", &old).unwrap();
    sync.fake.read(changes("token-2"));
    sync.services.sync.run().await;
    assert!(sync.fake.completed().is_empty());
    assert!(sync.disclosed().is_empty());
    assert_eq!(sync.waiting(), [("t2".to_string(), true)]);
    assert!(sync.services.sync.view().await.unwrap().settings.approves_changes().is_none());

    // The user confirms the new text: the same answer is asked again, and the change goes.
    sync.services.sync.connect().await.unwrap();
    assert_eq!(
        sync.fakes.store.extension_settings("todoist").unwrap().consent.map(|c| c.version),
        Some(CONSENT_VERSION)
    );
    sync.fake.complete_with(Ok(Some(done_at_todoist("t2", "Buy bread"))));
    sync.fake.read(changes("token-3"));
    sync.services.sync.run().await;
    assert_eq!(sync.fake.completed().len(), 1);
    assert!(sync.waiting().is_empty());
}

#[tokio::test]
async fn disconnecting_removes_the_stored_changes_keeps_the_items_as_they_are_and_nothing_is_sent_after_a_reconnect()
 {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();

    sync.services.sync.disconnect().await.unwrap();

    assert!(sync.waiting().is_empty());
    assert!(sync.task("Buy bread").done);
    assert_eq!(sync.point(), None, "the next read after a reconnect is of everything");
    sync.services.sync.run().await;
    sync.services.sync.connect().await.unwrap();
    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk"), task("t2", "p1", "Buy bread")],
        "token-2",
    ));
    sync.services.sync.run().await;
    assert!(sync.fake.completed().is_empty());
    assert!(!sync.task("Buy bread").done, "the read after the reconnect puts Todoist's state back");
}

#[tokio::test]
async fn a_disconnect_during_a_sync_stops_the_sends_after_the_one_under_way() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy milk"), true).await.unwrap();
    let store = sync.fakes.store.clone();
    sync.fake.during_complete(move || {
        let settings =
            ExtensionSettings { connected_at: None, ..store.extension_settings("todoist").unwrap() };
        store.save_extension_settings("todoist", &settings).unwrap();
    });
    sync.fake.complete_with(Ok(Some(done_at_todoist("s1", "Oat"))));
    sync.fake.read(changes("token-2"));

    sync.services.sync.run().await;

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
        store.add_change(&PendingChange { done: false, key: "new-key".into(), ..old }).unwrap();
    });
    sync.fake.complete_with(Ok(Some(done_at_todoist("s1", "Oat"))));
    sync.fake.read(changes("token-2"));

    sync.services.sync.run().await;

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
        sync.services.sync.run().await;
    }
}

#[tokio::test]
async fn a_change_that_fails_three_times_is_not_sent_again_and_the_settings_page_says_so() {
    let sync = with_milk_and_bread().await;
    assert_eq!(sync.services.sync.view().await.unwrap().status.problem, None);

    failing_sends(&sync, 3).await;
    // The fourth Sync reads nothing about the item: the change stays, unsent.
    sync.fake.read(changes("token-4"));
    sync.services.sync.run().await;

    assert_eq!(sync.fake.completed().len(), 3);
    assert_eq!(sync.disclosed().len(), 3, "no fourth Disclosure");
    assert_eq!(sync.waiting(), [("t2".to_string(), true)]);
    assert_eq!(
        sync.services.sync.view().await.unwrap().status.problem.as_deref(),
        Some("A change could not be sent to Todoist.")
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
        sync.services.sync.run().await;
    }

    assert_eq!(
        sync.services.sync.view().await.unwrap().status.problem.as_deref(),
        Some("2 changes could not be sent to Todoist.")
    );
}

#[tokio::test]
async fn a_stopped_change_is_removed_when_a_later_read_names_its_item_and_the_item_follows_todoist() {
    let sync = with_milk_and_bread().await;
    failing_sends(&sync, 3).await;
    assert!(sync.task("Buy bread").done);

    sync.fake.read(everything(
        vec![project("p1", "Shopping")],
        vec![task("t1", "p1", "Buy milk"), task("t2", "p1", "Buy bread")],
        "token-4",
    ));
    sync.services.sync.run().await;

    assert!(!sync.task("Buy bread").done);
    assert!(sync.waiting().is_empty());
    assert_eq!(sync.services.sync.view().await.unwrap().status.problem, None);
    assert_eq!(sync.fake.completed().len(), 3);
}

#[tokio::test]
async fn the_user_changing_a_stopped_item_again_stores_a_new_change_with_no_attempts() {
    let sync = with_milk_and_bread().await;
    failing_sends(&sync, 3).await;

    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), false).await.unwrap();

    let [change] = &sync.fakes.store.pending_changes().unwrap()[..] else { panic!() };
    assert_eq!((change.done, change.attempts, change.stopped()), (false, 0, false));
    assert_eq!(sync.services.sync.view().await.unwrap().status.problem, None);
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
    assert_eq!((again.done, again.key.as_str(), again.attempts), (true, first.as_str(), 0));
    sync.fake.complete_with(Ok(Some(done_at_todoist("t2", "Buy bread"))));
    sync.fake.read(changes("token-9"));
    sync.services.sync.run().await;
    assert_eq!(sync.fake.completed()[1], ("t2".to_string(), true, first));
}

#[tokio::test]
async fn a_change_for_an_item_whose_project_is_no_longer_kept_is_dropped_and_not_sent() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    let settings = ExtensionSettings {
        kept: keeping(&["p9"]),
        ..sync.fakes.store.extension_settings("todoist").unwrap()
    };
    sync.fakes.store.save_extension_settings("todoist", &settings).unwrap();
    sync.fake.read(changes("token-2"));

    sync.services.sync.run().await;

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
    sync.services.sync.run().await;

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
        let told = sync.services.tasks.answer(ask(arguments), TaskTaint::None).await.unwrap();
        assert!(told.result.starts_with("Not changed"), "{}", told.result);
    }
    assert!(sync.waiting().is_empty());
    assert!(!sync.task("Buy bread").done);

    // Later tickets store a change of the model's and ask the user first; this one never sends it.
    sync.fakes
        .store
        .add_change(&PendingChange {
            connector: "todoist".into(),
            external_id: "t2".into(),
            done: true,
            key: "model-key".into(),
            author: Author::Model,
            made_at: sync.clock.now(),
            attempts: 0,
            tried: None,
        })
        .unwrap();
    sync.fake.read(changes("token-2"));
    sync.services.sync.run().await;
    assert!(sync.fake.completed().is_empty());
    assert_eq!(sync.waiting(), [("t2".to_string(), true)]);
}

#[tokio::test]
async fn a_change_whose_item_is_no_longer_linked_is_dropped_and_sent_to_no_one() {
    let sync = with_milk_and_bread().await;
    sync.services.tasks.set_task_done(sync.id_of("Buy bread"), true).await.unwrap();
    sync.fakes.store.unlink_linked("todoist", "t2").unwrap();
    sync.fake.read(changes("token-2"));

    sync.services.sync.run().await;

    assert!(sync.fake.completed().is_empty());
    assert!(sync.waiting().is_empty());
}

#[tokio::test]
async fn connecting_stores_the_version_of_the_text_and_an_approval_id_that_a_new_answer_replaces() {
    let sync = Sync::not_connected();

    sync.services.sync.connect().await.unwrap();
    let first = sync.fakes.store.extension_settings("todoist").unwrap().consent.unwrap();
    sync.services.sync.connect().await.unwrap();
    let second = sync.fakes.store.extension_settings("todoist").unwrap().consent.unwrap();

    assert_eq!((first.version, second.version), (CONSENT_VERSION, CONSENT_VERSION));
    assert_ne!(first.id, second.id);
}

fn within_five_seconds<T>(
    work: impl std::future::Future<Output = T>,
) -> tokio::time::Timeout<impl std::future::Future<Output = T>> {
    tokio::time::timeout(std::time::Duration::from_secs(5), work)
}
