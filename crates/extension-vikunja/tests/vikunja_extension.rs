//! SPIKE: the Vikunja Extension, and the Sync service run against it, to find out whether the contract for Tasks
//! serves a Connector that only lists. The fixtures are answers of a real Vikunja v2.8.0. Findings:
//! docs/plans/second-extension-findings.md.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::NaiveDate;
use chrono_tz::Tz;
use pa_adapters::outbound::persistence::SqliteStore;
use pa_application::port::outbound::{
    ExtensionError, RegisteredExtension, SyncStore, TOKEN_KEY, TaskExtension, TaskStore,
};
use pa_application::service::{Ports, SyncService};
use pa_application::testing::{Fakes, InMemoryStore};
use pa_domain::tasks::{Completion, ExtensionSettings, Kept, NewTask, RemoteTask, TaskChange, TaskChanges};
use pa_extension_vikunja::{VikunjaExtension, description};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const PROJECTS: &str = include_str!("fixtures/projects.json");
const TASKS_OPEN: &str = include_str!("fixtures/tasks-open.json");
const TASKS_OPEN_LATER: &str = include_str!("fixtures/tasks-open-later.json");
const TASK_COMPLETED: &str = include_str!("fixtures/task-completed.json");
const TASK_DELETED: &str = include_str!("fixtures/task-deleted.json");
const TASK_SUBTASK: &str = include_str!("fixtures/task-subtask.json");

const AMSTERDAM: Tz = chrono_tz::Europe::Amsterdam;

fn extension(server: &MockServer) -> VikunjaExtension {
    let blocked = Arc::new(InMemoryStore::default());
    VikunjaExtension::new(&server.uri(), "tk_test", AMSTERDAM, blocked).unwrap()
}

fn answer(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_string(), "application/json")
}

async fn serves_the_fixtures(server: &MockServer, tasks: &str) {
    Mock::given(method("GET"))
        .and(path("/api/v1/projects"))
        .and(query_param("is_archived", "true"))
        .and(header("Authorization", "Bearer tk_test"))
        .respond_with(answer(PROJECTS).insert_header("x-pagination-total-pages", "1"))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/tasks"))
        .and(query_param("filter", "done = false"))
        .and(query_param("per_page", "50"))
        .and(header("Authorization", "Bearer tk_test"))
        .respond_with(answer(tasks).insert_header("x-pagination-total-pages", "1"))
        .mount(server)
        .await;
}

#[tokio::test]
async fn a_read_is_always_everything_with_the_projects_and_the_open_tasks_and_no_removed_ids() {
    let server = MockServer::start().await;
    serves_the_fixtures(&server, TASKS_OPEN).await;
    let vikunja = extension(&server);

    let changes = vikunja.changes(Some("a point Vikunja never gave")).await.unwrap();

    assert!(changes.everything);
    assert!(changes.removed.is_empty() && changes.removed_projects.is_empty());
    assert_eq!(changes.next, "");
    // The saved filter Vikunja lists as a project with a negative id is left out.
    let projects: Vec<(&str, bool)> =
        changes.projects.iter().map(|p| (p.name.as_str(), p.archived)).collect();
    assert_eq!(projects, [("Old trip", true), ("Inbox", false), ("Shopping List", false)]);
    let task = |title: &str| changes.tasks.iter().find(|t| t.title == title).unwrap();
    // 2026-11-20T23:30:00Z is the 21st in Amsterdam.
    assert_eq!(task("Buy Milk").due, NaiveDate::from_ymd_opt(2026, 11, 21));
    assert_eq!(task("Buy Milk").description, "Two litres");
    assert_eq!(task("Buy Milk").repeats, None);
    assert_eq!(task("Water the plants").repeats.as_deref(), Some("every day"));
    assert_eq!(task("Pay rent").repeats.as_deref(), Some("every month"));
    assert_eq!(task("Plan the party").due, None);
    assert_eq!(task("Order the cake").parent.as_deref(), Some(task("Plan the party").id.as_str()));
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn one_task_by_id_is_a_completed_one_a_sub_task_or_none_for_a_task_in_the_trash() {
    let server = MockServer::start().await;
    for (id, status, body) in [(20, 200, TASK_COMPLETED), (19, 200, TASK_SUBTASK), (21, 404, TASK_DELETED)] {
        Mock::given(method("GET"))
            .and(path(format!("/api/v1/tasks/{id}")))
            .respond_with(ResponseTemplate::new(status).set_body_raw(body.to_string(), "application/json"))
            .mount(&server)
            .await;
    }
    let vikunja = extension(&server);

    assert!(vikunja.task("20").await.unwrap().unwrap().done);
    assert_eq!(vikunja.task("19").await.unwrap().unwrap().parent.as_deref(), Some("18"));
    assert_eq!(vikunja.task("21").await.unwrap(), None);
    assert_eq!(vikunja.task("-3").await.unwrap_err().0, "not an id");
}

#[tokio::test]
async fn a_refused_token_is_an_error_that_names_the_status_and_not_the_token() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(401).set_body_string("bad tk_test"))
        .mount(&server)
        .await;

    let error = extension(&server).changes(None).await.unwrap_err();

    assert_eq!(error.0, "status 401");
    assert!(!error.to_string().contains("tk_test"));
}

