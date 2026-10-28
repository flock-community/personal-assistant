use std::sync::Arc;
use std::time::Duration;

use pa_app::App;
use pa_app::config::{Config, Environment};
use reqwest::redirect::Policy;
use tempfile::TempDir;
use topcoat::router::request::Request;
use topcoat::router::{Body, Router};

struct NoVars;

impl Environment for NoVars {
    fn var(&self, _: &str) -> Option<String> {
        None
    }
}

const PASSPHRASE: &str = "correct horse battery";

struct Gate {
    dir: TempDir,
    config: Config,
    http: reqwest::Client,
}

fn gate(dir: TempDir) -> Gate {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut config = Config::default();
    config.database.path = dir.path().join("vault.db");
    config.database.encrypted = true;
    config.server.port = port;
    let http = reqwest::Client::builder().redirect(Policy::none()).build().unwrap();
    Gate { dir, config, http }
}

impl Gate {
    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.config.server.port)
    }

    /// Starts the gate; the task ends with the application the passphrase opened.
    fn start(&self) -> tokio::task::JoinHandle<anyhow::Result<App>> {
        let config = self.config.clone();
        tokio::spawn(async move { pa_app::vault::unlock(&config, Arc::new(NoVars)).await })
    }

    async fn wait_until_listening(&self) {
        for _ in 0..100 {
            if self.http.get(self.url("/vault/status")).send().await.is_ok() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the gate did not start");
    }

    async fn page(&self, path: &str) -> String {
        self.http.get(self.url(path)).send().await.unwrap().text().await.unwrap()
    }

    /// Posts the form and returns where the gate sent the browser.
    async fn post(&self, path: &str, form: &[(&str, &str)]) -> String {
        // The test passphrases have spaces and nothing else that a form encodes.
        let body =
            form.iter().map(|(k, v)| format!("{k}={}", v.replace(' ', "+"))).collect::<Vec<_>>().join("&");
        let response = self
            .http
            .post(self.url(path))
            .header("content-type", "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 303);
        response.headers()["location"].to_str().unwrap().to_string()
    }
}

async fn get(router: &Router, path: &str) -> String {
    let request = Request::builder().method("GET").uri(path).body(Body::empty()).unwrap();
    let response = router.handle(request).await;
    String::from_utf8_lossy(&topcoat::router::to_bytes(response.into_body(), usize::MAX).await.unwrap())
        .into_owned()
}

#[tokio::test]
async fn the_first_start_asks_for_a_passphrase_and_creates_an_encrypted_database() {
    let gate = gate(TempDir::new().unwrap());
    let started = gate.start();
    gate.wait_until_listening().await;

    assert!(gate.page("/").await.contains("Choose a passphrase"));
    assert!(gate.page("/vault/status").await.contains("setup"));
    assert_eq!(
        gate.post("/vault/setup", &[("passphrase", "short"), ("again", "short")]).await,
        "/?error=short"
    );
    assert_eq!(
        gate.post("/vault/setup", &[("passphrase", PASSPHRASE), ("again", "another passphrase")]).await,
        "/?error=differ"
    );
    assert!(!gate.config.database.path.exists());
    assert_eq!(
        gate.post("/vault/setup", &[("passphrase", PASSPHRASE), ("again", PASSPHRASE)]).await,
        "/opening"
    );

    let app = started.await.unwrap().unwrap();
    let bytes = std::fs::read(&gate.config.database.path).unwrap();
    assert!(!bytes.starts_with(b"SQLite format 3"));
    drop(app);
}

#[tokio::test]
async fn a_later_start_unlocks_only_with_the_passphrase_and_the_unlocked_app_can_lock() {
    let gate = gate(TempDir::new().unwrap());
    let first = gate.start();
    gate.wait_until_listening().await;
    gate.post("/vault/setup", &[("passphrase", PASSPHRASE), ("again", PASSPHRASE)]).await;
    drop(first.await.unwrap().unwrap());

    let started = gate.start();
    gate.wait_until_listening().await;
    assert!(gate.page("/").await.contains("Unlock"));
    assert!(gate.page("/vault/status").await.contains("locked"));
    assert_eq!(gate.post("/vault/unlock", &[("passphrase", "not the passphrase")]).await, "/?error=wrong");
    assert_eq!(gate.post("/vault/unlock", &[("passphrase", PASSPHRASE)]).await, "/opening");
    let app = started.await.unwrap().unwrap();

    assert!(get(&app.router, "/vault/status").await.contains("unlocked"));
    assert!(get(&app.router, "/").await.contains("action=\"/vault/lock\""));
    let request = Request::builder().method("POST").uri("/vault/lock").body(Body::empty()).unwrap();
    app.router.handle(request).await;
    tokio::time::timeout(Duration::from_secs(1), app.shutdown.notified())
        .await
        .expect("the app was told to stop");
    let _ = &gate.dir;
}

#[tokio::test]
async fn a_database_that_is_not_encrypted_is_refused_not_mistaken_for_a_wrong_passphrase() {
    let gate = gate(TempDir::new().unwrap());
    pa_adapters::outbound::persistence::SqliteStore::open(&gate.config.database.path).unwrap();
    let started = gate.start();
    gate.wait_until_listening().await;

    assert_eq!(gate.post("/vault/unlock", &[("passphrase", PASSPHRASE)]).await, "/?error=plain");
    started.abort();
}
