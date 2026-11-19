use std::sync::Arc;

use chrono::NaiveDate;
use pa_application::port::outbound::{ExtensionStorage, ExtensionStore, TOKEN_KEY, TaskExtension};
use pa_application::testing::InMemoryStore;
use pa_domain::tasks::{Removal, TaskChange, Was};
use pa_extension_todoist::{TodoistConfig, TodoistExtension, description};
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const EVERYTHING: &str = include_str!("fixtures/everything.json");
const CHANGES: &str = include_str!("fixtures/changes.json");
const TASK_COMPLETED: &str = include_str!("fixtures/task-completed.json");
const SUBTASKS: &str = include_str!("fixtures/subtasks.json");
const PROJECT_ARCHIVED: &str = include_str!("fixtures/project-archived.json");
const PROJECT_DELETED: &str = include_str!("fixtures/project-deleted.json");

/// The store holds the token under the key and is also the log of blocked calls.
fn extension(server: &MockServer) -> (TodoistExtension, Arc<InMemoryStore>) {
    let store = Arc::new(InMemoryStore::default());
    store.set("todoist", TOKEN_KEY, "test-token").unwrap();
    (TodoistExtension::new(&server.uri(), storage(&store), store.clone()).unwrap(), store)
}

fn storage(store: &Arc<InMemoryStore>) -> ExtensionStorage {
    ExtensionStorage::new(store.clone(), "todoist")
}

fn json(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_string(), "application/json")
}

#[tokio::test]
async fn a_first_read_asks_for_everything_with_the_token_and_returns_the_projects_and_tasks() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(header("Authorization", "Bearer test-token"))
        .and(body_string_contains("sync_token=*"))
        .and(body_string_contains("resource_types=%5B%22items%22%2C%22projects%22%5D"))
        .respond_with(json(EVERYTHING))
        .expect(1)
        .mount(&server)
        .await;
    let (todoist, _) = extension(&server);

    let changes = todoist.changes(None).await.unwrap();

    assert!(changes.everything);
    assert_eq!(changes.next, "token-1");
    let names: Vec<&str> = changes.projects.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Shopping List", "Inbox"]);
    let plants = changes.tasks.iter().find(|t| t.title == "Water the plants").unwrap();
    assert_eq!(plants.due, NaiveDate::from_ymd_opt(2026, 11, 20));
    assert_eq!(plants.repeats.as_deref(), Some("every day"));
    assert_eq!(plants.project_id, "6X7fqH39MwjmwV4q");
    assert_eq!(changes.tasks.iter().find(|t| t.title == "Buy Milk").unwrap().repeats, None);
}

#[tokio::test]
async fn it_reaches_only_its_own_origin_and_records_any_other_as_a_blocked_call() {
    let own = MockServer::start().await;
    let elsewhere = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(302).insert_header("Location", format!("{}/api/v1/sync", elsewhere.uri())),
        )
        .mount(&own)
        .await;
    Mock::given(method("POST")).respond_with(json(EVERYTHING)).expect(0).mount(&elsewhere).await;
    let (todoist, blocked) = extension(&own);

    let error = todoist.changes(None).await.unwrap_err();

    assert_eq!(error.0, "status 302");
    assert!(elsewhere.received_requests().await.unwrap().is_empty());
    assert_eq!(blocked.blocked_calls()[0].target, elsewhere.uri());
}

#[tokio::test]
async fn a_refused_token_is_that_kind_of_error_and_does_not_carry_the_token() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401).set_body_string("bad test-token"))
        .mount(&server)
        .await;
    let (todoist, _) = extension(&server);

    let error = todoist.changes(None).await.unwrap_err();

    assert!(error.is_credentials_refused());
    assert!(!error.to_string().contains("test-token"));
}

#[tokio::test]
async fn with_no_token_stored_it_sends_nothing_and_answers_that_the_credentials_are_refused() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(json(EVERYTHING)).mount(&server).await;
    let (todoist, store) = extension(&server);
    store.remove("todoist", TOKEN_KEY).unwrap();

    let error = todoist.changes(None).await.unwrap_err();

    assert!(error.is_credentials_refused());
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn the_token_is_read_from_the_storage_on_each_request() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(header("Authorization", "Bearer second"))
        .respond_with(json(EVERYTHING))
        .mount(&server)
        .await;
    let (todoist, store) = extension(&server);
    store.set("todoist", TOKEN_KEY, "second").unwrap();

    todoist.changes(None).await.unwrap();

    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_401_and_a_403_are_the_credentials_refused_and_a_500_is_not() {
    for (status, refused) in [(401, true), (403, true), (500, false)] {
        let server = MockServer::start().await;
        Mock::given(method("POST")).respond_with(ResponseTemplate::new(status)).mount(&server).await;
        let (todoist, _) = extension(&server);

        let error = todoist.changes(None).await.unwrap_err();

        assert_eq!(error.is_credentials_refused(), refused, "{status}");
    }
}

