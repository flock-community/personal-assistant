//! Demo mode (ADR 0073): the composed backend reads mail, the calendar and tasks from the fixtures in `demo/` and keeps
//! its data in the demo folder, whatever the configuration says elsewhere.

use std::path::PathBuf;

use pa_app::config::{Config, Encryption, Environment};
use serde_json::{Value, json};
use topcoat::router::request::Request;
use topcoat::router::{Body, Router};

/// An environment that names the user's own database, Notebook, Vault and calendar, as `make assistant` would.
struct UsersOwn;

impl Environment for UsersOwn {
    fn var(&self, name: &str) -> Option<String> {
        match name {
            "PA_DB_PATH" => Some("/nonexistent/personal-assistant.db".into()),
            "PA_DB_ENCRYPTION" => Some("key-file".into()),
            "NOTEBOOK_PATH" => Some("/nonexistent/notebook".into()),
            "PA_VAULT_PATH" => Some("/nonexistent/vault".into()),
            "CALENDAR_ICS_URL" => Some("https://calendar.invalid/secret.ics".into()),
            "GMAIL_REFRESH_TOKEN" => Some("not-for-the-demo".into()),
            _ => None,
        }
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

fn demo_config(dir: &tempfile::TempDir) -> Config {
    let text = format!(
        "[demo]\nenabled = true\nfixtures = {:?}\nfolder = {:?}\n\n[connectors.gmail]\nenabled = true\n\n[place]\nlocation = \"Utrecht\"\nzone = \"Europe/Amsterdam\"\n",
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo"),
        dir.path().join("run"),
    );
    let mut config = Config::parse(&text).unwrap();
    // As Config::load does after the file: the environment, then demo mode over it.
    config.database.path = "/nonexistent/personal-assistant.db".into();
    config.database.encryption = Encryption::KeyFile;
    config.with_demo()
}

#[test]
fn demo_mode_keeps_the_database_notebook_and_vault_in_the_demo_folder() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("demo.toml");
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo");
    std::fs::write(
        &path,
        format!("[demo]\nenabled = true\nfixtures = {fixtures:?}\nfolder = {:?}\n", dir.path().join("run")),
    )
    .unwrap();
    struct WithFile<'a>(&'a std::path::Path);
    impl Environment for WithFile<'_> {
        fn var(&self, name: &str) -> Option<String> {
            match name {
                "PA_CONFIG" => Some(self.0.display().to_string()),
                other => UsersOwn.var(other),
            }
        }
    }
    let config = Config::load(&WithFile(&path)).unwrap();
    let run = dir.path().join("run");
    assert_eq!(config.database.path, run.join("demo.db"));
    assert_eq!(config.database.encryption, Encryption::Off);
    assert_eq!(config.notebook.path, run.join("notebook").display().to_string());
    assert_eq!(config.vault.path, run.join("vault").display().to_string());
    assert_eq!(config.calendar.ics_url, "");
    assert_eq!(config.transcription.base_url, "");
    let relative = Config::parse("[demo]\nenabled = true\nfolder = \".demo\"\n").unwrap().with_demo();
    assert!(
        std::path::Path::new(&relative.vault.path).is_absolute(),
        "the Vault takes an absolute path only"
    );
    assert_eq!(config.gmail_environment(&UsersOwn).unwrap(), None);
}

/// `tailscale serve --https=10000` in front of the demo client: the page's origin carries the port.
#[tokio::test]
async fn the_demo_configuration_trusts_the_tailnet_name_on_any_port_and_no_other_site() {
    let dir = tempfile::TempDir::new().unwrap();
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo/demo.toml");
    let mut config = Config::parse(&std::fs::read_to_string(file).unwrap()).unwrap();
    config.demo.fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo");
    config.demo.folder = dir.path().join("run");
    let app = pa_app::compose(&config, &UsersOwn).unwrap();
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
    for origin in
        ["https://desktop.tail1234.ts.net:10000", "https://desktop.tail1234.ts.net", "http://localhost:5173"]
    {
        assert_ne!(post_from(origin).await, 403, "{origin}");
    }
    for origin in ["https://evil.example:10000", "http://desktop.tail1234.ts.net:10000"] {
        assert_eq!(post_from(origin).await, 403, "{origin}");
    }
}

