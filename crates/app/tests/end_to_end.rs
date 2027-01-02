use std::net::Ipv4Addr;
use std::path::Path;

use pa_adapters::outbound::connector::{MAIL_ACCOUNTS, MailAccountEntry, save_mail_accounts};
use pa_adapters::outbound::persistence::SqliteStore;
use pa_app::config::{Config, Encryption, Environment};
use pa_application::port::outbound::{ApprovalStore, ExtensionStorage, MailAssistStore, SyncStore};
use pa_domain::connector::{ApprovalOrigin, StandingApproval};
use pa_domain::model::{ApprovalId, MessageId, SessionId};
use pa_domain::tasks::{ExtensionSettings, Kept};
use serde_json::{Value, json};
use topcoat::router::request::Request;
use topcoat::router::{Body, Router};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// The fake `imap.gmail.com` of the Connector's own tests.
#[allow(dead_code)]
#[path = "../../connector-gmail/tests/support/imap.rs"]
mod fake_imap;

struct NoVars;

impl Environment for NoVars {
    fn var(&self, _: &str) -> Option<String> {
        None
    }
}

async fn call(router: &Router, method: &str, uri: &str, body: Option<Value>) -> Value {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or(Body::empty(), |b| Body::from(b.to_string())))
        .unwrap();
    let response = router.handle(request).await;
    let bytes = topcoat::router::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn a_message_is_answered_by_the_model_server_and_its_facts_are_stored_in_sqlite() {
    let model = MockServer::start().await;
    let extraction = r#"{"thread":"Boats","intent":"Talk about the canoe","title":"My canoe","language":"English","statements":[{"message":0,"language":"English","text":"I own a canoe.","preference":false,"term":false,"backstory":false}],"supersedes":[],"corrects":[],"constraints":[],"retracted":[],"decisions":[],"openQuestions":[]}"#;
    Mock::given(path("/v1/chat/completions"))
        .respond_with(move |request: &wiremock::Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            let page = body["messages"][0]["content"].as_str().is_some_and(|c| c.starts_with("Write one page"));
            if page {
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "choices": [{ "message": { "content": "# Boats\n\nYou own a canoe." } }] }))
            } else if body.get("stream").is_some() {
                ResponseTemplate::new(200).set_body_raw(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"Nice canoe.\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
                    "text/event-stream",
                )
            } else {
                ResponseTemplate::new(200).set_body_json(json!({ "choices": [{ "message": { "content": extraction } }] }))
            }
        })
        .mount(&model)
        .await;
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("e2e.db");
    config.inference.base_url = model.uri();
    config.inference.embedding_base_url = model.uri();
    config.notebook.path = dir.path().join("vault").to_string_lossy().to_string();
    let app = pa_app::compose(&config, &NoVars).unwrap();

    let receipt = call(
        &app.router,
        "POST",
        "/messages",
        Some(json!({ "messages": [{ "role": "USER", "messageId": MessageId::mint().to_string(), "authoredAt": "2026-09-24T10:00:00Z", "text": "I own a canoe" }] })),
    )
    .await;
    let id = receipt["sessionId"].as_str().unwrap().to_string();
    app.services.replies.idle(&SessionId(id.clone())).await;

    let session = call(&app.router, "GET", &format!("/sessions/{id}"), None).await;
    assert_eq!(session["messages"][1]["text"], "Nice canoe.");
    assert_eq!(session["thread"], "Boats");
    assert_eq!(session["title"], "My canoe");
    let audit = call(&app.router, "GET", "/audit", None).await;
    assert!(audit.to_string().contains("I own a canoe."));
    pa_application::port::inbound::Notebook::update(app.services.notebook.as_ref()).await;
    let notebook = call(&app.router, "GET", "/notebook", None).await;
    assert!(notebook["pages"].to_string().contains("You own a canoe."));
    let page = std::fs::read_to_string(dir.path().join("vault/Threads/Boats.md")).unwrap();
    assert!(page.contains("owned-by: personal-assistant"));

    let found = call(&app.router, "POST", "/facts/find", Some(json!({ "request": "the canoe" }))).await;
    assert_eq!(found[0]["statement"], "I own a canoe.");
    let fact_id = found[0]["factId"].clone();
    let erased = call(&app.router, "POST", "/facts/erase", Some(json!({ "factIds": [fact_id] }))).await;
    assert_eq!(erased["erased"][0], fact_id);
    let audit = call(&app.router, "GET", "/audit", None).await;
    assert!(!audit.to_string().contains("I own a canoe."));
    assert!(!dir.path().join("vault/Threads/Boats.md").exists());
}

#[tokio::test]
async fn a_round_the_client_starts_writes_the_latest_developments_that_the_next_turn_reads() {
    let model = MockServer::start().await;
    let extraction = r#"{"thread":"House","intent":"Ask what is new","title":"News","language":"English","statements":[],"supersedes":[],"corrects":[],"constraints":[],"retracted":[],"decisions":[],"openQuestions":[]}"#;
    Mock::given(path("/v1/chat/completions"))
        .respond_with(move |request: &wiremock::Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            let content = |text: &str| ResponseTemplate::new(200).set_body_json(json!({ "choices": [{ "message": { "content": text } }] }));
            if body["response_format"]["json_schema"]["name"] == "round_brief" {
                assert!(body.get("tools").is_none());
                assert!(body["messages"][1]["content"].as_str().unwrap().contains("Call the notary"));
                content(r#"{"brief":"The offer on the flat is due Friday and the notary still waits for a call."}"#)
            } else if body.get("stream").is_some() {
                ResponseTemplate::new(200).set_body_raw(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"Call the notary.\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
                    "text/event-stream",
                )
            } else {
                content(extraction)
            }
        })
        .mount(&model)
        .await;
    let dir = tempfile::TempDir::new().unwrap();
    let vault = dir.path().join("vault");
    std::fs::create_dir_all(vault.join("Projects")).unwrap();
    std::fs::write(vault.join("Projects/House.md"), "Offer due Friday\n- [ ] Call the notary\n").unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("e2e.db");
    config.inference.base_url = model.uri();
    config.inference.embedding_base_url = model.uri();
    config.notebook.path = String::new();
    let app = pa_app::compose(&config, &NoVars).unwrap();
    call(&app.router, "PUT", "/vault", Some(json!({ "path": vault.to_string_lossy() }))).await;

    let run = call(&app.router, "POST", "/rounds/run", None).await;

    assert_eq!(run["round"]["outcome"], "BRIEFED");
    let status = call(&app.router, "GET", "/rounds", None).await;
    let brief = "The offer on the flat is due Friday and the notary still waits for a call.";
    assert_eq!(
        (status["brief"]["text"].as_str(), status["brief"]["current"].as_bool()),
        (Some(brief), Some(true))
    );
    let audit = call(&app.router, "GET", "/audit", None).await;
    assert!(audit.to_string().contains(brief));

    let receipt = call(
        &app.router,
        "POST",
        "/messages",
        Some(json!({ "messages": [{ "role": "USER", "messageId": MessageId::mint().to_string(), "authoredAt": chrono::Utc::now().to_rfc3339(), "text": "What is new?" }] })),
    )
    .await;
    app.services.replies.idle(&SessionId(receipt["sessionId"].as_str().unwrap().into())).await;

    let requests = model.received_requests().await.unwrap();
    let turn: Value = requests
        .iter()
        .filter(|r| r.url.path() == "/v1/chat/completions")
        .map(|r| serde_json::from_slice::<Value>(&r.body).unwrap())
        .find(|body| body.get("stream").is_some())
        .expect("a turn reached the model server");
    let first = turn["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().to_string();
    assert!(first.contains(&format!("<latest-developments>\n{brief}\n</latest-developments>")));
    assert!(first.ends_with("What is new?"));
}

#[tokio::test]
async fn by_default_the_dev_server_on_any_port_and_the_tailnet_name_may_post_and_another_site_may_not() {
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("origins.db");
    let app = pa_app::compose(&config, &NoVars).unwrap();
    let post_from = |origin: &'static str| {
        let request = Request::builder()
            .method("POST")
            .uri("/sessions")
            .header("origin", origin)
            .header("sec-fetch-site", "cross-site")
            .body(Body::empty())
            .unwrap();
        let router = app.router.clone();
        async move { router.handle(request).await.status().as_u16() }
    };

    for origin in [
        "http://localhost:5173",
        "http://127.0.0.1:4173",
        "http://localhost:3000",
        "https://mac.tail1234.ts.net",
    ] {
        assert_ne!(post_from(origin).await, 403, "{origin}");
    }
    for origin in ["https://evil.example", "http://mac.tail1234.ts.net"] {
        assert_eq!(post_from(origin).await, 403, "{origin}");
    }
}

#[tokio::test]
async fn a_trusted_origin_that_is_not_an_origin_pattern_stops_the_start() {
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("origins.db");
    config.server.trusted_origins = vec!["localhost:5173".into()];

    let refused = pa_app::compose(&config, &NoVars).err().expect("refused");
    assert!(refused.to_string().contains("trusted_origins"));
}

#[tokio::test]
async fn the_composed_server_binds_loopback_with_the_default_host() {
    let host = Config::default().server.host;
    let listener = tokio::net::TcpListener::bind((host, 0)).await.unwrap();
    assert_eq!(listener.local_addr().unwrap().ip(), Ipv4Addr::LOCALHOST);
}

