//! The encrypted database and the person who holds its passphrase. With `database.encrypted` the backend starts as
//! a gate that serves only the unlock page; a correct passphrase opens the database (SQLCipher) and builds the
//! application, the gate hands the port over, and the backend serves as before. The unlocked backend stops, and so
//! locks, when the user presses Lock or after `database.idle_lock_minutes` without a request.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use pa_adapters::inbound::origin::TrustedOrigins;
use pa_adapters::outbound::persistence::{OpenError, SqliteStore};
use parking_lot::Mutex;
use serde::Deserialize;
use tokio::sync::Notify;
use topcoat::Result;
use topcoat::context::{Cx, app_context};
use topcoat::router::content::{Css, Form, Html, Js, Json};
use topcoat::router::error::{SeeOther, see_other};
use topcoat::router::request::uri;
use topcoat::router::{
    Body, Layer, LayerFuture, Next, Path, Router, RouterBuilder, Slot, layout, page, route,
};
use topcoat::view::{View, view};

use crate::config::{Config, Environment};
use crate::{App, compose_with};

/// What a passphrase must be at least, in characters. The key is derived from it, and nothing else protects the file.
pub const MIN_PASSPHRASE: usize = 12;

const GATE_STYLESHEET: &str = include_str!("../assets/gate.css");
const OPENING_SCRIPT: &str = include_str!("../assets/opening.js");

/// Runs the gate until the passphrase opens the database, and returns the application it built.
pub async fn unlock(config: &Config, environment: Arc<dyn Environment + Send + Sync>) -> anyhow::Result<App> {
    let gate =
        Arc::new(Gate { config: config.clone(), environment, opened: Mutex::new(None), done: Notify::new() });
    let trusted = TrustedOrigins::new(&config.server.trusted_origins)?;
    let router = gate_pages(trusted.guard(Router::builder()).app_context(gate.clone())).build();
    let listener = tokio::net::TcpListener::bind((config.server.host, config.server.port)).await?;
    tracing::info!(address = %listener.local_addr()?, "locked: waiting for the passphrase");
    // The in-flight response, the one that says "opening", finishes before the listener closes.
    topcoat::serve_until(listener, router, async { gate.done.notified().await }).await?;
    gate.opened
        .lock()
        .take()
        .ok_or_else(|| anyhow::anyhow!("the unlock page stopped without opening the database"))
}

/// `personal-assistant import <plain database>`: encrypts a copy of a plain database into `database.path` with a
/// passphrase typed twice on the terminal, so the unlock page opens it. Leaves the plain file; the user deletes it.
pub fn import(config: &Config, plain: &std::path::Path) -> anyhow::Result<()> {
    anyhow::ensure!(
        config.database.encrypted,
        "import writes an encrypted database: set PA_DB_ENCRYPTED=true"
    );
    let target = &config.database.path;
    anyhow::ensure!(
        !target.exists(),
        "{} exists already; import only creates a new database",
        target.display()
    );
    let passphrase = rpassword::prompt_password("Choose a passphrase (nothing can recover it): ")?;
    anyhow::ensure!(passphrase.chars().count() >= MIN_PASSPHRASE, "use at least {MIN_PASSPHRASE} characters");
    anyhow::ensure!(rpassword::prompt_password("Again: ")? == passphrase, "the two passphrases differ");
    SqliteStore::import_plain(plain, target, &passphrase)?;
    println!("Encrypted {} into {}.", plain.display(), target.display());
    println!("Delete {} once the assistant opens with this passphrase.", plain.display());
    Ok(())
}

struct Gate {
    config: Config,
    environment: Arc<dyn Environment + Send + Sync>,
    opened: Mutex<Option<App>>,
    done: Notify,
}

impl Gate {
    fn needs_setup(&self) -> bool {
        !self.config.database.path.exists()
    }