#[test]
fn an_address_that_is_not_https_or_loopback_is_refused() {
    let store = Arc::new(InMemoryStore::default());
    let new = |url: &str| TodoistExtension::new(url, storage(&store), store.clone());
    assert!(new("http://example.invalid").is_err());
    assert!(new("not an address").is_err());
    assert!(new("https://api.todoist.com").is_ok());
    assert!(new("http://127.0.0.1:8080").is_ok());
}

#[tokio::test]
async fn a_read_of_the_changes_sends_the_stored_point_and_names_a_deleted_task_and_a_completed_one() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(body_string_contains("sync_token=token-1"))
        .respond_with(json(CHANGES))
        .expect(1)
        .mount(&server)
        .await;
    let (todoist, _) = extension(&server);

    let changes = todoist.changes(Some("token-1")).await.unwrap();

    assert!(!changes.everything);
    assert_eq!(changes.next, "token-2");
    assert_eq!(changes.removed, [("6X7rfFVPjhvv84XG".to_string(), Removal::Deleted)]);
    let milk = changes.tasks.iter().find(|t| t.title == "Buy oat milk").unwrap();
    assert!(milk.done);
}

#[tokio::test]
async fn a_point_todoist_does_not_accept_is_answered_with_everything_and_the_answer_says_so() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(body_string_contains("sync_token=token-old"))
        .respond_with(json(EVERYTHING))
        .mount(&server)
        .await;
    let (todoist, _) = extension(&server);

    let changes = todoist.changes(Some("token-old")).await.unwrap();

    assert!(changes.everything);
}

#[tokio::test]
async fn a_due_time_in_a_fixed_zone_becomes_the_day_in_that_zone_and_a_floating_one_its_own_day() {
    let due = |date: &str, timezone: &str| {
        format!(
            r#"{{"full_sync":false,"sync_token":"t","items":[{{"id":"a","project_id":"p","content":"x","due":{{"date":"{date}","timezone":{timezone},"string":"","is_recurring":false}}}}]}}"#
        )
    };
    for (body, expected) in [
        (CHANGES.to_string(), NaiveDate::from_ymd_opt(2026, 11, 21)),
        (due("2026-11-21T23:30:00.000000Z", r#""Europe/Amsterdam""#), NaiveDate::from_ymd_opt(2026, 11, 22)),
        (due("2026-11-21T23:30:00", "null"), NaiveDate::from_ymd_opt(2026, 11, 21)),
        (due("2026-11-21", "null"), NaiveDate::from_ymd_opt(2026, 11, 21)),
        (due("not a day", "null"), None),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("POST")).respond_with(json(&body)).mount(&server).await;
        let (todoist, _) = extension(&server);
        let changes = todoist.changes(Some("t")).await.unwrap();
        assert_eq!(changes.tasks.last().unwrap().due, expected, "{body}");
    }
}

#[tokio::test]
async fn one_task_is_read_by_its_id_and_a_404_means_deleted() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/tasks/6X7rM8997g3RQmvh"))
        .and(header("Authorization", "Bearer test-token"))
        .respond_with(json(TASK_COMPLETED))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/tasks/gone"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/tasks/broken"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    let (todoist, _) = extension(&server);

    let found = todoist.task("6X7rM8997g3RQmvh").await.unwrap().unwrap();
    assert!(found.done);
    assert_eq!(found.title, "Buy oat milk");
    assert_eq!(todoist.task("gone").await.unwrap(), None);
    assert_eq!(todoist.task("broken").await.unwrap_err().0, "status 500");
    assert!(todoist.task("../sync").await.is_err());
}

#[tokio::test]
async fn a_deleted_project_is_named_as_removed_with_each_of_its_tasks() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(json(PROJECT_DELETED)).mount(&server).await;
    let (todoist, _) = extension(&server);

    let changes = todoist.changes(Some("token-2")).await.unwrap();

    assert_eq!(changes.removed_projects, ["6Jf8VQXxpwv56VQ7"]);
    assert!(changes.projects.is_empty());
    assert_eq!(
        changes.removed,
        [
            ("6X7rM8997g3RQmvh".to_string(), Removal::Deleted),
            ("6X8aaaaaaaaaaaaa".to_string(), Removal::Deleted)
        ]
    );
    assert!(changes.tasks.is_empty());
}