#[tokio::test]
async fn the_users_own_database_is_encrypted_with_a_key_file_and_development_data_stays_plain() {
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("own.db");
    config.database.encryption = Encryption::KeyFile;
    config.database.key_file = dir.path().join("keys/database.key").to_string_lossy().to_string();
    drop(pa_app::compose(&config, &NoVars).unwrap());
    let plain = |path: &Path| std::fs::read(path).unwrap().starts_with(b"SQLite format 3\0");

    assert!(!plain(&config.database.path));
    assert!(dir.path().join("keys/database.key").is_file());

    let mut dev = Config::default();
    dev.database.path = config.database.path.clone();
    let refused = pa_app::compose(&dev, &NoVars).err().expect("refused");
    assert!(format!("{refused:#}").contains("encrypted"));

    dev.database.path = dir.path().join("dev.db");
    drop(pa_app::compose(&dev, &NoVars).unwrap());
    assert!(plain(&dev.database.path));

    config.database.key_file = String::new();
    assert!(format!("{:#}", pa_app::compose(&config, &NoVars).err().unwrap()).contains("key_file"));
}

struct Secrets;

const SECRET_VALUES: [(&str, &str); 6] = [
    ("LLAMA_API_KEY", "llama-key-5f1e9a"),
    ("CALENDAR_ICS_URL", "https://calendar.example/private-c0ffee/basic.ics"),
    ("GMAIL_CLIENT_ID", "gmail-id-77aa31"),
    ("GMAIL_CLIENT_SECRET", "gmail-secret-90bd12"),
    ("GMAIL_REFRESH_TOKEN", "gmail-refresh-4e8c55"),
    ("PA_DB_KEY_FILE", ""),
];

impl Environment for Secrets {
    fn var(&self, name: &str) -> Option<String> {
        SECRET_VALUES.iter().find(|(n, v)| *n == name && !v.is_empty()).map(|(_, v)| v.to_string())
    }
}

#[tokio::test]
async fn the_settings_say_whether_each_secret_is_set_and_hold_no_secret_value() {
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::load(&Secrets).unwrap();
    config.database.path = dir.path().join("own.db");
    config.database.encryption = Encryption::KeyFile;
    config.database.key_file = dir.path().join("database.key").to_string_lossy().to_string();
    config.notebook.path = String::new();
    let app = pa_app::compose(&config, &Secrets).unwrap();

    let view = call(&app.router, "GET", "/harness", None).await;

    let text = view.to_string();
    let key = std::fs::read(dir.path().join("database.key")).unwrap();
    for (_, value) in SECRET_VALUES.iter().filter(|(_, v)| !v.is_empty()) {
        assert!(!text.contains(value), "the settings hold a secret value");
        assert!(!text.contains(&value[value.len() - 4..]), "the settings hold part of a secret value");
    }
    assert!(!text.contains(&String::from_utf8_lossy(&key).trim().to_string()));
    let secrets = view["secrets"].as_array().unwrap();
    let set: Vec<(&str, bool)> =
        secrets.iter().map(|s| (s["source"].as_str().unwrap(), s["set"].as_bool().unwrap())).collect();
    assert!(set.contains(&("LLAMA_API_KEY", true)));
    // The calendar addresses are on the Features page (ADR 0077); the environment does not say which there are.
    assert!(!text.contains("CALENDAR_ICS_URL"));
    assert!(set.contains(&("GMAIL_REFRESH_TOKEN", true)));
    assert_eq!(secrets.last().unwrap()["name"], "Database key");
    assert_eq!(secrets.last().unwrap()["set"], true);
    assert!(
        secrets.iter().all(|s| s
            .as_object()
            .unwrap()
            .keys()
            .all(|k| ["name", "source", "set"].contains(&k.as_str())))
    );
    assert!(
        view["fixed"].as_array().unwrap().iter().all(|f| !f["key"].as_str().unwrap().starts_with("server."))
    );

    let ignored = call(&app.router, "PUT", "/harness", Some(json!({ "inference": { "apiKey": "x" } }))).await;
    assert_eq!(ignored["overridden"], json!([]));
    assert!(!ignored.to_string().contains("apiKey"));
}

#[tokio::test]
async fn a_saved_setting_survives_a_restart_and_one_that_applies_at_a_restart_takes_effect_then() {
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("dev.db");
    config.notebook.path = String::new();
    let app = pa_app::compose(&config, &NoVars).unwrap();

    let saved = call(
        &app.router,
        "PUT",
        "/harness",
        Some(json!({ "context": { "window": 24000 }, "place": { "zone": "Europe/Amsterdam" } })),
    )
    .await;
    assert_eq!(saved["settings"]["context"]["window"], 24000);
    assert_eq!(saved["restartPending"], json!(["place.zone"]));
    drop(app);

    let restarted = pa_app::compose(&config, &NoVars).unwrap();
    let view = call(&restarted.router, "GET", "/harness", None).await;
    assert_eq!(view["settings"]["context"]["window"], 24000);
    assert_eq!(view["settings"]["place"]["zone"], "Europe/Amsterdam");
    assert_eq!(view["defaults"]["place"]["zone"], "Europe/Athens");
    assert_eq!(view["restartPending"], json!([]));
    assert_eq!(view["overridden"], json!(["place.zone", "context.window"]));
}

#[tokio::test]
async fn a_gmail_connector_switched_on_in_the_client_without_credentials_does_not_stop_the_start() {
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("dev.db");
    config.notebook.path = String::new();
    let app = pa_app::compose(&config, &NoVars).unwrap();
    call(&app.router, "PUT", "/harness", Some(json!({ "connectors": { "gmail": { "enabled": true } } })))
        .await;
    drop(app);

    let restarted = pa_app::compose(&config, &NoVars).unwrap();

    let view = call(&restarted.router, "GET", "/harness", None).await;
    assert_eq!(view["settings"]["connectors"]["gmail"]["enabled"], true);
    assert_eq!(view["restartPending"], json!(["connectors.gmail.enabled"]));
}

/// The user enters the token in Settings (ADR 0051).
async fn enter_token(app: &pa_app::App) {
    let view = call(&app.router, "PUT", "/sync/todoist/token", Some(json!({ "token": "test-token" }))).await;
    assert_eq!(view["tokenSet"], true);
    assert!(!view.to_string().contains("test-token"));
}

async fn fake_todoist() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(header("Authorization", "Bearer test-token"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            include_str!("../../extension-todoist/tests/fixtures/everything.json"),
            "application/json",
        ))
        .mount(&server)
        .await;
    server
}

fn config_for(todoist: &MockServer, dir: &tempfile::TempDir) -> Config {
    let mut config = Config::default();
    config.database.path = dir.path().join("e2e.db");
    config.connectors.todoist.url = todoist.uri();
    config.notebook.path = String::new();
    config
}

fn connected_keeping_all(config: &Config) {
    let store = SqliteStore::open(&config.database.path).unwrap();
    let settings = ExtensionSettings {
        connected_at: Some("2026-11-19T08:00:00Z".parse().unwrap()),
        consent: None,
        kept: Kept::All,
        interval_minutes: 5,
    };
    store.save_extension_settings("todoist", &settings).unwrap();
}

#[tokio::test]
async fn a_task_at_a_fake_todoist_is_listed_as_a_linked_task() {
    let todoist = fake_todoist().await;
    let dir = tempfile::TempDir::new().unwrap();
    let config = config_for(&todoist, &dir);
    let app = pa_app::compose(&config, &NoVars).unwrap();
    enter_token(&app).await;

    call(&app.router, "POST", "/sync/todoist/connect", None).await;
    let settings = json!({ "keepAll": true, "projectIds": [], "intervalMinutes": 5 });
    let view = call(&app.router, "PUT", "/sync/todoist/settings", Some(settings)).await;
    assert_eq!(view["keepAll"], true);
    // The request only asked for a Sync; the background loop is not started here, so the test runs it.
    app.services.sync.get("todoist").unwrap().run().await;

    let tasks = call(&app.router, "GET", "/tasks", None).await;
    let linked: Vec<(&str, &str)> = tasks
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["title"].as_str().unwrap(), t["linked"].as_str().unwrap()))
        .collect();
    assert_eq!(linked, [("Buy Milk", "todoist"), ("Water the plants", "todoist")]);
    assert_eq!(tasks[1]["repeats"], "every day");
    let projects = call(&app.router, "GET", "/projects", None).await;
    let names: Vec<(&str, &str)> = projects
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["title"].as_str().unwrap(), p["linked"].as_str().unwrap()))
        .collect();
    assert_eq!(names, [("Shopping List", "todoist"), ("Inbox", "todoist")]);
}

#[tokio::test]
async fn with_no_token_or_while_not_connected_nothing_is_sent_to_todoist() {
    let todoist = fake_todoist().await;
    let dir = tempfile::TempDir::new().unwrap();
    let config = config_for(&todoist, &dir);

    // No token stored: the start works, and the Sync does nothing even when the user's answer is stored.
    let app = pa_app::compose(&config, &NoVars).unwrap();
    connected_keeping_all(&config);
    app.services.sync.get("todoist").unwrap().run().await;
    app.services.sync.get("todoist").unwrap().run_if_due().await;
    drop(app);
    std::fs::remove_file(&config.database.path).unwrap();

    // A token and no answer from the user.
    let app = pa_app::compose(&config, &NoVars).unwrap();
    enter_token(&app).await;
    app.services.sync.get("todoist").unwrap().run().await;
    app.services.sync.get("todoist").unwrap().run_if_due().await;

    assert!(todoist.received_requests().await.unwrap().is_empty());
}