    /// Opens the database with the passphrase. The error is the page's message.
    async fn open(self: &Arc<Self>, passphrase: String) -> std::result::Result<(), &'static str> {
        let gate = self.clone();
        let built = tokio::task::spawn_blocking(move || {
            compose_with(&gate.config, &*gate.environment, Some(&passphrase))
        })
        .await;
        match built {
            Ok(Ok(app)) => {
                *self.opened.lock() = Some(app);
                self.done.notify_one();
                Ok(())
            }
            Ok(Err(error)) => match error.downcast_ref::<OpenError>() {
                Some(OpenError::WrongPassphrase) => {
                    // One guess a second per attempt: the key derivation is slow already, this keeps a guesser slow.
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    Err("wrong")
                }
                Some(OpenError::NotEncrypted) => Err("plain"),
                _ => {
                    tracing::error!(%error, "could not open the database");
                    Err("failed")
                }
            },
            Err(_) => Err("failed"),
        }
    }
}

fn gate(cx: &Cx) -> &Arc<Gate> {
    app_context::<Arc<Gate>>(cx)
}

fn gate_pages(builder: RouterBuilder) -> RouterBuilder {
    builder
        .layout(gate_layout)
        .page(unlock_page)
        .page(opening_page)
        .route(gate_status)
        .route(setup)
        .route(unlock_route)
        .route(gate_stylesheet)
        .route(opening_script)
}

#[layout("/")]
async fn gate_layout(slot: Slot<'_>) -> Result<impl View> {
    Ok(view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8">
                <meta name="viewport" content="width=device-width, initial-scale=1">
                <title>"Milo"</title>
                <link rel="stylesheet" href="/vault/gate.css">
            </head>
            <body>
                <main>(slot)</main>
            </body>
        </html>
    })
}

fn message(code: &str) -> Option<&'static str> {
    Some(match code {
        "wrong" => "That is not the passphrase.",
        "short" => "Use at least 12 characters.",
        "differ" => "The two passphrases differ.",
        "plain" => "The database at this path is not encrypted. Move it away, or turn encryption off.",
        "failed" => "The assistant could not open its database. See the logs.",
        _ => return None,
    })
}

fn error_code(cx: &Cx) -> Option<String> {
    uri(cx).query()?.split('&').find_map(|pair| pair.strip_prefix("error=")).map(str::to_string)
}

#[page("/")]
async fn unlock_page(cx: &Cx) -> Result<impl View> {
    let first_run = gate(cx).needs_setup();
    let error = error_code(cx).as_deref().and_then(message);
    Ok(view! {
        if first_run {
            <h1>"Choose a passphrase"</h1>
            <p>"Everything the assistant keeps is encrypted with this passphrase, and nothing can recover it. If you lose it, the data is gone."</p>
            <form method="post" action="/vault/setup">
                <input type="password" name="passphrase" aria-label="Passphrase" autocomplete="new-password" autofocus="" required="">
                <input type="password" name="again" aria-label="Passphrase again" autocomplete="new-password" required="">
                <button type="submit">"Set passphrase"</button>
            </form>
        } else {
            <h1>"Unlock"</h1>
            <p>"Your data is encrypted on disk. Enter the passphrase to open it."</p>
            <form method="post" action="/vault/unlock">
                <input type="password" name="passphrase" aria-label="Passphrase" autocomplete="current-password" autofocus="" required="">
                <button type="submit">"Unlock"</button>
            </form>
        }
        if let Some(error) = error {
            <p class="error" role="alert">(error)</p>
        }
    })
}

#[page("/opening")]
async fn opening_page() -> Result<impl View> {
    Ok(view! {
        <h1>"Opening…"</h1>
        <script src="/vault/opening.js"></script>
    })
}

#[route(GET "/vault/status")]
async fn gate_status(cx: &Cx) -> Result<Json<serde_json::Value>> {
    let state = if gate(cx).needs_setup() { "setup" } else { "locked" };
    Ok(Json(serde_json::json!({ "state": state })))
}

#[derive(Deserialize)]
struct SetupForm {
    passphrase: String,
    again: String,
}