#[tokio::test]
async fn a_sub_task_names_its_parent_and_an_archived_project_is_marked() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(body_string_contains("sync_token=*"))
        .respond_with(json(SUBTASKS))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(body_string_contains("sync_token=token-4"))
        .respond_with(json(PROJECT_ARCHIVED))
        .mount(&server)
        .await;
    let (todoist, _) = extension(&server);

    let tasks = todoist.changes(None).await.unwrap().tasks;
    let parent = |title: &str| tasks.iter().find(|t| t.title == title).unwrap().parent.clone();
    assert_eq!(parent("Plan the trip"), None);
    assert_eq!(parent("Book the train").as_deref(), Some("T-plan"));
    assert_eq!(parent("Seat reservation").as_deref(), Some("T-train"));
    assert_eq!(parent("Pack").as_deref(), Some("T-plan"));
    // Siblings come in Todoist's order: Pack (1) before Book the train (2).
    let at = |title: &str| tasks.iter().position(|t| t.title == title).unwrap();
    assert!(at("Pack") < at("Book the train"));

    let archived = todoist.changes(Some("token-4")).await.unwrap();
    assert!(archived.tasks.is_empty());
    assert_eq!(archived.projects.len(), 1);
    assert!(archived.projects[0].archived);
    assert_eq!(archived.projects[0].name, "Shopping List");
}

#[tokio::test]
async fn an_answer_with_no_point_or_an_empty_one_is_unreadable_and_never_a_stored_point() {
    for body in
        [r#"{"full_sync":true,"items":[],"projects":[]}"#, r#"{"full_sync":true,"sync_token":"","items":[]}"#]
    {
        let server = MockServer::start().await;
        Mock::given(method("POST")).respond_with(json(body)).mount(&server).await;
        let (todoist, _) = extension(&server);

        let error = todoist.changes(None).await.unwrap_err();

        assert_eq!(error.0, "unreadable answer", "{body}");
    }
}

#[tokio::test]
async fn the_extension_makes_one_read_by_post_to_sync_with_two_fields_and_one_read_of_a_task_by_get() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(json(EVERYTHING)).mount(&server).await;
    Mock::given(method("GET")).respond_with(json(TASK_COMPLETED)).mount(&server).await;
    let (todoist, _) = extension(&server);

    todoist.changes(Some("token-1")).await.unwrap();
    todoist.task("6X7rM8997g3RQmvh").await.unwrap();

    let requests = server.received_requests().await.unwrap();
    let seen: Vec<(String, String)> =
        requests.iter().map(|r| (r.method.to_string(), r.url.path().into())).collect();
    assert_eq!(
        seen,
        [
            ("POST".to_string(), "/api/v1/sync".to_string()),
            ("GET".to_string(), "/api/v1/tasks/6X7rM8997g3RQmvh".to_string())
        ]
    );
    let fields: std::collections::BTreeMap<String, String> = reqwest::Url::parse(&format!(
        "http://form.invalid/?{}",
        String::from_utf8(requests[0].body.clone()).unwrap()
    ))
    .unwrap()
    .query_pairs()
    .map(|(k, v)| (k.into_owned(), v.into_owned()))
    .collect();
    assert_eq!(
        fields,
        [
            ("resource_types".to_string(), r#"["items","projects"]"#.to_string()),
            ("sync_token".to_string(), "token-1".to_string())
        ]
        .into()
    );
}

const KEY: &str = "5b0e7a52-6e1f-4d19-9a3c-0c4f0d3a7c11";

fn sent_form(request: &wiremock::Request) -> std::collections::BTreeMap<String, String> {
    reqwest::Url::parse(&format!("http://form.invalid/?{}", String::from_utf8(request.body.clone()).unwrap()))
        .unwrap()
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

fn command_ok(key: &str) -> ResponseTemplate {
    json(&format!(r#"{{"full_sync":false,"sync_token":"t","sync_status":{{"{key}":"ok"}}}}"#))
}

#[tokio::test]
async fn completing_sends_one_item_close_command_with_the_key_as_its_uuid_and_reads_the_task_back() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(header("Authorization", "Bearer test-token"))
        .respond_with(command_ok(KEY))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/tasks/6X7rM8997g3RQmvh"))
        .respond_with(json(TASK_COMPLETED))
        .mount(&server)
        .await;
    let (todoist, _) = extension(&server);

    let done = todoist.complete("6X7rM8997g3RQmvh", true, KEY).await.unwrap().unwrap();

    assert!(done.task.done);
    assert_eq!(done.next, None);
    let requests = server.received_requests().await.unwrap();
    assert_eq!(
        requests.iter().map(|r| (r.method.to_string(), r.url.path().to_string())).collect::<Vec<_>>(),
        [
            ("POST".to_string(), "/api/v1/sync".to_string()),
            ("GET".to_string(), "/api/v1/tasks/6X7rM8997g3RQmvh".to_string())
        ]
    );
    let fields = sent_form(&requests[0]);
    assert_eq!(fields.keys().collect::<Vec<_>>(), ["commands"]);
    let commands: serde_json::Value = serde_json::from_str(&fields["commands"]).unwrap();
    assert_eq!(
        commands,
        serde_json::json!([{ "type": "item_close", "uuid": KEY, "args": { "id": "6X7rM8997g3RQmvh" } }])
    );
}

#[tokio::test]
async fn reopening_sends_item_uncomplete_and_a_retry_sends_the_same_uuid() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(command_ok(KEY)).mount(&server).await;
    let open = TASK_COMPLETED.replace("\"checked\": true", "\"checked\": false");
    Mock::given(method("GET")).respond_with(json(&open)).mount(&server).await;
    let (todoist, _) = extension(&server);

    assert!(!todoist.complete("6X7rM8997g3RQmvh", false, KEY).await.unwrap().unwrap().task.done);

    // Exactly the command, then the task read back by its id.
    let requests = server.received_requests().await.unwrap();
    let sent: Vec<(&str, &str)> = requests.iter().map(|r| (r.method.as_str(), r.url.path())).collect();
    assert_eq!(sent, [("POST", "/api/v1/sync"), ("GET", "/api/v1/tasks/6X7rM8997g3RQmvh")]);
    let form = sent_form(&requests[0]);
    assert_eq!(form.keys().collect::<Vec<_>>(), ["commands"]);
    let commands: serde_json::Value = serde_json::from_str(&form["commands"]).unwrap();
    assert_eq!(
        commands,
        serde_json::json!([{ "type": "item_uncomplete", "uuid": KEY, "args": { "id": "6X7rM8997g3RQmvh" } }])
    );

    todoist.complete("6X7rM8997g3RQmvh", false, KEY).await.unwrap();
    let posts: Vec<_> = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|r| r.method.as_str() == "POST")
        .collect();
    assert_eq!(posts.len(), 2);
    assert_eq!(sent_form(&posts[0]), sent_form(&posts[1]));
}

#[tokio::test]
async fn a_repeating_task_comes_back_not_done_with_its_later_due_day_exactly_as_the_read_gives_it() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(command_ok(KEY)).mount(&server).await;
    Mock::given(method("GET"))
        .respond_with(json(
            r#"{ "id": "r1", "project_id": "p", "parent_id": null, "content": "Water the plants", "description": "",
                 "checked": false, "is_deleted": false,
                 "due": { "date": "2026-11-21", "string": "every day", "is_recurring": true } }"#,
        ))
        .mount(&server)
        .await;
    let (todoist, _) = extension(&server);

    let answer = todoist.complete("r1", true, KEY).await.unwrap().unwrap();

    assert!(!answer.task.done);
    assert_eq!(answer.task.due, NaiveDate::from_ymd_opt(2026, 11, 21));
    assert_eq!(answer.task.repeats.as_deref(), Some("every day"));
}