/// Jira with three open issues of the user: one with a formatted description, one in another project, and a sub-task of
/// issue 90, which is someone else's.
async fn fake_jira() -> MockServer {
    let issue = |id: &str, project: &str, summary: &str| {
        json!({ "id": id, "key": format!("{project}-{id}"), "fields": {
            "summary": summary, "description": null, "duedate": "2026-12-30",
            "status": { "name": "To Do", "statusCategory": { "key": "new" } },
            "issuetype": { "subtask": false },
            "project": { "id": if project == "ABC" { "10" } else { "20" }, "key": project, "name": "Apollo" },
            "assignee": { "accountId": "me" }
        }})
    };
    let mut login = issue("1", "ABC", "Fix the login");
    login["fields"]["description"] = json!({ "type": "doc", "version": 1, "content": [
        { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Steps" }] }
    ]});
    let mut tests = issue("2", "ABC", "Write the tests");
    tests["fields"]["issuetype"]["subtask"] = true.into();
    tests["fields"]["parent"] = json!({ "id": "90" });
    let mut parent = issue("90", "ABC", "Someone else's story");
    parent["fields"]["assignee"]["accountId"] = "other".into();
    let elsewhere = issue("3", "XYZ", "Not kept");

    let server = MockServer::start().await;
    let ok = |body: Value| ResponseTemplate::new(200).set_body_json(body);
    let get = |of: &str| Mock::given(method("GET")).and(path(format!("/rest/api/3/{of}")));
    get("myself").respond_with(ok(json!({ "accountId": "me" }))).mount(&server).await;
    get("issue/1").respond_with(ok(login.clone())).mount(&server).await;
    get("issue/90").respond_with(ok(parent)).mount(&server).await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/search/jql"))
        .respond_with(ok(json!({ "issues": [login, tests, elsewhere], "isLast": true })))
        .mount(&server)
        .await;
    server
}

#[tokio::test(flavor = "multi_thread")]
async fn the_users_jira_issues_become_linked_tasks_and_a_formatted_description_is_never_overwritten() {
    let jira = fake_jira().await;
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("e2e.db");
    config.notebook.path = String::new();
    let app = pa_app::compose(&config, &NoVars).unwrap();
    let sync = app.services.sync.get("jira").unwrap();
    let feature = call(&app.router, "GET", "/features/jira", None).await;
    assert_eq!((&feature["stage"], feature["fields"].as_array().unwrap().len()), (&json!("NOT_SET_UP"), 3));
    let account = json!({ "values": [
        { "key": "site", "value": format!("{}/jira/your-work", jira.uri()) },
        { "key": "email", "value": "me@acme.example" },
        { "key": "token", "value": "test-token" }
    ]});
    let feature = call(&app.router, "PUT", "/features/jira/settings", Some(account)).await;
    assert_eq!((&feature["stage"], &feature["fields"][0]["value"]), (&json!("READY"), &json!(jira.uri())));
    assert!(!feature.to_string().contains("test-token"), "{feature}");
    call(&app.router, "POST", "/sync/jira/connect", None).await;
    sync.run().await;
    let settings = json!({ "keepAll": false, "projectIds": ["10"], "intervalMinutes": 5 });
    let view = call(&app.router, "PUT", "/sync/jira/settings", Some(settings)).await;
    assert!(view.to_string().contains("Apollo (ABC)") && view.to_string().contains("Apollo (XYZ)"), "{view}");

    sync.run().await;
    let first = call(&app.router, "GET", "/tasks", None).await;
    sync.run().await;
    let tasks = call(&app.router, "GET", "/tasks", None).await;

    assert_eq!(first, tasks, "a second Sync changes nothing");
    let titles: Vec<&str> = tasks.as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["ABC-1 Fix the login", "ABC-2 Write the tests"]);
    assert_eq!((&tasks[0]["linked"], &tasks[0]["due"]), (&json!("jira"), &json!("2026-12-30")));

    let edit = json!({ "title": "ABC-1 Fix the login", "description": "My text", "due": "2026-12-30" });
    call(&app.router, "PUT", &format!("/tasks/{}", tasks[0]["taskId"].as_str().unwrap()), Some(edit)).await;
    for _ in 0..4 {
        sync.run().await;
    }

    let after = call(&app.router, "GET", "/tasks", None).await;
    assert_eq!(after[0]["description"], "Steps");
    assert_eq!(after[0]["replaced"]["description"], "My text");
    let sent = jira.received_requests().await.unwrap();
    assert!(sent.iter().all(|r| ["GET", "POST"].contains(&r.method.as_str())), "nothing was written");

    let issue = |category: &str| {
        json!({ "id": "1", "key": "ABC-1", "fields": {
            "summary": "Fix the login", "status": { "statusCategory": { "key": category } },
            "issuetype": { "subtask": false }, "project": { "id": "10", "key": "ABC", "name": "Apollo" },
            "assignee": { "accountId": "me" }
        }})
    };
    let ok = |body: Value| ResponseTemplate::new(200).set_body_json(body);
    let get = |of: &str| Mock::given(method("GET")).and(path(format!("/rest/api/3/issue/{of}")));
    get("1").respond_with(ok(issue("new"))).up_to_n_times(1).with_priority(1).mount(&jira).await;
    get("1").respond_with(ok(issue("done"))).with_priority(2).mount(&jira).await;
    let to_done = json!([{ "id": "4", "to": { "name": "Done", "statusCategory": { "key": "done" } } }]);
    get("1/transitions").respond_with(ok(json!({ "transitions": to_done }))).mount(&jira).await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue/1/transitions"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&jira)
        .await;
    let done = format!("/tasks/{}/done", tasks[0]["taskId"].as_str().unwrap());
    call(&app.router, "PUT", &done, Some(json!({ "done": true }))).await;
    for _ in 0..2 {
        sync.run().await;
        let after = call(&app.router, "GET", "/tasks", None).await;
        let login = after.as_array().unwrap().iter().find(|t| t["title"] == "ABC-1 Fix the login").unwrap();
        assert_eq!(login["done"], true, "the search still has the issue as open");
    }
}

#[tokio::test]
async fn a_merge_of_a_conflict_copy_is_asked_with_its_diff_and_changes_and_trashes_the_notes_on_disk() {
    let dir = tempfile::TempDir::new().unwrap();
    let vault = dir.path().join("vault");
    std::fs::create_dir_all(vault.join("Journal")).unwrap();
    let journal = "Slept badly.\n";
    let copy = "Woke at six.\n";
    std::fs::write(vault.join("Journal/2026-11-20.md"), journal).unwrap();
    std::fs::write(vault.join("Journal/2026-11-20.sync-conflict-20261121-080000-ABCDEFG.md"), copy).unwrap();
    let call_arguments = json!({
        "path": "Journal/2026-11-20.md",
        "version": pa_domain::vault::note_version(journal.as_bytes()),
        "changes": [{ "old": "Slept badly.", "new": "Slept badly.\nWoke at six." }],
        "trash": {
            "path": "Journal/2026-11-20.sync-conflict-20261121-080000-ABCDEFG.md",
            "version": pa_domain::vault::note_version(copy.as_bytes()),
        },
    })
    .to_string();
    let model = MockServer::start().await;
    let extraction = r#"{"thread":"Journal","intent":"Merge","title":"Merge","language":"English","statements":[],"supersedes":[],"corrects":[],"constraints":[],"retracted":[],"decisions":[],"openQuestions":[]}"#;
    Mock::given(path("/v1/chat/completions"))
        .respond_with(move |request: &wiremock::Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            if body.get("stream").is_none() {
                return ResponseTemplate::new(200)
                    .set_body_json(json!({ "choices": [{ "message": { "content": extraction } }] }));
            }
            let answered = body["messages"].as_array().unwrap().iter().any(|m| m["role"] == "tool");
            let events = if answered {
                vec![json!({ "choices": [{ "delta": { "content": "Merged." }, "finish_reason": "stop" }] })]
            } else {
                vec![
                    json!({ "choices": [{ "index": 0, "delta": { "role": "assistant", "tool_calls": [{ "index": 0, "id": "call_1", "type": "function", "function": { "name": "vault_edit", "arguments": call_arguments } }] } }] }),
                    json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }] }),
                ]
            };
            let stream: String = events.iter().map(|e| format!("data: {e}\n\n")).collect::<String>() + "data: [DONE]\n\n";
            ResponseTemplate::new(200).set_body_raw(stream, "text/event-stream")
        })
        .mount(&model)
        .await;
    let mut config = Config::default();
    config.database.path = dir.path().join("e2e.db");
    config.inference.base_url = model.uri();
    config.inference.embedding_base_url = model.uri();
    config.notebook.path = String::new();
    let app = pa_app::compose(&config, &NoVars).unwrap();
    call(&app.router, "PUT", "/vault", Some(json!({ "path": vault.to_string_lossy() }))).await;

    let receipt = call(
        &app.router,
        "POST",
        "/messages",
        Some(json!({ "messages": [{ "role": "USER", "messageId": MessageId::mint().to_string(), "authoredAt": chrono::Utc::now().to_rfc3339(), "text": "Merge the conflict copy" }] })),
    )
    .await;
    let session = SessionId(receipt["sessionId"].as_str().unwrap().into());
    app.services.replies.idle(&session).await;

    let pending = call(&app.router, "GET", "/approvals/pending", None).await;
    assert_eq!(pending[0]["tool"], "edit");
    assert_eq!(pending[0]["offered"], json!(["ONCE", "DENY"]));
    assert_eq!(
        pending[0]["diff"],
        "Changes Journal/2026-11-20.md\n@@ line 1 @@\n-Slept badly.\n+Slept badly.\n+Woke at six.\nAnd moves Journal/2026-11-20.sync-conflict-20261121-080000-ABCDEFG.md to .trash"
    );
    assert_eq!(std::fs::read_to_string(vault.join("Journal/2026-11-20.md")).unwrap(), journal);

    let id = pending[0]["approvalId"].as_str().unwrap();
    call(&app.router, "POST", &format!("/approvals/{id}/answer"), Some(json!({ "choice": "ONCE" }))).await;
    app.services.replies.idle(&session).await;

    assert_eq!(
        std::fs::read_to_string(vault.join("Journal/2026-11-20.md")).unwrap(),
        "Slept badly.\nWoke at six.\n"
    );
    assert!(!vault.join("Journal/2026-11-20.sync-conflict-20261121-080000-ABCDEFG.md").exists());
    assert_eq!(
        std::fs::read_to_string(vault.join(".trash/2026-11-20.sync-conflict-20261121-080000-ABCDEFG.md"))
            .unwrap(),
        copy
    );
    let disclosures = call(&app.router, "GET", "/disclosures", None).await;
    assert_eq!(disclosures.as_array().unwrap().len(), 1);
    assert_eq!(disclosures[0]["destination"], ".trash/2026-11-20.sync-conflict-20261121-080000-ABCDEFG.md");
}