#[test]
fn an_address_that_is_not_https_or_loopback_is_refused() {
    let blocked = Arc::new(InMemoryStore::default());
    // A Vikunja on the home network over plain http is refused by this rule.
    assert!(VikunjaExtension::new("http://192.168.1.20:3456", "t", AMSTERDAM, blocked.clone()).is_err());
    assert!(VikunjaExtension::new("https://vikunja.example", "t", AMSTERDAM, blocked.clone()).is_ok());
    assert!(VikunjaExtension::new("http://127.0.0.1:3456", "t", AMSTERDAM, blocked).is_ok());
}

// ---- The Sync service against a Vikunja that behaves as the real one was seen to ----

#[derive(Default)]
struct State {
    projects: Vec<Value>,
    tasks: Vec<Value>,
}

/// Answers as Vikunja v2.8.0 was seen to: lists in pages of 50 with the count of pages in a header; the task list
/// leaves out done tasks (the filter) and tasks of archived projects; one task by id answers also for those, and 404
/// for a task that is not there.
#[derive(Clone, Default)]
struct FakeVikunja(Arc<Mutex<State>>);

impl FakeVikunja {
    fn project(&self, id: i64, title: &str) {
        self.0.lock().unwrap().projects.push(json!({ "id": id, "title": title, "is_archived": false }));
    }

    fn task(&self, id: i64, project: i64, title: &str) {
        self.0.lock().unwrap().tasks.push(json!({
            "id": id, "project_id": project, "title": title, "description": "", "done": false,
            "due_date": "0001-01-01T00:00:00Z", "repeat_after": 0, "repeat_mode": 0, "related_tasks": null,
        }));
    }

    fn change(&self, id: i64, field: &str, value: Value) {
        let mut state = self.0.lock().unwrap();
        state.tasks.iter_mut().find(|t| t["id"] == id).unwrap()[field] = value;
    }

    fn delete(&self, id: i64) {
        self.0.lock().unwrap().tasks.retain(|t| t["id"] != id);
    }

    fn archive(&self, id: i64) {
        let mut state = self.0.lock().unwrap();
        state.projects.iter_mut().find(|p| p["id"] == id).unwrap()["is_archived"] = json!(true);
    }

    fn delete_project(&self, id: i64) {
        let mut state = self.0.lock().unwrap();
        state.projects.retain(|p| p["id"] != id);
        state.tasks.retain(|t| t["project_id"] != id);
    }
}

