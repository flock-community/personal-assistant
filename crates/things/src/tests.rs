use std::cell::RefCell;

use crate::{
    Error, List, MoveTarget, NewProject, NewToDo, Runner, Things, ToDoChange, TodosFilter,
    client::{
        SCRIPT_ADD_PROJECT, SCRIPT_ADD_TODO, SCRIPT_AREAS, SCRIPT_CANCEL, SCRIPT_COMPLETE, SCRIPT_DELETE,
        SCRIPT_LIST, SCRIPT_MOVE_TO, SCRIPT_OPEN_SNAPSHOT, SCRIPT_PROJECT, SCRIPT_PROJECTS, SCRIPT_REOPEN,
        SCRIPT_TAGS, SCRIPT_TODO, SCRIPT_TODOS, SCRIPT_UPDATE_TODO,
    },
    types::{AreaRef, ProjectRef, Snapshot, Status, When},
};
use chrono::NaiveDate;

struct FakeRunner {
    calls: RefCell<Vec<(String, Vec<String>)>>,
    response: String,
}

impl FakeRunner {
    fn new(response: &str) -> Self {
        Self { calls: RefCell::new(vec![]), response: response.to_owned() }
    }

    fn last_call(&self) -> (String, Vec<String>) {
        self.calls.borrow().last().unwrap().clone()
    }

    fn last_arg_json(&self) -> serde_json::Value {
        let (_, args) = self.last_call();
        serde_json::from_str(&args[0]).unwrap()
    }
}

impl Runner for FakeRunner {
    fn run(&self, script: &str, args: &[String]) -> Result<String, Error> {
        self.calls.borrow_mut().push((script.to_owned(), args.to_vec()));
        Ok(self.response.clone())
    }
}

fn sample_todo_json() -> &'static str {
    r#"{
        "id": "ABC123",
        "title": "Buy milk",
        "notes": "2 litres",
        "status": "open",
        "activation_date": null,
        "due_date": "2024-12-31",
        "tags": ["shopping"],
        "project": {"id": "P1", "name": "Groceries"},
        "area": null,
        "creation_date": "2024-01-01",
        "modification_date": "2024-06-01",
        "completion_date": null
    }"#
}

fn sample_todo_list_json() -> String {
    format!("[{}]", sample_todo_json())
}

fn sample_project_json() -> &'static str {
    r#"{
        "id": "PRJ1",
        "title": "My Project",
        "notes": "",
        "status": "open",
        "activation_date": null,
        "due_date": null,
        "tags": [],
        "area": {"id": "AR1", "name": "Work"},
        "creation_date": "2024-01-01",
        "modification_date": "2024-06-01",
        "completion_date": null
    }"#
}

#[test]
fn list_sends_correct_script_and_list_name() {
    let runner = FakeRunner::new(&sample_todo_list_json());
    let client = Things::new(runner);
    let _ = client.list(List::Today);
    let (script, args) = client.runner.last_call();
    assert!(std::ptr::eq(script.as_str(), SCRIPT_LIST) || script == SCRIPT_LIST);
    let arg: serde_json::Value = serde_json::from_str(&args[0]).unwrap();
    assert_eq!(arg["list"], "Today");
}

#[test]
fn list_inbox_sends_inbox() {
    let runner = FakeRunner::new(&sample_todo_list_json());
    let client = Things::new(runner);
    let _ = client.list(List::Inbox);
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["list"], "Inbox");
}

#[test]
fn todos_project_filter() {
    let runner = FakeRunner::new(&sample_todo_list_json());
    let client = Things::new(runner);
    let _ = client.todos(TodosFilter::ProjectId("P42".into()));
    let (script, _) = client.runner.last_call();
    assert_eq!(script, SCRIPT_TODOS);
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["project_id"], "P42");
}

#[test]
fn todos_area_filter() {
    let runner = FakeRunner::new(&sample_todo_list_json());
    let client = Things::new(runner);
    let _ = client.todos(TodosFilter::AreaId("A1".into()));
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["area_id"], "A1");
}

