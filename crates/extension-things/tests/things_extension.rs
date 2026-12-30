use std::sync::{Arc, Mutex};

use pa_application::port::outbound::{ExtensionStorage, ExtensionStore, TaskExtension};
use pa_application::testing::InMemoryStore;
use pa_domain::tasks::{TaskChange, Was};
use pa_extension_things::{INBOX_PROJECT_ID, ThingsExtension, description};
use things::{Error as ThingsError, Runner};

struct FakeRunner {
    calls: Mutex<Vec<(String, Vec<String>)>>,
    responses: Mutex<Vec<Result<String, ThingsError>>>,
}

impl FakeRunner {
    fn with(responses: Vec<Result<String, ThingsError>>) -> Self {
        Self { calls: Mutex::new(Vec::new()), responses: Mutex::new(responses) }
    }

    fn one(response: Result<String, ThingsError>) -> Self {
        Self::with(vec![response])
    }

    fn ok(body: &str) -> Self {
        Self::one(Ok(body.to_owned()))
    }
}

impl Runner for FakeRunner {
    fn run(&self, script: &str, args: &[String]) -> Result<String, ThingsError> {
        self.calls.lock().unwrap().push((script.to_owned(), args.to_vec()));
        let mut responses = self.responses.lock().unwrap();
        if responses.is_empty() { Ok("[]".into()) } else { responses.remove(0) }
    }
}

unsafe impl Send for FakeRunner {}
unsafe impl Sync for FakeRunner {}

fn test_storage() -> ExtensionStorage {
    let store: Arc<dyn ExtensionStore> = Arc::new(InMemoryStore::default());
    ExtensionStorage::new(store, "things")
}

fn ext(runner: FakeRunner) -> ThingsExtension<FakeRunner> {
    ThingsExtension::new(runner, test_storage())
}

const KEY: &str = "test-key-1234";

