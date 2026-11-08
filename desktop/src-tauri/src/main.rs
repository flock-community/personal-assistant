mod login_env;
mod stack;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    thread,
    time::SystemTime,
};

use serde::Deserialize;
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    iterator::Signals,
};
use stack::{CLIENT_PORT, Screen, Stack, Status};
use tauri::{
    AppHandle, Manager, RunEvent, Runtime, State, Url,
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    plugin::{self, TauriPlugin},
};

#[derive(Deserialize, Default)]
struct Config {
    repo_path: Option<PathBuf>,
}

/// The checkout the stack runs from: `repo_path` in the app's config.toml, else the checkout the app was built from.
fn repo_path(config: &Path) -> PathBuf {
    let configured = fs::read_to_string(config)
        .ok()
        .and_then(|text| toml::from_str::<Config>(&text).ok())
        .and_then(|config| config.repo_path);
    let path = match configured {
        Some(path) => match (path.strip_prefix("~"), env::var_os("HOME")) {
            (Ok(rest), Some(home)) => PathBuf::from(home).join(rest),
            _ => path,
        },
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
    };
    path.canonicalize().unwrap_or(path)
}

fn show(app: &AppHandle, status_url: &Url, screen: Screen) {
    let Some(window) = app.get_webview_window("main") else { return };
    let url = match screen {
        Screen::Status => status_url.clone(),
        Screen::Assistant => format!("http://127.0.0.1:{CLIENT_PORT}/").parse().unwrap(),
    };
    if window.url().is_ok_and(|current| current.origin() == url.origin()) {
        return;
    }
    let _ = window.navigate(url);
}

fn open(target: &str) {
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = Command::new(opener).arg(target).spawn();
}

fn open_log(stack: &Stack) {
    open(&stack.log_path().to_string_lossy());
}

/// A link in a reply opens in the browser, so the window never leaves the client and the status view.
fn external_links<R: Runtime>() -> TauriPlugin<R> {
    plugin::Builder::new("external-links")
        .on_navigation(|_, url| {
            let local = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "tauri.localhost"));
            let external = matches!(url.scheme(), "http" | "https" | "mailto") && !local;
            if external {
                open(url.as_str());
            }
            !external
        })
        .build()
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::default(app)?;
    let stack = Submenu::with_items(
        app,
        "Assistant",
        true,
        &[
            &MenuItem::with_id(app, "assistant", "Show the Assistant", true, None::<&str>)?,
            &MenuItem::with_id(app, "status", "Show Status", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "restart", "Restart", true, Some("CmdOrCtrl+Shift+R"))?,
            &MenuItem::with_id(app, "update", "Update…", true, Some("CmdOrCtrl+Shift+U"))?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "log", "Open Log", true, Some("CmdOrCtrl+Shift+L"))?,
        ],
    )?;
    let before_window_and_help = menu.items()?.len().saturating_sub(2);
    menu.insert(&stack, before_window_and_help)?;
    Ok(menu)
}

#[tauri::command]
fn status(stack: State<Arc<Stack>>) -> Status {
    stack.status()
}

#[tauri::command]
fn restart(stack: State<Arc<Stack>>) {
    stack.restart();
}

#[tauri::command]
fn log(stack: State<Arc<Stack>>) {
    open_log(&stack);
}

#[tauri::command]
fn assistant(app: AppHandle, status_url: State<Url>) {
    show(&app, &status_url, Screen::Assistant);
}

#[tauri::command]
fn update_available(stack: State<Arc<Stack>>) -> bool {
    stack.update_available()
}

/// Async so the fetch runs off the main thread and the window stays responsive. Fails when the fetch did.
#[tauri::command]
async fn check_for_updates(stack: State<'_, Arc<Stack>>) -> Result<bool, ()> {
    let stack = stack.inner().clone();
    tauri::async_runtime::spawn_blocking(move || stack.check_for_updates()).await.ok().flatten().ok_or(())
}

struct Launched {
    exe: Option<PathBuf>,
    at: SystemTime,
}

/// Whether the app's binary was rebuilt (`make desktop`) since it started, so a relaunch would run the new one.
#[tauri::command]
fn relaunch_pending(launched: State<Launched>) -> bool {
    launched
        .exe
        .as_ref()
        .and_then(|exe| fs::metadata(exe).and_then(|meta| meta.modified()).ok())
        .is_some_and(|modified| modified > launched.at)
}

#[tauri::command]
fn update(stack: State<Arc<Stack>>) {
    stack.update();
}

/// Quits and opens the app again: the stack stops on the way out and starts afresh, in a rebuilt app when `make
/// desktop` ran since.
#[tauri::command]
fn relaunch(app: AppHandle) {
    app.request_restart();
}

/// A terminal's Ctrl+C (`make desktop-dev`) or a `kill` quits the app as its menu does, so the stack stops with it.
fn quit_on_signal(app: AppHandle) {
    let Ok(mut signals) = Signals::new([SIGINT, SIGTERM, SIGHUP]) else { return };
    thread::spawn(move || {
        if signals.forever().next().is_some() {
            app.exit(0);
        }
    });
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(external_links())
        .invoke_handler(tauri::generate_handler![
            status,
            restart,
            log,
            assistant,
            update_available,
            check_for_updates,
            update,
            relaunch_pending,
            relaunch
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let status_url = app.get_webview_window("main").expect("the main window").url()?;
            let repo = repo_path(&app.path().app_config_dir()?.join("config.toml"));
            let to_screen = {
                let (handle, status_url) = (handle.clone(), status_url.clone());
                move |screen| show(&handle, &status_url, screen)
            };
            let stack = Stack::new(repo, &app.path().app_log_dir()?, Box::new(to_screen))?;
            app.manage(status_url);
            app.manage(Launched { exe: env::current_exe().ok(), at: SystemTime::now() });
            app.manage(stack.clone());
            app.set_menu(menu(&handle)?)?;
            quit_on_signal(handle);
            stack.start();
            stack.watch_for_updates();
            Ok(())
        })
        .on_menu_event(|app, event| {
            let stack = app.state::<Arc<Stack>>();
            match event.id().as_ref() {
                "assistant" if stack.assistant_up() => show(app, &app.state::<Url>(), Screen::Assistant),
                "status" => show(app, &app.state::<Url>(), Screen::Status),
                "restart" => stack.restart(),
                "update" => stack.update(),
                "log" => open_log(&stack),
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("the desktop app to build");
    app.run(|app, event| {
        if let RunEvent::Exit = event {
            app.state::<Arc<Stack>>().stop();
        }
    });
}