#[tokio::test]
async fn a_command_that_is_not_ok_fails_unless_the_task_is_already_in_the_state_asked_for() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(json(&format!(
            r#"{{"sync_token":"t","sync_status":{{"{KEY}":{{"error_code":22,"error":"Invalid argument value"}}}}}}"#
        )))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/tasks/open"))
        .respond_with(json(
            r#"{ "id": "open", "project_id": "p", "content": "x", "checked": false, "is_deleted": false }"#,
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/tasks/gone"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let (todoist, _) = extension(&server);

    assert_eq!(todoist.complete("open", true, KEY).await.unwrap_err().0, "command refused");
    assert!(!todoist.complete("open", false, KEY).await.unwrap().unwrap().task.done);
    assert_eq!(todoist.complete("gone", true, KEY).await.unwrap(), None);
}

#[tokio::test]
async fn a_status_other_than_200_on_the_command_is_an_error_and_the_task_is_not_read() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(500).set_body_string("bad test-token"))
        .mount(&server)
        .await;
    let (todoist, _) = extension(&server);

    let error = todoist.complete("6X7rM8997g3RQmvh", true, KEY).await.unwrap_err();

    assert_eq!(error.0, "status 500");
    assert!(!error.to_string().contains("test-token"));
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_429_and_a_503_with_retry_after_are_a_request_to_slow_down_and_a_503_alone_is_not() {
    for (response, slow) in [
        (ResponseTemplate::new(429), true),
        (ResponseTemplate::new(503).insert_header("Retry-After", "120"), true),
        (ResponseTemplate::new(503), false),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("POST")).respond_with(response).mount(&server).await;
        let (todoist, _) = extension(&server);

        let error = todoist.complete("6X7rM8997g3RQmvh", true, KEY).await.unwrap_err();

        assert_eq!(error.is_slow_down(), slow);
    }
}