impl Respond for FakeVikunja {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let state = self.0.lock().unwrap();
        let path = request.url.path().trim_start_matches("/api/v1/");
        let list = match path {
            "projects" => state.projects.clone(),
            "tasks" => {
                let archived =
                    |id: &Value| state.projects.iter().any(|p| &p["id"] == id && p["is_archived"] == true);
                state
                    .tasks
                    .iter()
                    .filter(|t| t["done"] == false && !archived(&t["project_id"]))
                    .cloned()
                    .collect()
            }
            one => {
                let id: i64 = one.trim_start_matches("tasks/").parse().unwrap();
                return match state.tasks.iter().find(|t| t["id"] == id) {
                    Some(task) => ResponseTemplate::new(200).set_body_json(task),
                    None => ResponseTemplate::new(404).set_body_json(json!({ "code": 4002 })),
                };
            }
        };
        let page: usize =
            request.url.query_pairs().find(|(name, _)| name == "page").unwrap().1.parse().unwrap();
        let pages = list.len().div_ceil(50);
        let items: Vec<&Value> = list.iter().skip((page - 1) * 50).take(50).collect();
        ResponseTemplate::new(200)
            .set_body_json(items)
            .insert_header("x-pagination-total-pages", pages.to_string().as_str())
    }
}

struct World {
    vikunja: FakeVikunja,
    server: MockServer,
    store: SqliteStore,
    sync: SyncService,
    _dir: tempfile::TempDir,
}

impl World {
    /// Connected and keeping every project, over the real store.
    async fn new() -> Self {
        let vikunja = FakeVikunja::default();
        let server = MockServer::start().await;
        Mock::given(method("GET")).respond_with(vikunja.clone()).mount(&server).await;
        let dir = tempfile::TempDir::new().unwrap();
        let store = SqliteStore::open(&dir.path().join("assistant.db")).unwrap();
        let sync = service(&store, Arc::new(extension(&server)));
        Self { vikunja, server, store, sync, _dir: dir }
    }

    /// One Sync. Returns how many requests it made for a list and how many for one task.
    async fn sync(&self) -> (usize, usize) {
        let before = self.server.received_requests().await.unwrap().len();
        self.sync.run().await;
        assert_eq!(self.sync.status().problem, None);
        let requests = self.server.received_requests().await.unwrap();
        let by_id = requests[before..].iter().filter(|r| r.url.path().starts_with("/api/v1/tasks/")).count();
        (requests.len() - before - by_id, by_id)
    }

    fn open_titles(&self) -> Vec<String> {
        self.store.all_tasks().unwrap().into_iter().filter(|t| !t.done).map(|t| t.title).collect()
    }
}

fn service(store: &SqliteStore, extension: Arc<dyn TaskExtension>) -> SyncService {
    let fakes = Fakes::new();
    let registered = RegisteredExtension { description: description(), client: Some(extension) };
    let ports = Ports {
        task_extensions: vec![registered.clone()],
        sync: Arc::new(store.clone()),
        transactions: Arc::new(store.clone()),
        ..fakes.ports()
    };
    let settings = ExtensionSettings {
        connected_at: Some(ports.clock.now()),
        kept: Kept::All,
        interval_minutes: 5,
        ..ExtensionSettings::default()
    };
    // The Sync reads nothing without a stored token; the client under test has its own.
    ports.extension_storage.set("vikunja", TOKEN_KEY, "tk_test").unwrap();
    if store.extension_settings("vikunja").unwrap().connected_at.is_none() {
        store.save_extension_settings("vikunja", &settings).unwrap();
    }
    SyncService::new(&ports, &registered)
}