/// ADR 0104, on a real folder and the encrypted database: the safe conflict is merged, the other waits on a card.
#[tokio::test]
async fn a_scheduled_task_merges_the_safe_conflict_on_disk_and_asks_for_the_one_with_two_versions() {
    let dir = tempfile::TempDir::new().unwrap();
    let vault = dir.path().join("vault");
    std::fs::create_dir_all(vault.join("Journal")).unwrap();
    let copy_of = |day: &str| format!("Journal/{day}.sync-conflict-20261121-080000-ABCDEFG.md");
    let put = |name: &str, text: &str| std::fs::write(vault.join(name), text).unwrap();
    let text = |name: &str| std::fs::read_to_string(vault.join(name)).unwrap();
    put("Journal/2026-11-20.md", "# Fri\n- Slept badly\n");
    put(&copy_of("2026-11-20"), "# Fri\n- Ran five km\n");
    put("Journal/2026-11-21.md", "- [ ] Call the notary\n");
    put(&copy_of("2026-11-21"), "- [x] Call the notary\n");
    let version = |text: &str| pa_domain::vault::note_version(text.as_bytes());
    let edit = json!({
        "path": "Journal/2026-11-21.md",
        "version": version("- [ ] Call the notary\n"),
        "changes": [{ "old": "- [ ] Call", "new": "- [x] Call" }],
        "trash": { "path": copy_of("2026-11-21"), "version": version("- [x] Call the notary\n") },
    })
    .to_string();
    let model = MockServer::start().await;
    Mock::given(path("/v1/chat/completions"))
        .respond_with(move |request: &wiremock::Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            let answered = body["messages"].as_array().unwrap().iter().any(|m| m["role"] == "tool");
            let events = if answered {
                vec![json!({ "choices": [{ "delta": { "content": "One conflict waits for you." }, "finish_reason": "stop" }] })]
            } else {
                vec![
                    json!({ "choices": [{ "index": 0, "delta": { "role": "assistant", "tool_calls": [{ "index": 0, "id": "call_1", "type": "function", "function": { "name": "vault_edit", "arguments": edit } }] } }] }),
                    json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "tool_calls" }] }),
                ]
            };
            let stream: String = events.iter().map(|e| format!("data: {e}\n\n")).collect::<String>() + "data: [DONE]\n\n";
            ResponseTemplate::new(200).set_body_raw(stream, "text/event-stream")
        })
        .mount(&model)
        .await;
    let mut config = Config::default();
    config.database.path = dir.path().join("e2e.db");
    config.inference.base_url = model.uri();
    config.inference.embedding_base_url = model.uri();
    config.notebook.path = String::new();
    let app = pa_app::compose(&config, &NoVars).unwrap();
    call(&app.router, "PUT", "/vault", Some(json!({ "path": vault.to_string_lossy() }))).await;
    let new = json!({ "values": [
        { "key": "task.prompt", "value": "Solve my sync conflicts" },
        { "key": "task.trigger", "value": "hourly" },
        { "key": "task.acts", "value": "merge" },
    ] });
    let view = call(&app.router, "PUT", "/features/rounds/settings", Some(new)).await;
    let acts = view["fields"].as_array().unwrap().iter().find(|f| {
        let key = f["key"].as_str().unwrap();
        key.starts_with("task-acts:")
    });
    let acts = acts.unwrap_or_else(|| panic!("{view}"));
    assert_eq!(acts["value"], "merge");
    let id = acts["key"].as_str().unwrap().strip_prefix("task-acts:").unwrap().to_string();

    call(&app.router, "POST", "/features/rounds/actions/run-task", Some(json!({ "argument": id }))).await;

    assert_eq!(text("Journal/2026-11-20.md"), "# Fri\n- Slept badly\n- Ran five km\n");
    assert!(!vault.join(copy_of("2026-11-20")).exists());
    assert_eq!(text(".trash/2026-11-20.sync-conflict-20261121-080000-ABCDEFG.md"), "# Fri\n- Ran five km\n");
    assert_eq!(text("Journal/2026-11-21.md"), "- [ ] Call the notary\n", "it waits");
    let pending = call(&app.router, "GET", "/approvals/pending", None).await;
    assert_eq!(pending.as_array().unwrap().len(), 1);
    let session = SessionId(pending[0]["sessionId"].as_str().unwrap().into());
    let id = pending[0]["approvalId"].as_str().unwrap();

    call(&app.router, "POST", &format!("/approvals/{id}/answer"), Some(json!({ "choice": "ONCE" }))).await;
    app.services.replies.idle(&session).await;

    assert_eq!(text("Journal/2026-11-21.md"), "- [x] Call the notary\n");
    assert!(!vault.join(copy_of("2026-11-21")).exists());
    let messages = call(&app.router, "GET", &format!("/sessions/{session}"), None).await["messages"].clone();
    assert_eq!(messages.as_array().unwrap().len(), 2, "{messages}");
    assert!(messages[0]["text"].as_str().unwrap().starts_with("I merged 1 copy of `Journal/2026-11-20.md`."));
    assert!(messages[1]["text"].as_str().unwrap().starts_with("Changed Journal/2026-11-21.md."));
    let disclosures = call(&app.router, "GET", "/disclosures", None).await;
    assert_eq!(disclosures.as_array().unwrap().len(), 2);
}

struct GoogleAt(String);

impl Environment for GoogleAt {
    fn var(&self, name: &str) -> Option<String> {
        ["GMAIL_API_BASE_URL", "GMAIL_OAUTH_BASE_URL"].contains(&name).then(|| self.0.clone())
    }
}