#[tokio::test]
async fn an_id_or_a_key_that_could_change_the_request_is_refused_before_anything_is_sent() {
    let server = MockServer::start().await;
    let (todoist, _) = extension(&server);

    assert!(todoist.complete("../sync", true, KEY).await.is_err());
    assert!(todoist.complete("a", true, "k\",\"x").await.is_err());
    assert!(todoist.complete("a", true, "").await.is_err());
    assert!(server.received_requests().await.unwrap().is_empty());
}

const ITEM: &str = "6X7rM8997g3RQmvh";

fn item(due: &str) -> String {
    format!(
        r#"{{ "id": "{ITEM}", "project_id": "p", "content": "Buy milk", "description": "", "checked": false, "is_deleted": false, "due": {due} }}"#
    )
}

fn titled(title: &str) -> TaskChange {
    TaskChange { title: Some(Was { was: "Buy milk".into(), now: title.into() }), ..TaskChange::default() }
}

fn dated(day: Option<NaiveDate>) -> TaskChange {
    TaskChange { due: Some(Was { was: None, now: day }), ..TaskChange::default() }
}

fn day(y: i32, m: u32, d: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(y, m, d)
}

/// What each request was: the method and path, and for a POST the commands sent.
async fn seen(server: &MockServer) -> Vec<(String, serde_json::Value)> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| {
            let commands = if r.method == wiremock::http::Method::POST {
                serde_json::from_str(&sent_form(r)["commands"]).unwrap()
            } else {
                serde_json::Value::Null
            };
            (r.method.to_string(), commands)
        })
        .collect()
}

async fn serving(task: &str, answer: ResponseTemplate) -> (MockServer, TodoistExtension) {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(answer).mount(&server).await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/tasks/{ITEM}")))
        .respond_with(json(task))
        .mount(&server)
        .await;
    let (todoist, _) = extension(&server);
    (server, todoist)
}

#[tokio::test]
async fn a_change_sends_one_item_update_with_only_the_fields_given_and_reads_the_task_back() {
    let (server, todoist) = serving(&item("null").replace("Buy milk", "Buy oat milk"), command_ok(KEY)).await;
    let change = TaskChange {
        description: Some(Was { was: String::new(), now: "two litres".into() }),
        ..titled("Buy oat milk")
    };

    let task = todoist.change(ITEM, &change, KEY).await.unwrap().unwrap();

    assert_eq!(task.title, "Buy oat milk");
    let requests = seen(&server).await;
    assert_eq!(requests.iter().map(|(m, _)| m.as_str()).collect::<Vec<_>>(), ["POST", "GET"]);
    assert_eq!(
        requests[0].1,
        serde_json::json!([{
            "type": "item_update", "uuid": KEY,
            "args": { "id": ITEM, "content": "Buy oat milk", "description": "two litres" }
        }])
    );
    let fields = sent_form(&server.received_requests().await.unwrap()[0]);
    assert_eq!(fields.keys().collect::<Vec<_>>(), ["commands"]);
}

#[tokio::test]
async fn a_change_todoist_refuses_is_refused_unless_the_task_already_has_the_new_values() {
    let refused = json(&format!(
        r#"{{"sync_token":"t","sync_status":{{"{KEY}":{{"error_code":22,"error":"Invalid argument value"}}}}}}"#
    ));
    let (_server, todoist) = serving(&item("null"), refused).await;

    // The task holds "Buy milk": the new title is not there, the old one is.
    assert_eq!(todoist.change(ITEM, &titled("Buy oat milk"), KEY).await.unwrap_err().0, "command refused");
    let already =
        TaskChange { title: Some(Was { was: "x".into(), now: "Buy milk".into() }), ..TaskChange::default() };
    assert_eq!(todoist.change(ITEM, &already, KEY).await.unwrap().unwrap().title, "Buy milk");
}

#[tokio::test]
async fn a_change_to_a_task_that_is_gone_answers_gone() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(command_ok(KEY)).mount(&server).await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(404)).mount(&server).await;
    let (todoist, _) = extension(&server);

    assert_eq!(todoist.change(ITEM, &titled("x"), KEY).await.unwrap(), None);
    // A due day reads the task first and sends nothing for a task that is gone.
    assert_eq!(todoist.change(ITEM, &dated(day(2026, 12, 1)), KEY).await.unwrap(), None);
    assert!(seen(&server).await.iter().filter(|(m, _)| m == "POST").count() == 1);
}