#[test]
fn todos_tag_filter() {
    let runner = FakeRunner::new(&sample_todo_list_json());
    let client = Things::new(runner);
    let _ = client.todos(TodosFilter::Tag("work".into()));
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["tag"], "work");
}

#[test]
fn projects_uses_correct_script() {
    let runner = FakeRunner::new(&format!("[{}]", sample_project_json()));
    let client = Things::new(runner);
    let _ = client.projects();
    let (script, _) = client.runner.last_call();
    assert_eq!(script, SCRIPT_PROJECTS);
}

#[test]
fn areas_uses_correct_script() {
    let runner = FakeRunner::new(r#"[{"id":"A1","name":"Work","tags":["foo"]}]"#);
    let client = Things::new(runner);
    let items = client.areas().unwrap();
    let (script, _) = client.runner.last_call();
    assert_eq!(script, SCRIPT_AREAS);
    assert_eq!(items[0].id, "A1");
    assert_eq!(items[0].tags, ["foo"]);
}

#[test]
fn tags_uses_correct_script() {
    let runner = FakeRunner::new(r#"["work","home"]"#);
    let client = Things::new(runner);
    let tags = client.tags().unwrap();
    let (script, _) = client.runner.last_call();
    assert_eq!(script, SCRIPT_TAGS);
    assert_eq!(tags, ["work", "home"]);
}

#[test]
fn todo_sends_id() {
    let runner = FakeRunner::new(sample_todo_json());
    let client = Things::new(runner);
    let _ = client.todo("ABC123");
    let (script, _) = client.runner.last_call();
    assert_eq!(script, SCRIPT_TODO);
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["id"], "ABC123");
}

#[test]
fn project_sends_id() {
    let runner = FakeRunner::new(sample_project_json());
    let client = Things::new(runner);
    let _ = client.project("PRJ1");
    let (script, _) = client.runner.last_call();
    assert_eq!(script, SCRIPT_PROJECT);
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["id"], "PRJ1");
}

#[test]
fn add_todo_title_with_special_chars_not_interpolated() {
    let tricky_title = r#"hello "world" \ newline
"); app.delete("#;
    let runner = FakeRunner::new(sample_todo_json());
    let client = Things::new(runner);
    let _ = client.add_todo(NewToDo { title: tricky_title.to_owned(), ..Default::default() });
    let (script, _) = client.runner.last_call();
    assert_eq!(script, SCRIPT_ADD_TODO);
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["title"].as_str().unwrap(), tricky_title);
}

#[test]
fn add_todo_sends_all_fields() {
    let runner = FakeRunner::new(sample_todo_json());
    let client = Things::new(runner);
    let deadline = NaiveDate::from_ymd_opt(2025, 3, 15).unwrap();
    let _ = client.add_todo(NewToDo {
        title: "Buy milk".into(),
        notes: Some("2 litres".into()),
        when: Some(When::Today),
        deadline: Some(deadline),
        tags: vec!["shopping".into()],
        project_id: Some("P1".into()),
        area_id: None,
    });
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["title"], "Buy milk");
    assert_eq!(arg["notes"], "2 litres");
    assert_eq!(arg["when"], "today");
    assert_eq!(arg["deadline"], "2025-03-15");
    assert_eq!(arg["tags"][0], "shopping");
    assert_eq!(arg["project_id"], "P1");
}

#[test]
fn add_project_sends_all_fields() {
    let runner = FakeRunner::new(sample_project_json());
    let client = Things::new(runner);
    let _ = client.add_project(NewProject {
        title: "My Project".into(),
        notes: Some("details".into()),
        when: Some(When::Someday),
        deadline: None,
        tags: vec!["work".into()],
        area_id: Some("AR1".into()),
    });
    let (script, _) = client.runner.last_call();
    assert_eq!(script, SCRIPT_ADD_PROJECT);
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["title"], "My Project");
    assert_eq!(arg["when"], "someday");
    assert_eq!(arg["area_id"], "AR1");
}

