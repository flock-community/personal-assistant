use std::sync::Arc;

use chrono::NaiveDate;
use pa_adapters::outbound::extension::TodoistExtension;
use pa_application::port::outbound::TaskExtension;
use pa_application::testing::InMemoryStore;
use pa_domain::tasks::Removal;
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const EVERYTHING: &str = include_str!("fixtures/todoist/everything.json");
const CHANGES: &str = include_str!("fixtures/todoist/changes.json");
const TASK_COMPLETED: &str = include_str!("fixtures/todoist/task-completed.json");
const SUBTASKS: &str = include_str!("fixtures/todoist/subtasks.json");
const PROJECT_ARCHIVED: &str = include_str!("fixtures/todoist/project-archived.json");
const PROJECT_DELETED: &str = include_str!("fixtures/todoist/project-deleted.json");

fn extension(server: &MockServer) -> (TodoistExtension, Arc<InMemoryStore>) {
    let blocked = Arc::new(InMemoryStore::default());
    (TodoistExtension::new(&server.uri(), "test-token", blocked.clone()).unwrap(), blocked)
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
async fn a_status_other_than_200_is_an_error_that_names_the_status_and_not_the_token() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401).set_body_string("bad test-token"))
        .mount(&server)
        .await;
    let (todoist, _) = extension(&server);

    let error = todoist.changes(None).await.unwrap_err();

    assert_eq!(error.0, "status 401");
    assert!(!error.to_string().contains("test-token"));
}

#[test]
fn an_address_that_is_not_https_or_loopback_is_refused() {
    let blocked = Arc::new(InMemoryStore::default());
    assert!(TodoistExtension::new("http://example.invalid", "t", blocked.clone()).is_err());
    assert!(TodoistExtension::new("not an address", "t", blocked.clone()).is_err());
    assert!(TodoistExtension::new("https://api.todoist.com", "t", blocked.clone()).is_ok());
    assert!(TodoistExtension::new("http://127.0.0.1:8080", "t", blocked).is_ok());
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