#[tokio::test]
async fn a_due_day_is_sent_as_a_plain_date_for_a_task_with_no_time() {
    let (server, todoist) = serving(
        &item(r#"{ "date": "2026-11-20", "timezone": null, "string": "20 Nov", "is_recurring": false }"#),
        command_ok(KEY),
    )
    .await;

    todoist.change(ITEM, &dated(day(2026, 12, 1)), KEY).await.unwrap();

    let requests = seen(&server).await;
    assert_eq!(requests.iter().map(|(m, _)| m.as_str()).collect::<Vec<_>>(), ["GET", "POST", "GET"]);
    assert_eq!(
        requests[1].1,
        serde_json::json!([{ "type": "item_update", "uuid": KEY, "args": { "id": ITEM, "due": { "date": "2026-12-01" } } }])
    );
}

#[tokio::test]
async fn a_new_due_day_keeps_the_time_of_day_a_floating_time_has() {
    let (server, todoist) = serving(
        &item(r#"{ "date": "2026-11-20T10:30:00", "timezone": null, "string": "x", "is_recurring": false }"#),
        command_ok(KEY),
    )
    .await;

    todoist.change(ITEM, &dated(day(2026, 12, 1)), KEY).await.unwrap();

    assert_eq!(
        seen(&server).await[1].1[0]["args"]["due"],
        serde_json::json!({ "date": "2026-12-01T10:30:00" })
    );
}

#[tokio::test]
async fn a_new_due_day_keeps_the_local_time_a_time_in_a_fixed_zone_has_across_a_change_of_offset() {
    // 10:00 in Amsterdam in summer is 08:00 UTC; on 1 December the same local time is 09:00 UTC.
    let (server, todoist) = serving(
        &item(
            r#"{ "date": "2026-07-01T08:00:00.000000Z", "timezone": "Europe/Amsterdam", "string": "x", "is_recurring": false }"#,
        ),
        command_ok(KEY),
    )
    .await;

    todoist.change(ITEM, &dated(day(2026, 12, 1)), KEY).await.unwrap();

    assert_eq!(
        seen(&server).await[1].1[0]["args"]["due"],
        serde_json::json!({ "date": "2026-12-01T09:00:00Z", "timezone": "Europe/Amsterdam" })
    );
}

#[tokio::test]
async fn a_time_that_cannot_be_kept_is_left_out_and_the_task_answered_keeps_its_day_and_nothing_is_sent() {
    // 02:30 in Amsterdam does not exist on 28 March 2027; an unknown zone has no local time at all.
    for due in [
        r#"{ "date": "2026-11-20T01:30:00Z", "timezone": "Europe/Amsterdam", "is_recurring": false }"#,
        r#"{ "date": "2026-11-20T01:30:00Z", "timezone": "Nowhere/Land", "is_recurring": false }"#,
        r#"{ "date": "2026-11-20T01:30:00Z", "timezone": null, "is_recurring": false }"#,
    ] {
        let (server, todoist) = serving(&item(due), command_ok(KEY)).await;

        let task = todoist.change(ITEM, &dated(day(2027, 3, 28)), KEY).await.unwrap().unwrap();

        assert_ne!(task.due, day(2027, 3, 28), "{due}");
        assert_eq!(seen(&server).await.iter().filter(|(m, _)| m == "POST").count(), 0, "{due}");
    }
}

#[tokio::test]
async fn a_due_change_to_a_task_that_repeats_is_left_out_so_no_rule_is_removed_and_the_other_fields_are_written()
 {
    let (server, todoist) = serving(
        &item(r#"{ "date": "2026-11-20", "timezone": null, "string": "every day", "is_recurring": true }"#),
        command_ok(KEY),
    )
    .await;

    let change =
        TaskChange { title: Some(Was { was: "a".into(), now: "b".into() }), ..dated(day(2026, 12, 1)) };
    let task = todoist.change(ITEM, &change, KEY).await.unwrap().unwrap();
    assert_eq!((task.due, task.repeats.as_deref()), (day(2026, 11, 20), Some("every day")));
    let written = seen(&server).await;
    assert_eq!(written.iter().filter(|(m, _)| m == "POST").count(), 1, "{written:?}");
    let args = &written.iter().find(|(m, _)| m == "POST").unwrap().1[0]["args"];
    assert_eq!(*args, serde_json::json!({ "id": ITEM, "content": "b" }));

    // Only the due day: nothing is sent at all.
    let (server, todoist) = serving(
        &item(r#"{ "date": "2026-11-20", "timezone": null, "string": "every day", "is_recurring": true }"#),
        command_ok(KEY),
    )
    .await;
    assert!(todoist.change(ITEM, &dated(None), KEY).await.unwrap().is_some());
    let requests = seen(&server).await;
    assert!(requests.iter().all(|(m, _)| m == "GET"), "{requests:?}");
}

#[tokio::test]
async fn removing_the_due_day_sends_null() {
    let (server, todoist) = serving(
        &item(r#"{ "date": "2026-11-20", "timezone": null, "string": "20 Nov", "is_recurring": false }"#),
        command_ok(KEY),
    )
    .await;

    todoist.change(ITEM, &dated(None), KEY).await.unwrap();

    assert_eq!(
        seen(&server).await[1].1,
        serde_json::json!([{ "type": "item_update", "uuid": KEY, "args": { "id": ITEM, "due": null } }])
    );
}

#[tokio::test]
async fn an_id_or_a_key_that_could_change_a_change_is_refused_before_anything_is_sent() {
    let server = MockServer::start().await;
    let (todoist, _) = extension(&server);

    assert!(todoist.change("../sync", &titled("x"), KEY).await.is_err());
    assert!(todoist.change(ITEM, &titled("x"), "k\",\"x").await.is_err());
    assert!(todoist.change(ITEM, &titled("x"), "").await.is_err());
    assert!(server.received_requests().await.unwrap().is_empty());
}

// ---- create and delete (ADR 0049)

const CREATE_KEY: &str = "7c9e6679-7425-40de-944b-e07fc1f90ae7";

fn new_task(title: &str) -> pa_domain::tasks::NewTask {
    pa_domain::tasks::NewTask {
        project_id: "6X7fqH39MwjmwV4q".into(),
        parent: None,
        title: title.into(),
        description: String::new(),
        due: None,
    }
}

/// The temp id the extension makes of a key: the one it sent, read from the request.
fn temp_id_of(commands: &serde_json::Value) -> String {
    commands[0]["temp_id"].as_str().unwrap().to_string()
}

fn created_answer(temp_id: &str) -> ResponseTemplate {
    json(&format!(
        r#"{{"sync_token":"t","sync_status":{{"{CREATE_KEY}":"ok"}},"temp_id_mapping":{{"{temp_id}":"{ITEM}"}}}}"#
    ))
}

/// A server that answers a create with the id for the temp id it was sent, and the task by id.
async fn creating() -> (MockServer, TodoistExtension) {
    let server = MockServer::start().await;
    let temp = {
        // The extension derives the temp id from the key; ask it once to learn it.
        let probe = MockServer::start().await;
        Mock::given(method("POST")).respond_with(ResponseTemplate::new(500)).mount(&probe).await;
        let (todoist, _) = extension(&probe);
        let _ = todoist.create(&new_task("probe"), CREATE_KEY).await;
        temp_id_of(&seen(&probe).await[0].1)
    };
    Mock::given(method("POST")).respond_with(created_answer(&temp)).mount(&server).await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/tasks/{ITEM}")))
        .respond_with(json(&item("null").replace("Buy milk", "Eggs")))
        .mount(&server)
        .await;
    let (todoist, _) = extension(&server);
    (server, todoist)
}

#[tokio::test]
async fn a_create_sends_item_add_with_a_temp_id_and_reads_the_mapped_task() {
    let (server, todoist) = creating().await;

    let task = todoist.create(&new_task("Eggs"), CREATE_KEY).await.unwrap().unwrap();

    assert_eq!((task.id.as_str(), task.title.as_str()), (ITEM, "Eggs"));
    let requests = seen(&server).await;
    assert_eq!(requests.iter().map(|(m, _)| m.as_str()).collect::<Vec<_>>(), ["POST", "GET"]);
    let command = &requests[0].1[0];
    assert_eq!(command["type"], "item_add");
    assert_eq!(command["uuid"], CREATE_KEY);
    let temp = temp_id_of(&requests[0].1);
    assert_ne!(temp, CREATE_KEY, "the temp id is made from the key, not the key");
    assert_eq!(
        command["args"],
        serde_json::json!({ "content": "Eggs", "description": "", "project_id": "6X7fqH39MwjmwV4q" })
    );
    // Sending it again carries the same command, uuid and temp id included.
    todoist.create(&new_task("Eggs"), CREATE_KEY).await.unwrap();
    let again = seen(&server).await;
    assert_eq!(temp_id_of(&again[2].1), temp);
    assert_eq!(again[2].1, requests[0].1, "the whole command is the same on the retry");
}

#[tokio::test]
async fn a_create_never_sends_child_order_priority_labels_or_anything_else_but_its_values_and_places() {
    let (server, todoist) = creating().await;
    let with_everything = pa_domain::tasks::NewTask {
        parent: Some("6X7rfFVPjhvv84XG".into()),
        description: "a dozen".into(),
        due: NaiveDate::from_ymd_opt(2026, 12, 1),
        ..new_task("Eggs")
    };

    todoist.create(&with_everything, CREATE_KEY).await.unwrap();

    let requests = seen(&server).await;
    let args = requests[0].1[0]["args"].as_object().unwrap();
    let mut keys: Vec<&str> = args.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["content", "description", "due", "parent_id", "project_id"]);
    assert_eq!(args["due"], serde_json::json!({ "date": "2026-12-01" }));
    assert_eq!(args["parent_id"], "6X7rfFVPjhvv84XG");
    let command = requests[0].1[0].as_object().unwrap();
    let mut top: Vec<&str> = command.keys().map(String::as_str).collect();
    top.sort_unstable();
    assert_eq!(top, ["args", "temp_id", "type", "uuid"]);
    let fields = sent_form(&server.received_requests().await.unwrap()[0]);
    assert_eq!(fields.keys().collect::<Vec<_>>(), ["commands"]);
}

#[tokio::test]
async fn a_create_that_is_refused_is_an_error_and_one_that_names_a_missing_project_answers_none() {
    let refused = |tag: &str| {
        json(&format!(
            r#"{{"sync_token":"t","sync_status":{{"{CREATE_KEY}":{{"error_code":22,"error":"x","error_tag":"{tag}"}}}}}}"#
        ))
    };
    for (tag, expected) in
        [("INVALID_ARGUMENT_VALUE", Err("command refused")), ("PROJECT_NOT_FOUND", Ok(None))]
    {
        let server = MockServer::start().await;
        Mock::given(method("POST")).respond_with(refused(tag)).mount(&server).await;
        let (todoist, _) = extension(&server);

        let answer = todoist.create(&new_task("Eggs"), CREATE_KEY).await;

        match expected {
            Err(text) => assert_eq!(answer.unwrap_err().0, text),
            Ok(none) => assert_eq!(answer.unwrap(), none),
        }
        assert_eq!(server.received_requests().await.unwrap().len(), 1, "the task is not read");
    }
}

#[tokio::test]
async fn a_create_answered_ok_with_no_id_is_an_error_and_an_id_that_could_change_the_request_is_refused_first()
 {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(json(&format!(r#"{{"sync_token":"t","sync_status":{{"{CREATE_KEY}":"ok"}}}}"#)))
        .mount(&server)
        .await;
    let (todoist, _) = extension(&server);

    assert_eq!(todoist.create(&new_task("Eggs"), CREATE_KEY).await.unwrap_err().0, "unreadable answer");
    let before = server.received_requests().await.unwrap().len();
    let bad_project = pa_domain::tasks::NewTask { project_id: "../x".into(), ..new_task("Eggs") };
    assert!(todoist.create(&bad_project, CREATE_KEY).await.is_err());
    let bad_parent = pa_domain::tasks::NewTask { parent: Some("a b".into()), ..new_task("Eggs") };
    assert!(todoist.create(&bad_parent, CREATE_KEY).await.is_err());
    assert!(todoist.create(&new_task("Eggs"), "k\",\"x").await.is_err());
    assert_eq!(server.received_requests().await.unwrap().len(), before);
}

#[tokio::test]
async fn a_delete_sends_one_item_delete_and_a_task_already_gone_counts_as_deleted() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(command_ok(CREATE_KEY)).mount(&server).await;
    let (todoist, _) = extension(&server);

    todoist.delete(ITEM, CREATE_KEY).await.unwrap();

    let requests = seen(&server).await;
    assert_eq!(requests.len(), 1, "no read after an ok");
    assert_eq!(
        requests[0].1,
        serde_json::json!([{ "type": "item_delete", "uuid": CREATE_KEY, "args": { "id": ITEM } }])
    );
    // A retry sends the same command, uuid included.
    todoist.delete(ITEM, CREATE_KEY).await.unwrap();
    let again = seen(&server).await;
    assert_eq!(again.len(), 2);
    assert_eq!(again[1].1, requests[0].1, "the whole command is the same on the retry");
    // Not ok, and the task is gone: deleted. Not ok, and it is there: refused.
    let refused = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(json(&format!(
            r#"{{"sync_token":"t","sync_status":{{"{CREATE_KEY}":{{"error_code":22,"error":"x"}}}}}}"#
        )))
        .mount(&refused)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/tasks/gone"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&refused)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/tasks/{ITEM}")))
        .respond_with(json(&item("null")))
        .mount(&refused)
        .await;
    let (todoist, _) = extension(&refused);

    todoist.delete("gone", CREATE_KEY).await.unwrap();
    assert_eq!(todoist.delete(ITEM, CREATE_KEY).await.unwrap_err().0, "command refused");
    assert!(todoist.delete("../sync", CREATE_KEY).await.is_err());
    assert!(todoist.delete(ITEM, "").await.is_err());
}

#[test]
fn it_describes_itself_with_the_id_a_link_stores_and_its_name() {
    let description = description();

    assert_eq!(description.id, "todoist");
    assert_eq!(description.name, "Todoist");
    assert_eq!(TodoistConfig::default().url, "https://api.todoist.com");
}