#[tokio::test]
async fn the_first_sync_brings_the_projects_and_tasks_of_the_fixtures_in_and_a_later_one_the_changes() {
    let server = MockServer::start().await;
    serves_the_fixtures(&server, TASKS_OPEN).await;
    for (id, status, body) in [(20, 200, TASK_COMPLETED), (21, 404, TASK_DELETED)] {
        Mock::given(method("GET"))
            .and(path(format!("/api/v1/tasks/{id}")))
            .respond_with(ResponseTemplate::new(status).set_body_raw(body.to_string(), "application/json"))
            .mount(&server)
            .await;
    }
    let dir = tempfile::TempDir::new().unwrap();
    let store = SqliteStore::open(&dir.path().join("assistant.db")).unwrap();
    let sync = service(&store, Arc::new(extension(&server)));

    sync.run().await;

    let projects = store.projects().unwrap();
    let shopping = projects.iter().find(|p| p.title == "Shopping List").unwrap();
    let link = shopping.link.as_ref().unwrap();
    assert_eq!((link.connector.as_str(), link.external_id.as_str()), ("vikunja", "6"));
    assert!(projects.iter().find(|p| p.title == "Old trip").unwrap().archived);
    let titles = |store: &SqliteStore| -> Vec<String> {
        store.all_tasks().unwrap().into_iter().filter(|t| !t.done).map(|t| t.title).collect()
    };
    assert_eq!(
        titles(&store),
        ["Buy Milk", "Water the plants", "Pay rent", "Plan the party", "Buy bread", "To be deleted"]
    );
    let subtasks = store.all_subtasks().unwrap();
    assert_eq!(subtasks.len(), 1);
    assert_eq!(subtasks[0].title, "Order the cake");
    // The point of a Connector with no point is stored as the empty text.
    assert_eq!(store.sync_point("vikunja").unwrap().as_deref(), Some(""));

    // Later: milk renamed, bread completed, one task deleted, the daily task completed (same id, a day later).
    server.reset().await;
    serves_the_fixtures(&server, TASKS_OPEN_LATER).await;
    for (id, status, body) in [(20, 200, TASK_COMPLETED), (21, 404, TASK_DELETED)] {
        Mock::given(method("GET"))
            .and(path(format!("/api/v1/tasks/{id}")))
            .respond_with(ResponseTemplate::new(status).set_body_raw(body.to_string(), "application/json"))
            .expect(1)
            .mount(&server)
            .await;
    }

    sync.run().await;

    assert_eq!(sync.status().problem, None);
    assert_eq!(titles(&store), ["Buy oat milk", "Water the plants", "Pay rent", "Plan the party"]);
    let tasks = store.all_tasks().unwrap();
    assert!(tasks.iter().find(|t| t.title == "Buy bread").unwrap().done);
    assert!(!tasks.iter().any(|t| t.title == "To be deleted"));
    let plants = tasks.iter().find(|t| t.title == "Water the plants").unwrap();
    assert_eq!((plants.due, plants.done), (NaiveDate::from_ymd_opt(2026, 11, 21), false));
    assert_eq!(plants.link.as_ref().unwrap().external_id, "16");
}

#[tokio::test]
async fn a_sync_with_nothing_changed_reads_every_list_again_and_asks_for_no_task() {
    let world = World::new().await;
    world.vikunja.project(1, "Shopping");
    world.vikunja.task(1, 1, "Buy milk");
    assert_eq!(world.sync().await, (2, 0));

    assert_eq!(world.sync().await, (2, 0));
    assert_eq!(world.open_titles(), ["Buy milk"]);
}

#[tokio::test]
async fn a_task_changed_at_the_connector_is_changed_here() {
    let world = World::new().await;
    world.vikunja.project(1, "Shopping");
    world.vikunja.task(1, 1, "Buy milk");
    world.sync().await;
    world.vikunja.change(1, "title", json!("Buy oat milk"));
    world.vikunja.change(1, "due_date", json!("2026-11-20T09:00:00Z"));

    world.sync().await;

    let tasks = world.store.all_tasks().unwrap();
    assert_eq!((tasks.len(), tasks[0].title.as_str()), (1, "Buy oat milk"));
    assert_eq!(tasks[0].due, NaiveDate::from_ymd_opt(2026, 11, 20));
}

#[tokio::test]
async fn a_task_completed_at_the_connector_is_asked_for_once_and_marked_done_here() {
    let world = World::new().await;
    world.vikunja.project(1, "Shopping");
    world.vikunja.task(1, 1, "Buy milk");
    world.sync().await;
    world.vikunja.change(1, "done", json!(true));

    assert_eq!(world.sync().await, (2, 1));
    assert!(world.store.all_tasks().unwrap()[0].done);
    // A done Task is not asked for again.
    assert_eq!(world.sync().await, (2, 0));

    // Opened again at the Connector: it is listed again and open here.
    world.vikunja.change(1, "done", json!(false));
    world.sync().await;
    assert_eq!(world.open_titles(), ["Buy milk"]);
}