/// Google's token endpoint, which takes only the refresh token of the second sign-in, and an empty inbox.
async fn fake_google() -> MockServer {
    let google = MockServer::start().await;
    let sign_ins = std::sync::atomic::AtomicUsize::new(0);
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(move |request: &wiremock::Request| {
            let form = String::from_utf8_lossy(&request.body).to_string();
            if form.contains("grant_type=authorization_code") {
                let count = sign_ins.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "refresh_token": format!("refresh-token-{count}") }))
            } else if form.contains("refresh_token=refresh-token-2") {
                ResponseTemplate::new(200).set_body_json(json!({ "access_token": "access" }))
            } else {
                ResponseTemplate::new(400).set_body_json(json!({ "error": "invalid_grant" }))
            }
        })
        .mount(&google)
        .await;
    Mock::given(method("GET"))
        .and(path("/gmail/v1/users/me/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "messages": [] })))
        .mount(&google)
        .await;
    google
}

/// Presses Connect, gives access as the browser would after Google's page, and waits for the end of the sign-in.
async fn connect_gmail(app: &pa_app::App) -> Value {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let waiting = call(&app.router, "POST", "/features/gmail/actions/connect", Some(json!({}))).await;
    assert_eq!(waiting["busy"], true, "{waiting}");
    let link = waiting["fields"].as_array().unwrap().iter().find(|field| field["kind"] == "LINK").unwrap();
    let link = link["value"].as_str().unwrap();
    assert!(link.starts_with("https://accounts.google.com/"));
    let parameter = |name: &str| {
        link.split(['?', '&']).find_map(|pair| pair.strip_prefix(&format!("{name}="))).unwrap().to_string()
    };
    let port = parameter("redirect_uri").rsplit("%3A").next().unwrap().parse::<u16>().unwrap();
    let mut browser = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.unwrap();
    let redirect = format!("GET /?code=c&state={} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n", parameter("state"));
    browser.write_all(redirect.as_bytes()).await.unwrap();
    browser.read_to_string(&mut String::new()).await.unwrap();
    for _ in 0..200 {
        let view = call(&app.router, "GET", "/features/gmail", None).await;
        if view["busy"] == false {
            return view;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("the sign-in did not end");
}

/// ADR 0088.
#[tokio::test]
async fn the_user_connects_gmail_on_the_features_page_and_connects_again_without_a_restart_when_google_refuses()
 {
    let google = fake_google().await;
    let environment = GoogleAt(google.uri());
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("dev.db");
    config.notebook.path = String::new();
    // Turned on in the configuration without credentials: the page must still open.
    config.connectors.gmail.enabled = true;
    config.connectors.gmail.command = Some(connector_gmail());
    let app = pa_app::compose(&config, &environment).unwrap();

    assert_eq!(call(&app.router, "GET", "/features/gmail", None).await["stage"], "NOT_SET_UP");
    let secret = |value: Value| Some(json!({ "value": value.to_string() }));
    let client = json!({ "installed": { "client_id": "the-client", "client_secret": "the-secret" } });
    let web = secret(json!({ "web": { "client_id": "the-client", "client_secret": "the-secret" } }));
    let refused = call(&app.router, "PUT", "/features/gmail/secrets/client", web).await;
    assert!(refused["description"].as_str().unwrap().contains("Desktop app"));
    call(&app.router, "PUT", "/features/gmail/secrets/client", secret(client.clone())).await;
    let connected = connect_gmail(&app).await;
    assert_eq!((&connected["stage"], &connected["problem"]), (&json!("READY"), &Value::Null));
    for value in ["the-client", "the-secret", "refresh-token-1"] {
        assert!(!connected.to_string().contains(value), "the page holds a credential");
    }
    assert_eq!((&connected["on"], &connected["waitsForRestart"]), (&json!(true), &json!(true)));
    drop(app);

    let app = pa_app::compose(&config, &environment).unwrap();
    call(&app.router, "GET", "/mail", None).await;
    let refused = call(&app.router, "GET", "/features/gmail", None).await;
    assert!(refused["problem"].as_str().unwrap().contains("no longer accepts"), "{refused}");
    let in_use = call(&app.router, "PUT", "/features/gmail/secrets/client", secret(client)).await;
    assert_eq!(in_use["code"], "client-in-use");

    assert_eq!(connect_gmail(&app).await["problem"], Value::Null);
    let mail = call(&app.router, "GET", "/mail", None).await;
    assert_eq!(mail["messages"], json!([]), "{mail}");

    let forgotten = call(&app.router, "POST", "/features/gmail/actions/forget", Some(json!({}))).await;
    assert_eq!((&forgotten["stage"], &forgotten["on"]), (&json!("NOT_SET_UP"), &json!(false)));
    let after = call(&app.router, "GET", "/mail", None).await;
    assert!(after["messages"].is_null(), "the running Connector has no credentials left: {after}");
}

fn connector_gmail() -> std::path::PathBuf {
    let here = std::env::current_exe().unwrap();
    let mut programs = here.ancestors().map(|dir| dir.join("connector-gmail"));
    programs.find(|program| program.is_file()).expect("build it first: cargo build --bin connector-gmail")
}

struct ImapAt(String);

impl Environment for ImapAt {
    fn var(&self, name: &str) -> Option<String> {
        match name {
            "GMAIL_IMAP_URL" => Some(self.0.clone()),
            // An app password is only taken from the page, and a token without its client is not used.
            "GMAIL_APP_PASSWORD" | "GMAIL_REFRESH_TOKEN" => Some("from-the-environment".into()),
            _ => None,
        }
    }
}

/// ADR 0089.
#[tokio::test]
async fn the_user_connects_gmail_with_an_app_password_that_is_tried_first_and_never_shown() {
    let imap = fake_imap::FakeImap::start().await;
    let environment = ImapAt(imap.url());
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("dev.db");
    config.notebook.path = String::new();
    config.connectors.gmail.command = Some(connector_gmail());
    let app = pa_app::compose(&config, &environment).unwrap();
    let store = async |app: &pa_app::App, key: &str, value: &str| {
        let uri = format!("/features/gmail/secrets/{key}");
        call(&app.router, "PUT", &uri, Some(json!({ "value": value }))).await
    };

    let page = call(&app.router, "GET", "/features/gmail", None).await;
    assert_eq!(page["stage"], "NOT_SET_UP");
    let password_field =
        page["fields"].as_array().unwrap().iter().find(|f| f["key"] == "app_password").unwrap();
    assert!(password_field["note"].as_str().unwrap().contains("not encrypted"));
    let without_address = store(&app, "app_password", fake_imap::APP_PASSWORD).await;
    assert!(without_address["description"].as_str().unwrap().contains("address first"));
    store(&app, "address", fake_imap::ADDRESS).await;
    let own_password = store(&app, "app_password", "correct horse battery").await;
    assert!(own_password["description"].as_str().unwrap().contains("16 letters"));
    assert_eq!(imap.state().logins, 0);
    let wrong = store(&app, "app_password", "zzzz zzzz zzzz zzzz").await;
    assert_eq!(wrong["description"], "app_password: Google refused the sign-in");
    assert_eq!(call(&app.router, "GET", "/features/gmail", None).await["stage"], "NOT_SET_UP");

    let connected = store(&app, "app_password", "abcd efgh ijkl mnop").await;
    assert_eq!(connected["stage"], "READY");
    for uri in ["/features/gmail", "/features", "/harness"] {
        let view = call(&app.router, "GET", uri, None).await.to_string();
        assert!(!view.contains(fake_imap::APP_PASSWORD) && !view.contains(fake_imap::ADDRESS), "{uri}");
    }
    let on = Some(json!({ "on": true, "confirmed": true }));
    call(&app.router, "POST", "/features/gmail/switch", on).await;
    drop(app);

    let app = pa_app::compose(&config, &environment).unwrap();
    let mail = call(&app.router, "GET", "/mail", None).await;
    let ids: Vec<&str> =
        mail["messages"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["1c", "1a"]);

    // Google ends the password: the page says so, and a new one works without a restart.
    let new_login = "AHRlc3QucGVyc29uQGdtYWlsLmNvbQBxcnN0dXZ3eHl6YWJjZGVm";
    imap.state().login = new_login.into();
    imap.state().hang_up = true;
    call(&app.router, "GET", "/mail", None).await;
    let refused = call(&app.router, "GET", "/features/gmail", None).await;
    assert!(refused["problem"].as_str().unwrap().contains("no longer accepts the app password"), "{refused}");
    assert_eq!(store(&app, "address", "other@gmail.com").await["code"], "client-in-use");
    let removed = call(&app.router, "DELETE", "/features/gmail/secrets/app_password", None).await;
    assert_eq!(removed["code"], "client-in-use");
    assert_eq!(store(&app, "app_password", "qrst uvwx yzab cdef").await["problem"], Value::Null);
    let mail = call(&app.router, "GET", "/mail", None).await;
    assert_eq!(mail["messages"].as_array().unwrap().len(), 2, "{mail}");

    call(&app.router, "POST", "/features/gmail/switch", Some(json!({ "on": false }))).await;
    let client = json!({ "installed": { "client_id": "the-client", "client_secret": "the-secret" } });
    let other_way = store(&app, "client", &client.to_string()).await;
    assert_eq!(other_way["stage"], "NOT_SET_UP", "a Google client takes the place of the app password");
    let sync = call(&app.router, "GET", "/sync", None).await.to_string();
    assert!(!sync.contains("gmail"), "the stored credentials do not make Gmail a task Extension: {sync}");
    let after = call(&app.router, "GET", "/mail", None).await;
    assert!(after["messages"].is_null(), "the running Connector has no credentials left: {after}");
}

/// Gmail at one fake server and every other mail account at another.
struct TwoServers {
    gmail: String,
    other: String,
}

impl Environment for TwoServers {
    fn var(&self, name: &str) -> Option<String> {
        match name {
            "GMAIL_IMAP_URL" => Some(self.gmail.clone()),
            "MAIL_IMAP_URL" => Some(self.other.clone()),
            _ => None,
        }
    }
}

fn entry(name: &str, password: &str) -> MailAccountEntry {
    MailAccountEntry {
        name: name.into(),
        address: fake_imap::ADDRESS.into(),
        server: "imap.example.org".into(),
        password: password.into(),
    }
}

/// A stored mail account runs in a process of its own next to Gmail, and each read reaches only the server of its
/// account. Entries that cannot be used do not stop the start.
#[tokio::test]
async fn a_stored_mail_account_is_listed_and_read_next_to_gmail_each_at_its_own_server() {
    let gmail = fake_imap::FakeImap::start().await;
    let other = fake_imap::FakeImap::start_plain().await;
    let environment = TwoServers { gmail: gmail.url(), other: other.url() };
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("dev.db");
    config.notebook.path = String::new();
    config.connectors.gmail.command = Some(connector_gmail());
    {
        let store = std::sync::Arc::new(SqliteStore::open(&config.database.path).unwrap());
        let gmail = ExtensionStorage::new(store.clone(), "gmail");
        gmail.set("GMAIL_ADDRESS", fake_imap::ADDRESS).unwrap();
        gmail.set("GMAIL_APP_PASSWORD", fake_imap::APP_PASSWORD).unwrap();
        let entries = [
            entry("work", fake_imap::APP_PASSWORD),
            entry("work", "second-of-that-name"),
            entry("Not a name", "x"),
            entry("home", "a-wrong-password"),
        ];
        save_mail_accounts(&ExtensionStorage::new(store, MAIL_ACCOUNTS), &entries).unwrap();
    }
    config.connectors.gmail.enabled = true;
    let app = pa_app::compose(&config, &environment).unwrap();

    let accounts = call(&app.router, "GET", "/mail/accounts", None).await;
    let ids: Vec<&str> = accounts.as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["gmail", "mail-work", "mail-home"]);
    assert_eq!((&accounts[1]["name"], &accounts[1]["address"]), (&json!("work"), &json!(fake_imap::ADDRESS)));
    assert_eq!((&accounts[0]["labels"], &accounts[1]["labels"]), (&json!(true), &json!(false)));
    assert!(!accounts.to_string().contains(fake_imap::APP_PASSWORD));

    let list = call(&app.router, "GET", "/mail?account=mail-work", None).await;
    let hits = list["messages"].as_array().unwrap();
    assert_eq!(hits.len(), 3, "{list}");
    assert_eq!(hits[0]["subject"], "third");
    let id = hits[0]["id"].as_str().unwrap();
    assert!(id.starts_with("mail-work_"));
    assert_eq!(gmail.state().commands.len(), 0, "Gmail is not asked");
    let read = call(&app.router, "GET", &format!("/mail/{id}"), None).await;
    assert_eq!((&read["account"], &read["subject"]), (&json!("mail-work"), &json!("third")));

    let commands = other.state().commands.len();
    let list = call(&app.router, "GET", "/mail", None).await;
    assert_eq!(list["messages"][0]["id"], "1c", "{list}");
    let read = call(&app.router, "GET", "/mail/1c", None).await;
    assert_eq!((&read["account"], &read["subject"]), (&json!("gmail"), &json!("Invoice INV-28")));
    let gmail_commands = gmail.state().commands.len();
    assert_eq!(other.state().commands.len(), commands, "the other server is not asked for Gmail");

    let search = async |query: &str| {
        let query: String = query.bytes().map(|byte| format!("%{byte:02x}")).collect();
        call(&app.router, "GET", &format!("/mail?account=mail-work&q={query}"), None).await
    };
    // The searches the backend itself writes, for a person and for a Thread page (`pa_domain::address`).
    let person =
        pa_domain::address::mail_query(&["nobody@example.org".into(), "fake.sender@example.invalid".into()]);
    assert_eq!(search(&person).await["messages"].as_array().unwrap().len(), 4, "the archive too");
    let phrase = pa_domain::address::phrase_query("text of second");
    assert_eq!(search(&phrase).await["messages"][0]["subject"], "second");
    let refused = search("has:attachment").await;
    assert_eq!(refused["code"], "mail-search-refused");
    assert!(refused["description"].as_str().unwrap().contains("Without in:"), "{refused}");
    let wrong = call(&app.router, "GET", "/mail?account=mail-home", None).await;
    assert_eq!(wrong["code"], "mail-sign-in-refused", "a refused login is not a list");
    let foreign = id.replace("mail-work_", "mail-gone_");
    let unknown = call(&app.router, "GET", &format!("/mail/{foreign}"), None).await;
    assert_eq!(unknown["code"], "mail-unavailable");
    let act = call(&app.router, "POST", &format!("/mail/{foreign}/archive"), Some(json!({}))).await;
    assert_eq!(act["code"], "mail-unavailable", "{act}");
    let asked = call(&app.router, "POST", &format!("/mail/{id}/archive"), Some(json!({}))).await;
    assert_eq!((&asked["status"], &asked["connector"]), (&json!("APPROVAL_NEEDED"), &json!("mail-work")));
    assert_eq!(gmail.state().commands.len(), gmail_commands, "nothing of another account reaches Gmail");

    other.state().mails.clear();
    let empty = call(&app.router, "GET", "/mail?account=mail-work", None).await;
    assert_eq!(empty["messages"], json!([]));
    let gone = call(&app.router, "GET", &format!("/mail/{id}"), None).await;
    assert_eq!(gone["code"], "mail-not-found");
    assert!(other.writes().is_empty() && gmail.writes().is_empty());
}

/// Without Gmail the account is still there; with accounts that cannot be read the backend still starts.
#[tokio::test]
async fn a_mail_account_works_without_gmail_and_an_unreadable_list_does_not_stop_the_start() {
    let other = fake_imap::FakeImap::start_plain().await;
    let environment = TwoServers { gmail: String::new(), other: other.url() };
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("dev.db");
    config.notebook.path = String::new();
    config.connectors.gmail.command = Some(connector_gmail());
    let store = std::sync::Arc::new(SqliteStore::open(&config.database.path).unwrap());
    let storage = ExtensionStorage::new(store, MAIL_ACCOUNTS);
    save_mail_accounts(&storage, &[entry("work", fake_imap::APP_PASSWORD)]).unwrap();

    let app = pa_app::compose(&config, &environment).unwrap();
    assert_eq!(call(&app.router, "GET", "/mail", None).await["configured"], false);
    let list = call(&app.router, "GET", "/mail?account=mail-work", None).await;
    assert_eq!((&list["configured"], list["messages"].as_array().unwrap().len()), (&json!(true), 3));
    // The acts work without Gmail too, each with its Approval, and the id of the mail stays the same.
    let id = list["messages"][0]["id"].as_str().unwrap();
    for (act, place) in
        [("archive", "archived"), ("unarchive", "inInbox"), ("spam", "inSpam"), ("unspam", "inInbox")]
    {
        let asked = call(&app.router, "POST", &format!("/mail/{id}/{act}"), Some(json!({}))).await;
        assert_eq!(asked["status"], "APPROVAL_NEEDED", "{asked}");
        let once = Some(json!({ "choice": "ONCE" }));
        let done = call(&app.router, "POST", &format!("/mail/{id}/{act}"), once).await;
        assert_eq!((&done["status"], &done["connector"]), (&json!("DONE"), &json!("mail-work")));
        let mail = call(&app.router, "GET", &format!("/mail/{id}"), None).await;
        for flag in ["inInbox", "archived", "inSpam"] {
            assert_eq!(mail[flag], flag == place, "{act} {flag}");
        }
    }
    assert_eq!(other.writes().len(), 4);
    other.state().no_move = true;
    let refused =
        call(&app.router, "POST", &format!("/mail/{id}/archive"), Some(json!({ "choice": "ONCE" }))).await;
    assert_eq!(refused["code"], "mail-act-refused");
    let harness = call(&app.router, "GET", "/harness", None).await.to_string();
    let features = call(&app.router, "GET", "/features", None).await.to_string();
    let sync = call(&app.router, "GET", "/sync", None).await.to_string();
    for view in [&harness, &features, &sync] {
        assert!(!view.contains(fake_imap::APP_PASSWORD));
    }
    assert!(!sync.contains("mail-accounts"), "the stored accounts do not make it a task Extension: {sync}");
    drop(app);

    storage.set("accounts", "[{\"name\":").unwrap();
    let app = pa_app::compose(&config, &environment).unwrap();
    assert_eq!(call(&app.router, "GET", "/mail/accounts", None).await, json!([]));
    let page = call(&app.router, "GET", "/features/mail-accounts", None).await;
    assert!(page["problem"].as_str().unwrap().contains("could not be read"), "{page}");
    assert_eq!(page["fields"], json!([]));
}

/// A backend with the IMAP program, and every mail account that is not Gmail at one fake server.
fn with_mail_accounts(server: &fake_imap::FakeImap, dir: &tempfile::TempDir) -> (Config, TwoServers) {
    let mut config = Config::default();
    config.database.path = dir.path().join("dev.db");
    config.notebook.path = String::new();
    config.connectors.gmail.command = Some(connector_gmail());
    (config, TwoServers { gmail: String::new(), other: server.url() })
}

async fn add_account(app: &pa_app::App, name: &str, server: &str, password: &str) -> Value {
    let values: Vec<Value> =
        [("name", name), ("address", fake_imap::ADDRESS), ("server", server), ("password", password)]
            .iter()
            .map(|(key, value)| json!({ "key": key, "value": value }))
            .collect();
    call(&app.router, "PUT", "/features/mail-accounts/settings", Some(json!({ "values": values }))).await
}

async fn remove_account(app: &pa_app::App, name: &str) -> Value {
    let uri = "/features/mail-accounts/actions/remove";
    call(&app.router, "POST", uri, Some(json!({ "argument": name }))).await
}

/// The names the page lists, by the actions that remove them.
fn removable(page: &Value) -> Vec<&str> {
    page["actions"].as_array().unwrap().iter().map(|action| action["argument"].as_str().unwrap()).collect()
}

const SERVER: &str = "imap.example.org";

#[tokio::test]
async fn a_mail_account_is_added_only_after_its_server_took_the_login_and_its_password_is_never_shown() {
    let imap = fake_imap::FakeImap::start_plain().await;
    let dir = tempfile::TempDir::new().unwrap();
    let (config, environment) = with_mail_accounts(&imap, &dir);
    let app = pa_app::compose(&config, &environment).unwrap();
    let page = call(&app.router, "GET", "/features/mail-accounts", None).await;
    assert_eq!(page["stage"], "NOT_SET_UP");
    let password = page["fields"].as_array().unwrap().iter().find(|f| f["key"] == "password").unwrap();
    assert_eq!(password["kind"], "PASSWORD");
    assert!(password["note"].as_str().unwrap().contains("not encrypted"));

    let refusal = async |name: &str, server: &str, password: &str| {
        let refused = add_account(&app, name, server, password).await;
        assert_eq!(refused["code"], "invalid-fields", "{refused}");
        let why = refused["description"].as_str().unwrap().to_string();
        assert!(
            !why.contains(fake_imap::ADDRESS) && (password.trim().is_empty() || !why.contains(password)),
            "{why}"
        );
        why.split_once(": ").unwrap().0.to_string()
    };
    for name in ["", "Work", "a_b", "mail-x", "abcdefghijklm", "caf\u{e9}"] {
        assert_eq!(refusal(name, SERVER, fake_imap::APP_PASSWORD).await, "name", "{name}");
    }
    for server in ["", "10.0.0.1", "mail", "imap.example.org:993"] {
        assert_eq!(refusal("work", server, fake_imap::APP_PASSWORD).await, "server", "{server}");
    }
    assert_eq!(refusal("work", SERVER, " ").await, "password");
    assert_eq!(imap.state().logins, 0);
    assert_eq!(refusal("work", SERVER, "a-wrong-password").await, "password");
    for uri in ["/features", "/harness", "/sync", "/mail/accounts", "/features/mail-accounts"] {
        let view = call(&app.router, "GET", uri, None).await.to_string();
        assert!(!view.contains("a-wrong-password") && !view.contains(fake_imap::ADDRESS), "{uri}");
    }
    let file = std::fs::read(&config.database.path).unwrap();
    let wal = std::fs::read(config.database.path.with_extension("db-wal")).unwrap_or_default();
    for bytes in [file, wal] {
        assert!(
            !String::from_utf8_lossy(&bytes).contains("a-wrong-password"),
            "a refused password is not kept"
        );
    }

    let added = add_account(&app, "work", SERVER, fake_imap::APP_PASSWORD).await;
    assert_eq!((&added["stage"], &added["waitsForRestart"]), (&json!("READY"), &json!(true)), "{added}");
    assert_eq!(added["status"], "Restart the backend to use work.");
    assert_eq!(removable(&added), ["work"]);
    assert_eq!(call(&app.router, "GET", "/mail/accounts", None).await, json!([]), "used from the next start");
    assert_eq!(refusal("work", "imap.example.com", fake_imap::APP_PASSWORD).await, "name", "a name in use");
    for uri in ["/features", "/harness", "/sync", "/mail/accounts", "/features/mail-accounts"] {
        let view = call(&app.router, "GET", uri, None).await.to_string();
        assert!(!view.contains(fake_imap::APP_PASSWORD), "{uri}");
    }
    drop(app);

    let app = pa_app::compose(&config, &environment).unwrap();
    let page = call(&app.router, "GET", "/features/mail-accounts", None).await;
    assert_eq!((&page["on"], &page["waitsForRestart"]), (&json!(true), &json!(false)));
    let list = call(&app.router, "GET", "/mail?account=mail-work", None).await;
    assert_eq!(list["messages"].as_array().unwrap().len(), 3, "{list}");
    // With Gmail off, Mail assist can be switched for the account.
    let assist = call(&app.router, "GET", "/features/mail-assist", None).await;
    assert_eq!(assist["waitingFor"], json!([]));

    // The switch applies at once in both directions, and a new account can still be added and removed before a start.
    let switch = async |on: bool| {
        let body = json!({ "on": on, "confirmed": true });
        call(&app.router, "POST", "/features/mail-accounts/switch", Some(body)).await["on"].clone()
    };
    assert_eq!(switch(false).await, false);
    assert_eq!(call(&app.router, "GET", "/mail/accounts", None).await, json!([]));
    assert_eq!(switch(true).await, true);
    let list = call(&app.router, "GET", "/mail?account=mail-work", None).await;
    assert_eq!(list["messages"].as_array().unwrap().len(), 3, "{list}");
    let two = tokio::join!(
        add_account(&app, "home", SERVER, fake_imap::APP_PASSWORD),
        add_account(&app, "club", SERVER, fake_imap::APP_PASSWORD)
    );
    assert!(two.0["code"].is_null() && two.1["code"].is_null(), "{two:?}");
    let page = call(&app.router, "GET", "/features/mail-accounts", None).await;
    let mut names = removable(&page);
    names.sort_unstable();
    assert_eq!(names, ["club", "home", "work"], "two adds at the same time keep both");
    assert_eq!(removable(&remove_account(&app, "home").await).len(), 2);
}

/// Without a restart: the account is off the Mail tab, its mails cannot be read, its Always Approvals are revoked, its
/// password and its drafts are out of the storage and its name stays taken.
#[tokio::test]
async fn a_removed_mail_account_is_gone_at_once_and_its_name_is_not_given_again() {
    let imap = fake_imap::FakeImap::start_plain().await;
    let dir = tempfile::TempDir::new().unwrap();
    let (config, environment) = with_mail_accounts(&imap, &dir);
    let store = std::sync::Arc::new(SqliteStore::open(&config.database.path).unwrap());
    let storage = ExtensionStorage::new(store.clone(), MAIL_ACCOUNTS);
    let entries = [entry("work", fake_imap::APP_PASSWORD), entry("home", fake_imap::APP_PASSWORD)];
    save_mail_accounts(&storage, &entries).unwrap();
    let app = pa_app::compose(&config, &environment).unwrap();
    for connector in ["gmail", "mail-work", "mail-home"] {
        let grant = StandingApproval {
            id: ApprovalId::mint(),
            connector: connector.into(),
            tool: "search_messages".into(),
            session_id: None,
            origin: ApprovalOrigin::Model,
            granted_at: "2026-12-30T08:00:00Z".parse().unwrap(),
        };
        store.grant(&grant).unwrap();
    }
    let list = call(&app.router, "GET", "/mail?account=mail-work", None).await;
    let id = list["messages"][0]["id"].as_str().unwrap().to_string();
    let at_home = id.replace("mail-work_", "mail-home_");
    for mail in [&at_home, &id] {
        let draft = Some(json!({ "body": "Dear Anna" }));
        let saved = call(&app.router, "PUT", &format!("/mail/{mail}/draft"), draft).await;
        assert_eq!(saved["body"], "Dear Anna", "{saved}");
    }

    let page = remove_account(&app, "work").await;

    assert_eq!(removable(&page), ["home"], "{page}");
    let accounts = call(&app.router, "GET", "/mail/accounts", None).await;
    assert_eq!(accounts.as_array().unwrap().len(), 1);
    assert_eq!(accounts[0]["id"], "mail-home");
    let commands = imap.state().commands.len();
    for uri in ["/mail?account=mail-work".to_string(), format!("/mail/{id}")] {
        assert_eq!(call(&app.router, "GET", &uri, None).await["code"], "mail-unavailable", "{uri}");
    }
    let act = call(&app.router, "POST", &format!("/mail/{id}/archive"), Some(json!({}))).await;
    assert_eq!(act["code"], "mail-unavailable");
    assert_eq!(imap.state().commands.len(), commands, "its server is not asked");
    let kept: Vec<String> = store.standing_always().unwrap().into_iter().map(|s| s.connector).collect();
    assert_eq!(kept, ["gmail", "mail-home"]);
    assert!(!storage.get("accounts").unwrap().unwrap().contains("work"));
    let drafts: Vec<String> =
        MailAssistStore::all(store.as_ref()).unwrap().into_iter().map(|draft| draft.mail_id).collect();
    assert_eq!(drafts, [at_home], "a draft nobody can open again is not kept");
    let again = add_account(&app, "work", SERVER, fake_imap::APP_PASSWORD).await;
    assert!(again["description"].as_str().unwrap().starts_with("name: "), "{again}");
    assert_eq!(removable(&remove_account(&app, "work").await), ["home"], "removing it again changes nothing");
}

/// The user changed the password at the service: the Mail tab and the Features page say so, and a new one for the same
/// account works at once, without a restart, and keeps what is stored for the account.
#[tokio::test]
async fn a_password_the_server_no_longer_takes_is_said_and_replaced_without_a_restart() {
    const NEW: &str = "ponmlkjihgfedcba";
    /// Base64 of NUL, the address, NUL, [`NEW`].
    const NEW_LOGIN: &str = "AHRlc3QucGVyc29uQGdtYWlsLmNvbQBwb25tbGtqaWhnZmVkY2Jh";
    let imap = fake_imap::FakeImap::start_plain().await;
    let dir = tempfile::TempDir::new().unwrap();
    let (config, environment) = with_mail_accounts(&imap, &dir);
    let store = std::sync::Arc::new(SqliteStore::open(&config.database.path).unwrap());
    let storage = ExtensionStorage::new(store.clone(), MAIL_ACCOUNTS);
    save_mail_accounts(&storage, &[entry("work", fake_imap::APP_PASSWORD)]).unwrap();
    let app = pa_app::compose(&config, &environment).unwrap();
    let grant = StandingApproval {
        id: ApprovalId::mint(),
        connector: "mail-work".into(),
        tool: "search_messages".into(),
        session_id: None,
        origin: ApprovalOrigin::Model,
        granted_at: "2026-12-30T08:00:00Z".parse().unwrap(),
    };
    store.grant(&grant).unwrap();
    let list = async || call(&app.router, "GET", "/mail?account=mail-work", None).await;
    let page = async || call(&app.router, "GET", "/features/mail-accounts", None).await;
    let id = list().await["messages"][0]["id"].as_str().unwrap().to_string();
    let draft = Some(json!({ "body": "Dear Anna" }));
    call(&app.router, "PUT", &format!("/mail/{id}/draft"), draft).await;
    assert_eq!(page().await["problem"], Value::Null);

    imap.state().login = NEW_LOGIN.into();
    imap.state().hang_up = true;
    let refused = list().await;
    assert_eq!(refused["code"], "mail-sign-in-refused", "{refused}");
    let why = refused["description"].as_str().unwrap();
    assert!(why.contains("no longer takes") && why.contains("Other mail accounts"), "{why}");
    let problem = page().await["problem"].as_str().unwrap().to_string();
    assert!(problem.contains("password of work"), "{problem}");
    let once = Some(json!({ "choice": "ONCE" }));
    let act = call(&app.router, "POST", &format!("/mail/{id}/archive"), once).await;
    assert_eq!(
        (&act["code"], &act["description"]),
        (&json!("mail-sign-in-refused"), &refused["description"])
    );

    let elsewhere = add_account(&app, "work", "imap.example.com", NEW).await;
    let why = elsewhere["description"].as_str().unwrap();
    assert!(why.starts_with("name: ") && why.contains("change its password"), "{why}");
    let wrong = add_account(&app, "work", SERVER, "a-wrong-password").await;
    assert!(wrong["description"].as_str().unwrap().starts_with("password: "), "{wrong}");
    assert!(
        storage.get("accounts").unwrap().unwrap().contains(fake_imap::APP_PASSWORD),
        "the old one is kept"
    );

    let replaced = add_account(&app, "work", SERVER, NEW).await;
    assert_eq!(removable(&replaced), ["work"], "{replaced}");
    assert_eq!((&replaced["problem"], &replaced["waitsForRestart"]), (&Value::Null, &json!(false)));
    assert!(!replaced.to_string().contains(NEW));
    assert_eq!(list().await["messages"].as_array().unwrap().len(), 3, "it works at once");
    let assist = call(&app.router, "GET", &format!("/mail/{id}/assist"), None).await;
    assert_eq!(assist["draft"]["body"], "Dear Anna");
    assert_eq!(store.standing_always().unwrap().len(), 1);
    let stored = storage.get("accounts").unwrap().unwrap();
    assert!(stored.contains(NEW) && !stored.contains(fake_imap::APP_PASSWORD));
}

/// A fake MCP server with one tool, which keeps no sessions.
async fn fake_mcp() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .respond_with(|request: &wiremock::Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            let result = match body["method"].as_str().unwrap() {
                "tools/list" => {
                    json!({ "tools": [{ "name": "lights", "description": "Read the lights.", "inputSchema": { "type": "object" } }] })
                }
                "tools/call" => json!({ "content": [{ "type": "text", "text": "The hall is on." }] }),
                "initialize" => json!({ "protocolVersion": "2025-06-18", "capabilities": {} }),
                _ => return ResponseTemplate::new(202),
            };
            ResponseTemplate::new(200).set_body_json(json!({ "jsonrpc": "2.0", "id": body["id"], "result": result }))
        })
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn a_tool_of_an_mcp_server_the_user_added_is_called_after_an_approval_without_a_restart() {
    let mcp = fake_mcp().await;
    let model = MockServer::start().await;
    Mock::given(path("/v1/chat/completions"))
        .respond_with(|request: &wiremock::Request| {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            if body.get("stream").is_none() {
                return ResponseTemplate::new(500);
            }
            let text = body.to_string();
            let delta = if text.contains("The hall is on.") {
                json!({ "content": "Yes, the hall is on." })
            } else {
                assert!(body["tools"].to_string().contains("mcp-home_lights"));
                json!({ "tool_calls": [{ "index": 0, "id": "c1", "function": { "name": "mcp-home_lights", "arguments": "{\"room\":\"hall\"}" } }] })
            };
            let chunk = json!({ "choices": [{ "delta": delta, "finish_reason": "stop" }] });
            ResponseTemplate::new(200).set_body_raw(format!("data: {chunk}\n\ndata: [DONE]\n\n"), "text/event-stream")
        })
        .mount(&model)
        .await;
    let dir = tempfile::TempDir::new().unwrap();
    let mut config = Config::default();
    config.database.path = dir.path().join("e2e.db");
    config.inference.base_url = model.uri();
    config.inference.embedding_base_url = model.uri();
    let app = pa_app::compose(&config, &NoVars).unwrap();

    let server = json!({ "values": [{ "key": "name", "value": "home" }, { "key": "url", "value": format!("{}/mcp", mcp.uri()) }] });
    let added = call(&app.router, "PUT", "/features/mcp-servers/settings", Some(server)).await;
    assert_eq!(added["stage"], "READY", "{added}");
    let on = json!({ "on": true, "confirmed": true });
    let on = call(&app.router, "POST", "/features/mcp-servers/switch", Some(on)).await;
    assert_eq!(on["on"], true, "{on}");
    let message = json!({ "messages": [{ "role": "USER", "messageId": MessageId::mint().to_string(), "authoredAt": "2026-09-24T10:00:00Z", "text": "Is the hall light on?" }] });
    let receipt = call(&app.router, "POST", "/messages", Some(message)).await;
    let session = SessionId(receipt["sessionId"].as_str().unwrap().to_string());
    app.services.replies.idle(&session).await;

    let calls = |requests: Vec<wiremock::Request>| {
        requests.iter().filter(|r| String::from_utf8_lossy(&r.body).contains("tools/call")).count()
    };
    assert_eq!(calls(mcp.received_requests().await.unwrap()), 0);
    let approvals = &app.services.approvals;
    let pending = pa_application::port::inbound::Approvals::pending(approvals.as_ref()).await.unwrap();
    assert_eq!((pending[0].connector.as_str(), pending[0].tool.as_str()), ("mcp-home", "lights"));
    let once = pa_domain::connector::ApprovalChoice::Once;
    pa_application::port::inbound::Approvals::answer(approvals.as_ref(), pending[0].id, once, None)
        .await
        .unwrap();
    app.services.replies.all_idle().await;

    assert_eq!(calls(mcp.received_requests().await.unwrap()), 1);
    let stored = call(&app.router, "GET", &format!("/sessions/{}", session.0), None).await;
    assert_eq!(stored["messages"][1]["text"], "Yes, the hall is on.", "{stored}");
}

struct WithAgent(std::path::PathBuf);

impl Environment for WithAgent {
    fn var(&self, name: &str) -> Option<String> {
        match name {
            "HOME" => Some(self.0.to_str().unwrap().into()),
            "PATH" => Some(format!("{}:{}", self.0.join("bin").display(), std::env::var("PATH").unwrap())),
            _ => None,
        }
    }
}

#[tokio::test]
async fn work_drafted_in_the_agents_view_runs_in_a_copy_of_the_folder_and_ends_on_a_branch() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::TempDir::new().unwrap();
    let (bin, code) = (dir.path().join("bin"), dir.path().join("code"));
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&code).unwrap();
    std::fs::write(bin.join("pi"), "#!/bin/sh\ncat > brief.txt\necho '{\"type\":\"tool_execution_start\",\"toolName\":\"write\",\"args\":{\"path\":\"brief.txt\"}}'\necho '{\"type\":\"message_end\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"The file is there.\"}]}}'\n").unwrap();
    std::fs::set_permissions(bin.join("pi"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let git = |args: &[&str]| {
        let who = ["-c", "user.name=T", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
        let done =
            std::process::Command::new("git").arg("-C").arg(&code).args(who).args(args).output().unwrap();
        assert!(done.status.success(), "git {args:?}");
        String::from_utf8(done.stdout).unwrap()
    };
    git(&["init", "--quiet"]);
    git(&["commit", "--quiet", "--allow-empty", "-m", "start"]);
    let mut config = Config::default();
    config.database.path = dir.path().join("e2e.db");
    config.inference.base_url = "http://127.0.0.1:9".into();
    config.inference.embedding_base_url = "http://127.0.0.1:9".into();
    let app = pa_app::compose(&config, &WithAgent(dir.path().into())).unwrap();

    let off = call(&app.router, "GET", "/delegations", None).await;
    assert_eq!(off["enabled"], false, "{off}");
    let folder = json!({ "values": [{ "key": "folder", "value": code.to_str().unwrap() }] });
    let saved = call(&app.router, "PUT", "/features/agents/settings", Some(folder)).await;
    assert_eq!(saved["stage"], "READY", "{saved}");
    let on = json!({ "on": true, "confirmed": true });
    call(&app.router, "POST", "/features/agents/switch", Some(on)).await;
    let listed = call(&app.router, "GET", "/delegations", None).await;
    assert_eq!(listed["agents"][0], json!({ "id": "pi", "name": "Pi" }), "{listed}");

    let draft = call(&app.router, "POST", "/delegations", Some(json!({ "brief": "Write it down." }))).await;
    assert_eq!(draft["state"], "DRAFT", "{draft}");
    let start = json!({ "agent": "pi", "folder": listed["folders"][0], "brief": "Write it down." });
    let uri = format!("/delegations/{}/start", draft["id"].as_str().unwrap());
    call(&app.router, "POST", &uri, Some(start)).await;

    let mut ended = Value::Null;
    for _ in 0..400 {
        ended = call(&app.router, "GET", "/delegations", None).await["delegations"][0].clone();
        if !matches!(ended["state"].as_str(), Some("WAITING" | "WORKING")) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert_eq!(ended["state"], "FINISHED", "{ended}");
    assert_eq!(ended["result"], "The file is there.");
    let uri = format!("/delegations/{}/progress", ended["id"].as_str().unwrap());
    let progress = call(&app.router, "GET", &uri, None).await;
    assert_eq!(progress["steps"][0]["text"], "Write brief.txt", "{progress}");
    assert!(progress["resume"].as_str().unwrap().contains("pi --fork"), "{progress}");
    let file = format!("{}:brief.txt", ended["branch"].as_str().unwrap());
    assert_eq!(git(&["show", &file]), "Write it down.");
    let disclosures = call(&app.router, "GET", "/disclosures", None).await;
    assert_eq!(disclosures[0]["connector"], "agents", "{disclosures}");
}