#[route(POST "/vault/setup")]
async fn setup(cx: &Cx, Form(form): Form<SetupForm>) -> Result<SeeOther> {
    let gate = gate(cx);
    let refused = if !gate.needs_setup() {
        Some("failed")
    } else if form.passphrase != form.again {
        Some("differ")
    } else if form.passphrase.chars().count() < MIN_PASSPHRASE {
        Some("short")
    } else {
        gate.open(form.passphrase).await.err()
    };
    Ok(see_other(refused.map_or("/opening".to_string(), |code| format!("/?error={code}"))))
}

#[derive(Deserialize)]
struct UnlockForm {
    passphrase: String,
}

#[route(POST "/vault/unlock")]
async fn unlock_route(cx: &Cx, Form(form): Form<UnlockForm>) -> Result<SeeOther> {
    let gate = gate(cx);
    let refused = if gate.needs_setup() { Some("failed") } else { gate.open(form.passphrase).await.err() };
    Ok(see_other(refused.map_or("/opening".to_string(), |code| format!("/?error={code}"))))
}

#[route(GET "/vault/gate.css")]
async fn gate_stylesheet() -> Result<Css<&'static str>> {
    Ok(Css(GATE_STYLESHEET))
}

#[route(GET "/vault/opening.js")]
async fn opening_script() -> Result<Js<&'static str>> {
    Ok(Js(OPENING_SCRIPT))
}

/// When the backend last did something for the user.
pub struct Activity {
    start: Instant,
    last_millis: AtomicU64,
}

impl Activity {
    pub fn new() -> Self {
        Self { start: Instant::now(), last_millis: AtomicU64::new(0) }
    }

    pub fn touch(&self) {
        self.last_millis.store(self.start.elapsed().as_millis() as u64, Ordering::Relaxed);
    }

    pub fn idle_for(&self) -> Duration {
        self.start.elapsed().saturating_sub(Duration::from_millis(self.last_millis.load(Ordering::Relaxed)))
    }
}

impl Default for Activity {
    fn default() -> Self {
        Self::new()
    }
}

/// Counts every request as activity except the unlock status check, which an unattended page would keep making.
struct IdleActivity(Arc<Activity>);

impl Layer for IdleActivity {
    fn path(&self) -> Option<&Path> {
        None
    }

    fn handle<'a>(&'a self, cx: &'a Cx, body: Body, next: Next<'a>) -> LayerFuture<'a> {
        if uri(cx).path() != "/vault/status" {
            self.0.touch();
        }
        next.run(cx, body)
    }
}

/// What a request handler stops the backend with.
struct Shutdown(Arc<Notify>);

/// The routes and the idle clock of an unlocked encrypted backend; the pages grow a Lock button.
pub fn locking(builder: RouterBuilder, activity: Arc<Activity>, shutdown: Arc<Notify>) -> RouterBuilder {
    builder
        .app_context(pa_web::Lockable)
        .app_context(Shutdown(shutdown))
        .layer(IdleActivity(activity))
        .route(unlocked_status)
        .route(lock)
}

#[route(GET "/vault/status")]
async fn unlocked_status() -> Result<Json<serde_json::Value>> {
    Ok(Json(serde_json::json!({ "state": "unlocked" })))
}

/// Stops the backend. The database was never in the clear outside the process, so there is nothing to wipe; the
/// container restarts into the unlock page.
#[route(POST "/vault/lock")]
async fn lock(cx: &Cx) -> Result<Html<&'static str>> {
    app_context::<Shutdown>(cx).0.notify_one();
    Ok(Html(
        "<!DOCTYPE html><meta charset=\"utf-8\"><title>Milo</title><p>Locked. Reload this page to unlock.</p>",
    ))
}

/// Stops the backend after `minutes` without a request. Zero never.
pub fn stop_when_idle(activity: Arc<Activity>, shutdown: Arc<Notify>, minutes: u64) {
    if minutes == 0 {
        return;
    }
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            if activity.idle_for() > Duration::from_secs(minutes * 60) {
                tracing::info!(minutes, "idle: locking");
                shutdown.notify_one();
                return;
            }
        }
    });
}