fn todo_json(id: &str, title: &str, project_id: Option<&str>, status: &str, due: Option<&str>) -> String {
    let project = match project_id {
        Some(pid) => format!(r#"{{"id":"{pid}","name":"Project {pid}"}}"#),
        None => "null".into(),
    };
    let due_str = match due {
        Some(d) => format!(r#""{d}""#),
        None => "null".into(),
    };
    format!(
        r#"{{"id":"{id}","title":"{title}","notes":"","status":"{status}","activation_date":null,"due_date":{due_str},"tags":[],"project":{project},"area":null,"creation_date":"2024-01-01","modification_date":"2024-01-01","completion_date":null,"trashed":false}}"#
    )
}

fn project_json(id: &str, name: &str, status: &str) -> String {
    format!(
        r#"{{"id":"{id}","title":"{name}","notes":"","status":"{status}","activation_date":null,"due_date":null,"tags":[],"area":null,"creation_date":"2024-01-01","modification_date":"2024-01-01","completion_date":null}}"#
    )
}

fn snapshot_json(projects: &[String], todos: &[String]) -> String {
    format!(r#"{{"projects":[{}],"todos":[{}]}}"#, projects.join(","), todos.join(","))
}

// ---- changes() tests ----

#[tokio::test]
async fn changes_always_returns_everything_true_with_a_fixed_point() {
    let runner = FakeRunner::one(Ok(snapshot_json(&[], &[])));
    let ext = ext(runner);

    let changes = ext.changes(None).await.unwrap();

    assert!(changes.everything);
    assert_eq!(changes.next, "all");
    assert!(changes.removed.is_empty());
    assert!(changes.removed_projects.is_empty());
}

#[tokio::test]
async fn changes_includes_inbox_project_always_first() {
    let runner = FakeRunner::one(Ok(snapshot_json(&[project_json("P1", "Work", "open")], &[])));
    let ext = ext(runner);

    let changes = ext.changes(None).await.unwrap();

    let ids: Vec<&str> = changes.projects.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids[0], INBOX_PROJECT_ID);
    assert!(ids.contains(&"P1"));
}

#[tokio::test]
async fn changes_maps_open_project_as_not_archived_and_completed_as_archived() {
    let runner = FakeRunner::one(Ok(snapshot_json(
        &[project_json("P1", "Active", "open"), project_json("P2", "Done", "completed")],
        &[],
    )));
    let ext = ext(runner);

    let changes = ext.changes(None).await.unwrap();

    let p1 = changes.projects.iter().find(|p| p.id == "P1").unwrap();
    let p2 = changes.projects.iter().find(|p| p.id == "P2").unwrap();
    assert!(!p1.archived);
    assert!(p2.archived);
}

#[tokio::test]
async fn changes_maps_inbox_todos_to_inbox_project() {
    let runner = FakeRunner::one(Ok(snapshot_json(&[], &[todo_json("T1", "Buy milk", None, "open", None)])));
    let ext = ext(runner);

    let changes = ext.changes(None).await.unwrap();

    let task = changes.tasks.iter().find(|t| t.id == "T1").unwrap();
    assert_eq!(task.project_id, INBOX_PROJECT_ID);
    assert!(!task.done);
}

#[tokio::test]
async fn changes_maps_project_todo_to_its_project() {
    let runner = FakeRunner::one(Ok(snapshot_json(
        &[project_json("P1", "Work", "open")],
        &[todo_json("T2", "Task in P1", Some("P1"), "open", None)],
    )));
    let ext = ext(runner);

    let changes = ext.changes(None).await.unwrap();

    let task = changes.tasks.iter().find(|t| t.id == "T2").unwrap();
    assert_eq!(task.project_id, "P1");
}

#[tokio::test]
async fn changes_maps_due_date() {
    let runner =
        FakeRunner::one(Ok(snapshot_json(&[], &[todo_json("T1", "Task", None, "open", Some("2026-12-31"))])));
    let ext = ext(runner);

    let changes = ext.changes(None).await.unwrap();

    use chrono::NaiveDate;
    let task = &changes.tasks[0];
    assert_eq!(task.due, NaiveDate::from_ymd_opt(2026, 12, 31));
}

#[tokio::test]
async fn changes_no_repeats_and_no_parent() {
    let runner = FakeRunner::one(Ok(snapshot_json(&[], &[todo_json("T1", "Task", None, "open", None)])));
    let ext = ext(runner);

    let changes = ext.changes(None).await.unwrap();

    let task = &changes.tasks[0];
    assert_eq!(task.repeats, None);
    assert_eq!(task.parent, None);
}

#[tokio::test]
async fn changes_since_is_ignored_always_returns_everything() {
    let runner = FakeRunner::one(Ok(snapshot_json(&[], &[])));
    let ext = ext(runner);

    let changes = ext.changes(Some("old-point")).await.unwrap();

    assert!(changes.everything);
}

// ---- task() tests ----

#[tokio::test]
async fn task_returns_the_todo_by_id() {
    let runner = FakeRunner::ok(&todo_json("T1", "Buy milk", Some("P1"), "open", None));
    let ext = ext(runner);

    let result = ext.task("T1").await.unwrap();

    let task = result.unwrap();
    assert_eq!(task.id, "T1");
    assert_eq!(task.title, "Buy milk");
    assert_eq!(task.project_id, "P1");
}

#[tokio::test]
async fn task_returns_none_when_not_found() {
    let runner = FakeRunner::one(Err(ThingsError::NotFound("not found".into())));
    let ext = ext(runner);

    let result = ext.task("gone").await.unwrap();

    assert_eq!(result, None);
}

#[tokio::test]
async fn task_propagates_non_notfound_errors() {
    let runner = FakeRunner::one(Err(ThingsError::ThingsNotRunning));
    let ext = ext(runner);

    let result = ext.task("T1").await;

    assert!(result.is_err());
    assert!(result.unwrap_err().0.contains("not running"));
}

#[tokio::test]
async fn task_returns_none_on_trash_notfound() {
    let runner = FakeRunner::one(Err(ThingsError::NotFound("Can't get object".into())));
    let ext = ext(runner);

    let result = ext.task("trashed").await.unwrap();

    assert_eq!(result, None);
}

#[tokio::test]
async fn task_returns_none_when_trashed_field_is_true() {
    let trashed_json = r#"{"id":"T1","title":"Task","notes":"","status":"open","activation_date":null,"due_date":null,"tags":[],"project":null,"area":null,"creation_date":"2024-01-01","modification_date":"2024-01-01","completion_date":null,"trashed":true}"#;
    let runner = FakeRunner::ok(trashed_json);
    let ext = ext(runner);

    let result = ext.task("T1").await.unwrap();

    assert_eq!(result, None);
}

// ---- complete() tests ----

#[tokio::test]
async fn complete_true_calls_complete_then_reads_back() {
    let open = todo_json("T1", "Task", None, "open", None);
    let done = todo_json("T1", "Task", None, "completed", None);
    let runner = FakeRunner::with(vec![
        Ok(open),        // initial read
        Ok("{}".into()), // complete call result (ignored)
        Ok(done),        // read back
    ]);
    let ext = ext(runner);

    let result = ext.complete("T1", true, KEY).await.unwrap().unwrap();

    assert!(result.task.done);
    assert_eq!(result.next, None);
}

#[tokio::test]
async fn complete_false_calls_reopen_then_reads_back() {
    let done = todo_json("T1", "Task", None, "completed", None);
    let open = todo_json("T1", "Task", None, "open", None);
    let runner = FakeRunner::with(vec![
        Ok(done),        // initial read (already done)
        Ok("{}".into()), // reopen result (ignored)
        Ok(open),        // read back
    ]);
    let ext = ext(runner);

    let result = ext.complete("T1", false, KEY).await.unwrap().unwrap();

    assert!(!result.task.done);
}

#[tokio::test]
async fn complete_skips_write_when_already_in_right_state() {
    let done = todo_json("T1", "Task", None, "completed", None);
    let runner = FakeRunner::with(vec![
        Ok(done.clone()), // initial read (already done)
        Ok(done),         // read back (no write in between)
    ]);
    let ext = ext(runner);

    let result = ext.complete("T1", true, KEY).await.unwrap().unwrap();

    assert!(result.task.done);
}

#[tokio::test]
async fn complete_returns_none_when_task_is_not_found() {
    let runner = FakeRunner::one(Err(ThingsError::NotFound("gone".into())));
    let ext = ext(runner);

    let result = ext.complete("gone", true, KEY).await.unwrap();

    assert_eq!(result, None);
}

#[tokio::test]
async fn complete_returns_none_when_task_disappears_on_read_back() {
    let open = todo_json("T1", "Task", None, "open", None);
    let runner = FakeRunner::with(vec![Ok(open), Ok("{}".into()), Err(ThingsError::NotFound("gone".into()))]);
    let ext = ext(runner);

    let result = ext.complete("T1", true, KEY).await.unwrap();

    assert_eq!(result, None);
}

// ---- change() tests ----

fn titled(was: &str, now: &str) -> TaskChange {
    TaskChange { title: Some(Was { was: was.into(), now: now.into() }), ..TaskChange::default() }
}

#[tokio::test]
async fn change_writes_title_and_reads_back() {
    let original = todo_json("T1", "Old title", None, "open", None);
    let updated = todo_json("T1", "New title", None, "open", None);
    let runner = FakeRunner::with(vec![
        Ok(original),        // read current
        Ok(updated.clone()), // update_todo result
        Ok(updated),         // read back
    ]);
    let ext = ext(runner);

    let result = ext.change("T1", &titled("Old title", "New title"), KEY).await.unwrap().unwrap();

    assert_eq!(result.title, "New title");
}

#[tokio::test]
async fn change_skips_write_when_title_already_matches_now() {
    let already = todo_json("T1", "New title", None, "open", None);
    let runner = FakeRunner::with(vec![
        Ok(already.clone()), // read current
        Ok(already),
    ]);
    let ext = ext(runner);

    let change = titled("Old title", "New title");
    let result = ext.change("T1", &change, KEY).await.unwrap().unwrap();

    assert_eq!(result.title, "New title");
}

#[tokio::test]
async fn change_returns_none_when_task_not_found() {
    let runner = FakeRunner::one(Err(ThingsError::NotFound("gone".into())));
    let ext = ext(runner);

    let result = ext.change("gone", &titled("a", "b"), KEY).await.unwrap();

    assert_eq!(result, None);
}

#[tokio::test]
async fn change_writes_notes() {
    let original = todo_json("T1", "Task", None, "open", None);
    let updated = r#"{"id":"T1","title":"Task","notes":"new notes","status":"open","activation_date":null,"due_date":null,"tags":[],"project":null,"area":null,"creation_date":"2024-01-01","modification_date":"2024-01-01","completion_date":null,"trashed":false}"#;
    let runner = FakeRunner::with(vec![Ok(original), Ok(updated.to_owned()), Ok(updated.to_owned())]);
    let ext = ext(runner);

    let change = TaskChange {
        description: Some(Was { was: String::new(), now: "new notes".into() }),
        ..TaskChange::default()
    };
    let result = ext.change("T1", &change, KEY).await.unwrap().unwrap();

    assert_eq!(result.description, "new notes");
}

#[tokio::test]
async fn change_writes_due_date() {
    use chrono::NaiveDate;
    let original = todo_json("T1", "Task", None, "open", None);
    let updated = todo_json("T1", "Task", None, "open", Some("2026-12-31"));
    let runner = FakeRunner::with(vec![Ok(original), Ok(updated.clone()), Ok(updated)]);
    let ext = ext(runner);

    let new_due = NaiveDate::from_ymd_opt(2026, 12, 31);
    let change = TaskChange { due: Some(Was { was: None, now: new_due }), ..TaskChange::default() };
    let result = ext.change("T1", &change, KEY).await.unwrap().unwrap();

    assert_eq!(result.due, new_due);
}

// ---- create() tests ----

#[tokio::test]
async fn create_adds_a_todo_in_the_project() {
    let created = todo_json("T_new", "New task", Some("P1"), "open", None);
    let runner = FakeRunner::with(vec![
        Ok(created), // add_todo result
    ]);
    let ext = ext(runner);

    let new_task = pa_domain::tasks::NewTask {
        project_id: "P1".into(),
        parent: None,
        title: "New task".into(),
        description: String::new(),
        due: None,
    };
    let result = ext.create(&new_task, KEY).await.unwrap().unwrap();

    assert_eq!(result.id, "T_new");
    assert_eq!(result.project_id, "P1");
}

#[tokio::test]
async fn create_in_inbox_project_id_uses_inbox_list() {
    let created = todo_json("T_inbox", "Inbox task", None, "open", None);
    let runner = FakeRunner::with(vec![Ok(created)]);
    let ext = ext(runner);

    let new_task = pa_domain::tasks::NewTask {
        project_id: INBOX_PROJECT_ID.into(),
        parent: None,
        title: "Inbox task".into(),
        description: String::new(),
        due: None,
    };
    let result = ext.create(&new_task, KEY).await.unwrap().unwrap();

    assert_eq!(result.project_id, INBOX_PROJECT_ID);
}

#[tokio::test]
async fn create_returns_existing_todo_when_key_is_in_idmap() {
    let existing_json = todo_json("T_existing", "Same title", Some("P1"), "open", None);
    let runner = FakeRunner::with(vec![
        Ok(existing_json.clone()), // lookup by id from idmap
    ]);

    let store: Arc<dyn ExtensionStore> = Arc::new(InMemoryStore::default());
    let storage = ExtensionStorage::new(store, "things");
    let stored_key = KEY.to_owned();
    storage.set("idmap", &format!(r#"[["{stored_key}","T_existing"]]"#)).unwrap();

    let ext = ThingsExtension::new(runner, storage);

    let new_task = pa_domain::tasks::NewTask {
        project_id: "P1".into(),
        parent: None,
        title: "Same title".into(),
        description: String::new(),
        due: None,
    };
    let result = ext.create(&new_task, KEY).await.unwrap().unwrap();

    assert_eq!(result.id, "T_existing");
}

#[tokio::test]
async fn create_stores_key_id_after_creating() {
    let created = todo_json("T_new", "New task", Some("P1"), "open", None);
    let runner = FakeRunner::with(vec![Ok(created)]);

    let store: Arc<dyn ExtensionStore> = Arc::new(InMemoryStore::default());
    let storage = ExtensionStorage::new(Arc::clone(&store), "things");
    let ext = ThingsExtension::new(runner, storage);

    let new_task = pa_domain::tasks::NewTask {
        project_id: "P1".into(),
        parent: None,
        title: "New task".into(),
        description: String::new(),
        due: None,
    };
    ext.create(&new_task, KEY).await.unwrap().unwrap();

    let stored = store.get("things", "idmap").unwrap().unwrap();
    let map: Vec<[String; 2]> = serde_json::from_str(&stored).unwrap();
    assert!(map.iter().any(|[k, id]| k == KEY && id == "T_new"));
}

#[tokio::test]
async fn create_prunes_idmap_to_200_entries() {
    let created = todo_json("T_new", "Task", None, "open", None);
    let runner = FakeRunner::with(vec![Ok(created)]);

    let store: Arc<dyn ExtensionStore> = Arc::new(InMemoryStore::default());
    let storage = ExtensionStorage::new(Arc::clone(&store), "things");

    let big_map: Vec<[String; 2]> = (0..200usize).map(|i| [format!("key-{i}"), format!("id-{i}")]).collect();
    store.set("things", "idmap", &serde_json::to_string(&big_map).unwrap()).unwrap();

    let ext = ThingsExtension::new(runner, storage);
    let new_task = pa_domain::tasks::NewTask {
        project_id: INBOX_PROJECT_ID.into(),
        parent: None,
        title: "Task".into(),
        description: String::new(),
        due: None,
    };
    ext.create(&new_task, "new-key").await.unwrap().unwrap();

    let stored = store.get("things", "idmap").unwrap().unwrap();
    let map: Vec<[String; 2]> = serde_json::from_str(&stored).unwrap();
    assert_eq!(map.len(), 200);
    assert!(map.iter().any(|[k, _]| k == "new-key"));
    assert!(!map.iter().any(|[k, _]| k == "key-0"), "oldest entry should be pruned");
}

#[tokio::test]
async fn create_returns_none_when_project_not_found() {
    let runner = FakeRunner::with(vec![Err(ThingsError::NotFound("project not found".into()))]);
    let ext = ext(runner);

    let new_task = pa_domain::tasks::NewTask {
        project_id: "missing-project".into(),
        parent: None,
        title: "Task".into(),
        description: String::new(),
        due: None,
    };
    let result = ext.create(&new_task, KEY).await.unwrap();

    assert_eq!(result, None);
}

#[tokio::test]
async fn create_transient_lookup_error_returns_err_and_keeps_key_in_idmap() {
    let runner = FakeRunner::with(vec![Err(ThingsError::Script("timeout".into()))]);

    let store: Arc<dyn ExtensionStore> = Arc::new(InMemoryStore::default());
    let storage = ExtensionStorage::new(Arc::clone(&store), "things");
    storage.set("idmap", &format!(r#"[["{KEY}","T_existing"]]"#)).unwrap();

    let ext = ThingsExtension::new(runner, storage);

    let new_task = pa_domain::tasks::NewTask {
        project_id: INBOX_PROJECT_ID.into(),
        parent: None,
        title: "Task".into(),
        description: String::new(),
        due: None,
    };
    let result = ext.create(&new_task, KEY).await;

    assert!(result.is_err());
    let stored = store.get("things", "idmap").unwrap().unwrap();
    let map: Vec<[String; 2]> = serde_json::from_str(&stored).unwrap();
    assert!(
        map.iter().any(|[k, id]| k == KEY && id == "T_existing"),
        "key must stay in idmap on transient error"
    );
}

// ---- delete() tests ----

#[tokio::test]
async fn delete_moves_to_trash() {
    let runner = FakeRunner::with(vec![Ok("{}".into())]);
    let ext = ext(runner);

    ext.delete("T1", KEY).await.unwrap();
}

#[tokio::test]
async fn delete_succeeds_when_already_gone() {
    let runner = FakeRunner::one(Err(ThingsError::NotFound("gone".into())));
    let ext = ext(runner);

    ext.delete("gone", KEY).await.unwrap();
}

// ---- description tests ----

#[test]
fn it_describes_itself_with_id_things_and_name_things_3() {
    let desc = description();
    assert_eq!(desc.id, "things");
    assert_eq!(desc.name, "Things 3");
}

#[test]
fn it_declares_no_credential_needed() {
    let desc = description();
    assert!(desc.no_credential);
}

// ---- non-macOS error ----

#[tokio::test]
async fn on_non_macos_changes_returns_a_clear_error() {
    let runner = FakeRunner::one(Err(ThingsError::OsascriptMissing));
    let ext = ext(runner);

    let err = ext.changes(None).await.unwrap_err();

    assert!(err.0.contains("macOS"), "error was: {}", err.0);
}