#[test]
fn update_todo_sends_changed_fields_only() {
    let runner = FakeRunner::new(sample_todo_json());
    let client = Things::new(runner);
    let _ =
        client.update_todo("ABC123", ToDoChange { title: Some("New title".into()), ..Default::default() });
    let (script, _) = client.runner.last_call();
    assert_eq!(script, SCRIPT_UPDATE_TODO);
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["id"], "ABC123");
    assert_eq!(arg["title"], "New title");
    assert!(arg.get("notes").is_none());
}

#[test]
fn complete_sends_id() {
    let runner = FakeRunner::new(r#"{"ok":true}"#);
    let client = Things::new(runner);
    let _ = client.complete("ABC123");
    let (script, _) = client.runner.last_call();
    assert_eq!(script, SCRIPT_COMPLETE);
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["id"], "ABC123");
}

#[test]
fn cancel_sends_id() {
    let runner = FakeRunner::new(r#"{"ok":true}"#);
    let client = Things::new(runner);
    let _ = client.cancel("T1");
    let (script, _) = client.runner.last_call();
    assert_eq!(script, SCRIPT_CANCEL);
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["id"], "T1");
}

#[test]
fn reopen_sends_id() {
    let runner = FakeRunner::new(r#"{"ok":true}"#);
    let client = Things::new(runner);
    let _ = client.reopen("T1");
    let (script, _) = client.runner.last_call();
    assert_eq!(script, SCRIPT_REOPEN);
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["id"], "T1");
}

#[test]
fn delete_sends_id() {
    let runner = FakeRunner::new(r#"{"ok":true}"#);
    let client = Things::new(runner);
    let _ = client.delete("T1");
    let (script, _) = client.runner.last_call();
    assert_eq!(script, SCRIPT_DELETE);
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["id"], "T1");
}

#[test]
fn move_to_list_sends_list_name() {
    let runner = FakeRunner::new(r#"{"ok":true}"#);
    let client = Things::new(runner);
    let _ = client.move_to("T1", MoveTarget::List(List::Someday));
    let (script, _) = client.runner.last_call();
    assert_eq!(script, SCRIPT_MOVE_TO);
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["list"], "Someday");
    assert_eq!(arg["id"], "T1");
}

#[test]
fn move_to_project_sends_project_id() {
    let runner = FakeRunner::new(r#"{"ok":true}"#);
    let client = Things::new(runner);
    let _ = client.move_to("T1", MoveTarget::ProjectId("P99".into()));
    let arg = client.runner.last_arg_json();
    assert_eq!(arg["project_id"], "P99");
}

#[test]
fn parses_todo_with_all_optional_fields_null() {
    let json = r#"{
        "id": "X",
        "title": "Task",
        "notes": "",
        "status": "open",
        "activation_date": null,
        "due_date": null,
        "tags": [],
        "project": null,
        "area": null,
        "creation_date": "2024-01-01",
        "modification_date": "2024-01-01",
        "completion_date": null
    }"#;
    let runner = FakeRunner::new(json);
    let client = Things::new(runner);
    let todo = client.todo("X").unwrap();
    assert_eq!(todo.project, None);
    assert_eq!(todo.area, None);
    assert_eq!(todo.activation_date, None);
    assert_eq!(todo.due_date, None);
    assert_eq!(todo.completion_date, None);
    assert_eq!(todo.tags, Vec::<String>::new());
}

#[test]
fn parses_todo_with_project_and_dates() {
    let runner = FakeRunner::new(sample_todo_json());
    let client = Things::new(runner);
    let todo = client.todo("ABC123").unwrap();
    assert_eq!(todo.id, "ABC123");
    assert_eq!(todo.status, Status::Open);
    assert_eq!(todo.due_date, NaiveDate::from_ymd_opt(2024, 12, 31));
    assert_eq!(todo.project, Some(ProjectRef { id: "P1".into(), name: "Groceries".into() }));
    assert_eq!(todo.tags, ["shopping"]);
}