#[tokio::test]
async fn a_task_deleted_at_the_connector_is_asked_for_and_deleted_here_fifty_in_one_sync() {
    let world = World::new().await;
    world.vikunja.project(1, "Shopping");
    for id in 1..=70 {
        world.vikunja.task(id, 1, &format!("Task {id}"));
    }
    world.sync().await;
    world.vikunja.delete(70);

    // One page of projects and two pages of tasks, then the one missing task by id.
    assert_eq!(world.sync().await, (3, 1));
    assert_eq!(world.open_titles().len(), 69);

    for id in 1..=60 {
        world.vikunja.delete(id);
    }
    // 60 are missing from the list: 50 are asked for and deleted, the other 10 in the next Sync.
    assert_eq!(world.sync().await, (2, 50));
    assert_eq!(world.open_titles().len(), 19);
    assert_eq!(world.sync().await, (2, 10));
    assert_eq!(world.open_titles().len(), 9);
    assert_eq!(world.sync().await, (2, 0));
}

#[tokio::test]
async fn a_repeating_task_completed_at_the_connector_keeps_its_id_and_gets_the_later_day() {
    let world = World::new().await;
    world.vikunja.project(1, "Home");
    world.vikunja.task(1, 1, "Water the plants");
    world.vikunja.change(1, "due_date", json!("2026-11-20T09:00:00Z"));
    world.vikunja.change(1, "repeat_after", json!(86_400));
    world.sync().await;
    // What Vikunja does when the task is completed there: the same id, open again, a day later.
    world.vikunja.change(1, "due_date", json!("2026-11-21T09:00:00Z"));

    assert_eq!(world.sync().await, (2, 0));

    let tasks = world.store.all_tasks().unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!((tasks[0].done, tasks[0].due), (false, NaiveDate::from_ymd_opt(2026, 11, 21)));
    assert_eq!(tasks[0].repeats.as_deref(), Some("every day"));
}

#[tokio::test]
async fn a_sub_task_relation_makes_a_subtask_and_removing_it_makes_a_task() {
    let world = World::new().await;
    world.vikunja.project(1, "Party");
    world.vikunja.task(1, 1, "Plan the party");
    world.vikunja.task(2, 1, "Order the cake");
    world.vikunja.change(2, "related_tasks", json!({ "parenttask": [{ "id": 1 }] }));

    world.sync().await;

    assert_eq!(world.open_titles(), ["Plan the party"]);
    assert_eq!(world.store.all_subtasks().unwrap()[0].title, "Order the cake");

    world.vikunja.change(2, "related_tasks", Value::Null);
    world.sync().await;
    assert_eq!(world.open_titles(), ["Plan the party", "Order the cake"]);
    assert!(world.store.all_subtasks().unwrap().is_empty());
}

#[tokio::test]
async fn an_archived_project_is_archived_here_and_its_tasks_are_kept_and_not_asked_for() {
    let world = World::new().await;
    world.vikunja.project(1, "Old trip");
    world.vikunja.task(1, 1, "Book the hotel");
    world.sync().await;
    world.vikunja.archive(1);

    // Vikunja's list leaves the tasks of an archived project out; they are not taken as deleted.
    assert_eq!(world.sync().await, (2, 0));

    assert!(world.store.projects().unwrap()[0].archived);
    assert_eq!(world.open_titles(), ["Book the hotel"]);
}

#[tokio::test]
async fn one_sync_of_a_thousand_tasks_makes_twenty_one_requests() {
    let world = World::new().await;
    world.vikunja.project(1, "Everything");
    for id in 1..=1000 {
        world.vikunja.task(id, 1, &format!("Task {id}"));
    }

    // One page of projects and twenty pages of fifty tasks, on the first Sync and on every later one.
    assert_eq!(world.sync().await, (21, 0));
    assert_eq!(world.open_titles().len(), 1000);
    assert_eq!(world.sync().await, (21, 0));
}