#[tokio::test]
async fn the_mail_tab_and_the_calendar_answer_from_the_fixtures() {
    let dir = tempfile::TempDir::new().unwrap();
    let config = demo_config(&dir);
    let app = pa_app::compose(&config, &UsersOwn).unwrap();
    assert!(dir.path().join("run/demo.db").is_file());
    assert!(dir.path().join("run/vault/Projects/Harbour app redesign.md").is_file());

    let inbox = call(&app.router, "GET", "/mail", None).await;
    assert_eq!(inbox["configured"], true);
    assert_eq!(inbox["messages"][0]["subject"], "Onboarding flow: feedback from the client");
    assert_eq!(
        inbox["messages"].as_array().unwrap().len(),
        12,
        "the two archived mails are not in the inbox"
    );
    let id = inbox["messages"][0]["id"].as_str().unwrap();
    let mail = call(&app.router, "GET", &format!("/mail/{id}"), None).await;
    assert!(mail["body"].as_str().unwrap().contains("permissions screen"));

    // The fixture calendar reaches the store through the Sync of its Extension (ADR 0077).
    app.calendar_sync.run().await;
    let calendar = call(&app.router, "GET", "/calendar", None).await;
    assert_eq!(calendar["configured"], true);
    let titles: Vec<&str> =
        calendar["events"].as_array().unwrap().iter().map(|e| e["title"].as_str().unwrap()).collect();
    assert!(titles.contains(&"Client review: onboarding flow"), "{titles:?}");
    assert!(!titles.contains(&"Sprint planning"), "yesterday's event is not upcoming");
}

#[tokio::test]
async fn the_demo_task_manager_is_kept_and_a_task_created_here_reaches_it() {
    let dir = tempfile::TempDir::new().unwrap();
    let config = demo_config(&dir);
    let app = pa_app::compose(&config, &UsersOwn).unwrap();
    let views = call(&app.router, "GET", "/sync", None).await;
    let todoist = views.as_array().unwrap().iter().find(|v| v["id"] == "todoist").unwrap();
    assert_eq!(todoist["tokenSet"], true, "the demo stores a token, so the Features page offers to connect");

    call(&app.router, "POST", "/sync/todoist/connect", None).await;
    let settings = json!({ "keepAll": true, "projectIds": [], "intervalMinutes": 5 });
    call(&app.router, "PUT", "/sync/todoist/settings", Some(settings)).await;
    let sync = app.services.sync.get("todoist").unwrap();
    sync.run().await;

    let tasks = call(&app.router, "GET", "/tasks", None).await;
    let titles: Vec<&str> = tasks.as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap()).collect();
    assert!(titles.contains(&"Send revised onboarding flow to Jules"), "{titles:?}");
    let projects = call(&app.router, "GET", "/projects", None).await;
    let work = projects.as_array().unwrap().iter().find(|p| p["title"] == "Harbour app").unwrap();

    let draft = json!({ "title": "Prepare questions for the client review", "projectId": work["projectId"] });
    let created = call(&app.router, "POST", "/tasks", Some(draft)).await;
    assert_eq!(created["title"], "Prepare questions for the client review");
    sync.run().await;

    let tasks = call(&app.router, "GET", "/tasks", None).await;
    let made = tasks.as_array().unwrap().iter().find(|t| t["taskId"] == created["taskId"]).unwrap();
    assert_eq!(made["linked"], "todoist", "the Sync sent the create to the demo task manager");
    assert_eq!(made["pending"], false);
}

/// The demo has its fixture mailbox only: an account in its database reaches no server.
#[tokio::test]
async fn the_demo_starts_no_other_mail_account() {
    use pa_adapters::outbound::connector::{MAIL_ACCOUNTS, MailAccountEntry, save_mail_accounts};
    use pa_adapters::outbound::persistence::SqliteStore;
    use pa_application::port::outbound::ExtensionStorage;

    let dir = tempfile::TempDir::new().unwrap();
    let config = demo_config(&dir);
    drop(pa_app::compose(&config, &UsersOwn).unwrap());
    let store = std::sync::Arc::new(SqliteStore::open(&dir.path().join("run/demo.db")).unwrap());
    let word = || "work".to_string();
    let entry = MailAccountEntry {
        name: word(),
        address: word(),
        server: "imap.example.org".into(),
        password: word(),
    };
    save_mail_accounts(&ExtensionStorage::new(store, MAIL_ACCOUNTS), &[entry]).unwrap();

    let app = pa_app::compose(&config, &UsersOwn).unwrap();
    let accounts = call(&app.router, "GET", "/mail/accounts", None).await;
    let ids: Vec<&str> = accounts.as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["gmail"]);
    let page = call(&app.router, "GET", "/features/mail-accounts", None).await;
    assert_eq!(page["code"], "feature-not-found", "the demo adds no account");
}