#[test]
fn parses_project_with_area() {
    let runner = FakeRunner::new(sample_project_json());
    let client = Things::new(runner);
    let proj = client.project("PRJ1").unwrap();
    assert_eq!(proj.id, "PRJ1");
    assert_eq!(proj.area, Some(AreaRef { id: "AR1".into(), name: "Work".into() }));
}

#[test]
fn parses_completed_and_canceled_status() {
    let json_completed = r#"[{"id":"A","title":"T","notes":"","status":"completed","activation_date":null,"due_date":null,"tags":[],"project":null,"area":null,"creation_date":"2024-01-01","modification_date":"2024-01-01","completion_date":"2024-06-15"}]"#;
    let runner = FakeRunner::new(json_completed);
    let client = Things::new(runner);
    let items = client.list(List::Logbook).unwrap();
    assert_eq!(items[0].status, Status::Completed);
    assert_eq!(items[0].completion_date, NaiveDate::from_ymd_opt(2024, 6, 15));
}

#[test]
fn error_mapping_permission_denied() {
    let stderr = "execution error: Things3 got an error from System Events: osascript is not allowed assistive access (-1743)";
    assert!(matches!(crate::classify_stderr(stderr), Error::PermissionDenied));
}

#[test]
fn error_mapping_things_not_running() {
    let stderr = "execution error: Application isn't running. (-600)";
    assert!(matches!(crate::classify_stderr(stderr), Error::ThingsNotRunning));
}

#[test]
fn error_mapping_not_found() {
    let stderr = "execution error: Things3 got an error: Can't get object with id \"XYZ\". (-1728)";
    assert!(matches!(crate::classify_stderr(stderr), Error::NotFound(_)));
}

#[test]
fn error_mapping_not_found_in_another_system_language() {
    let stderr = "execution error: Error: Error: Object kan niet worden opgevraagd. (-1728)";
    assert!(matches!(crate::classify_stderr(stderr), Error::NotFound(_)));
}

#[test]
fn error_mapping_generic_script_error() {
    let stderr = "execution error: some unknown error (42)";
    assert!(matches!(crate::classify_stderr(stderr), Error::Script(_)));
}

#[test]
fn no_script_contains_interpolation() {
    let scripts = [
        include_str!("../scripts/serialize.js"),
        include_str!("../scripts/place.js"),
        include_str!("../scripts/list.js"),
        include_str!("../scripts/todos.js"),
        include_str!("../scripts/projects.js"),
        include_str!("../scripts/areas.js"),
        include_str!("../scripts/tags.js"),
        include_str!("../scripts/todo.js"),
        include_str!("../scripts/project.js"),
        include_str!("../scripts/add_todo.js"),
        include_str!("../scripts/add_project.js"),
        include_str!("../scripts/update_todo.js"),
        include_str!("../scripts/complete.js"),
        include_str!("../scripts/cancel.js"),
        include_str!("../scripts/reopen.js"),
        include_str!("../scripts/delete.js"),
        include_str!("../scripts/move_to.js"),
        include_str!("../scripts/open_snapshot.js"),
    ];
    for s in &scripts {
        assert!(!s.contains("${"), "script contains template interpolation: ..{}...", &s[..50.min(s.len())]);
        assert!(!s.contains("argv[0]+") && !s.contains("+ argv[0]"), "script concatenates argv");
    }
}

/// Things 3 answers -1700 to both: a filter on the status, and its own move command sent from JXA.
#[test]
fn no_script_uses_a_call_things_refuses() {
    for s in [
        SCRIPT_LIST,
        SCRIPT_TODOS,
        SCRIPT_OPEN_SNAPSHOT,
        SCRIPT_ADD_TODO,
        SCRIPT_ADD_PROJECT,
        SCRIPT_UPDATE_TODO,
        SCRIPT_MOVE_TO,
    ] {
        assert!(!s.contains(".whose("));
        assert!(!s.contains("app.move("));
    }
}