/// FINDING: a list-only Connector names no deleted project, and the Sync deletes a linked Project only when the
/// Extension names it in `removed_projects`. The tasks go (each answers 404); the empty Project and its name in the
/// list of projects to keep stay.
#[tokio::test]
async fn finding_a_project_deleted_at_the_connector_loses_its_tasks_here_and_stays_as_an_empty_project() {
    let world = World::new().await;
    world.vikunja.project(1, "Doomed");
    world.vikunja.task(1, 1, "In the doomed project");
    world.sync().await;
    world.vikunja.delete_project(1);

    assert_eq!(world.sync().await, (2, 1));

    assert!(world.store.all_tasks().unwrap().is_empty());
    assert_eq!(world.store.projects().unwrap().len(), 1);
    assert_eq!(world.store.connector_projects("vikunja").unwrap().len(), 1);
}

// ---- Against a real Vikunja, run by hand ----

/// Counts what the Sync asks of the Extension.
struct Counting {
    inner: VikunjaExtension,
    by_id: AtomicUsize,
}

#[async_trait]
impl TaskExtension for Counting {
    async fn changes(&self, since: Option<&str>) -> Result<TaskChanges, ExtensionError> {
        self.inner.changes(since).await
    }
    async fn task(&self, id: &str) -> Result<Option<RemoteTask>, ExtensionError> {
        self.by_id.fetch_add(1, Ordering::SeqCst);
        self.inner.task(id).await
    }
    async fn complete(&self, id: &str, done: bool, key: &str) -> Result<Option<Completion>, ExtensionError> {
        self.inner.complete(id, done, key).await
    }
    async fn change(
        &self,
        id: &str,
        change: &TaskChange,
        key: &str,
    ) -> Result<Option<RemoteTask>, ExtensionError> {
        self.inner.change(id, change, key).await
    }
    async fn create(&self, task: &NewTask, key: &str) -> Result<Option<RemoteTask>, ExtensionError> {
        self.inner.create(task, key).await
    }
    async fn delete(&self, id: &str, key: &str) -> Result<(), ExtensionError> {
        self.inner.delete(id, key).await
    }
}

/// One Sync against the Vikunja at VIKUNJA_URL with the token VIKUNJA_TOKEN, into the database at VIKUNJA_SPIKE_DB
/// (kept between runs, so a second run is a later Sync). Prints what the store holds afterwards.
#[tokio::test]
#[ignore = "needs a running Vikunja: see docs/plans/second-extension-findings.md"]
async fn live_one_sync_against_a_real_vikunja() {
    let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let blocked = Arc::new(InMemoryStore::default());
    let inner =
        VikunjaExtension::new(&var("VIKUNJA_URL"), &var("VIKUNJA_TOKEN"), AMSTERDAM, blocked).unwrap();
    let extension = Arc::new(Counting { inner, by_id: AtomicUsize::new(0) });
    let store = SqliteStore::open(std::path::Path::new(&var("VIKUNJA_SPIKE_DB"))).unwrap();
    let sync = service(&store, extension.clone());

    let started = std::time::Instant::now();
    sync.run().await;

    let status = sync.status();
    println!(
        "LIVE sync: {} ms, problem {:?}, deletes waiting {}, tasks asked by id {}",
        started.elapsed().as_millis(),
        status.problem,
        status.deletes_waiting,
        extension.by_id.load(Ordering::SeqCst)
    );
    for project in store.projects().unwrap() {
        println!("LIVE project: {} archived={} link={:?}", project.title, project.archived, project.link);
    }
    let tasks = store.all_tasks().unwrap();
    println!("LIVE tasks: {} ({} open)", tasks.len(), tasks.iter().filter(|t| !t.done).count());
    for task in tasks.iter().take(15) {
        println!(
            "LIVE task: {} done={} due={:?} repeats={:?} id={}",
            task.title,
            task.done,
            task.due,
            task.repeats,
            task.link.as_ref().map_or("-", |l| l.external_id.as_str())
        );
    }
    for subtask in store.all_subtasks().unwrap() {
        println!("LIVE subtask: {} done={}", subtask.title, subtask.done);
    }
    assert_eq!(status.problem, None);
}