#[test]
fn parses_todo_without_creation_and_modification_dates() {
    let json = sample_todo_json()
        .replace(r#""creation_date": "2024-01-01""#, r#""creation_date": null"#)
        .replace(r#""modification_date": "2024-06-01""#, r#""modification_date": null"#);
    let client = Things::new(FakeRunner::new(&json));
    let todo = client.todo("ABC123").unwrap();
    assert_eq!(todo.creation_date, None);
    assert_eq!(todo.modification_date, None);
}

#[test]
fn when_date_formats_correctly() {
    let d = NaiveDate::from_ymd_opt(2025, 1, 5).unwrap();
    assert_eq!(When::Date(d).to_arg(), "2025-01-05");
}

#[test]
fn when_named_values_format_correctly() {
    assert_eq!(When::Today.to_arg(), "today");
    assert_eq!(When::Tomorrow.to_arg(), "tomorrow");
    assert_eq!(When::Evening.to_arg(), "evening");
    assert_eq!(When::Someday.to_arg(), "someday");
    assert_eq!(When::Anytime.to_arg(), "anytime");
}

#[test]
fn open_snapshot_uses_correct_script() {
    let snapshot_json = r#"{"projects":[],"todos":[]}"#;
    let runner = FakeRunner::new(snapshot_json);
    let client = Things::new(runner);
    let snap = client.open_snapshot().unwrap();
    let (script, args) = client.runner.last_call();
    assert_eq!(script, SCRIPT_OPEN_SNAPSHOT);
    assert!(args.is_empty());
    assert_eq!(snap, Snapshot { projects: Vec::new(), todos: Vec::new() });
}

#[test]
fn open_snapshot_parses_project_and_todo() {
    let json = format!(
        r#"{{"projects":[{}],"todos":[{}]}}"#,
        r#"{"id":"P1","title":"Work","notes":"","status":"open","activation_date":null,"due_date":null,"tags":[],"area":null,"creation_date":"2024-01-01","modification_date":"2024-01-01","completion_date":null}"#,
        r#"{"id":"T1","title":"Buy milk","notes":"","status":"open","activation_date":null,"due_date":null,"tags":[],"project":{"id":"P1","name":"Work"},"area":null,"creation_date":"2024-01-01","modification_date":"2024-01-01","completion_date":null,"trashed":false}"#
    );
    let runner = FakeRunner::new(&json);
    let client = Things::new(runner);
    let snap = client.open_snapshot().unwrap();
    assert_eq!(snap.projects.len(), 1);
    assert_eq!(snap.todos.len(), 1);
    assert_eq!(snap.todos[0].id, "T1");
    assert!(!snap.todos[0].trashed);
}

#[test]
fn todo_trashed_field_defaults_to_false_when_absent() {
    let json = r#"{
        "id": "X",
        "title": "Task",
        "notes": "",
        "status": "open",
        "activation_date": null,
        "due_date": null,
        "tags": [],
        "project": null,
        "area": null,
        "creation_date": "2024-01-01",
        "modification_date": "2024-01-01",
        "completion_date": null
    }"#;
    let runner = FakeRunner::new(json);
    let client = Things::new(runner);
    let todo = client.todo("X").unwrap();
    assert!(!todo.trashed);
}

#[test]
fn todo_trashed_field_true_when_present() {
    let json = r#"{
        "id": "X",
        "title": "Task",
        "notes": "",
        "status": "open",
        "activation_date": null,
        "due_date": null,
        "tags": [],
        "project": null,
        "area": null,
        "creation_date": "2024-01-01",
        "modification_date": "2024-01-01",
        "completion_date": null,
        "trashed": true
    }"#;
    let runner = FakeRunner::new(json);
    let client = Things::new(runner);
    let todo = client.todo("X").unwrap();
    assert!(todo.trashed);
}

#[cfg(target_os = "macos")]
#[test]
#[ignore]
fn smoke_test_against_real_things() {
    let client = Things::new(crate::Osascript);
    let items = client.list(List::Today).unwrap();
    println!("Today: {} items", items.len());
}
