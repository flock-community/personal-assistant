use std::{
    convert::Infallible,
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    thread,
};

use pa_stack::{CLIENT_PORT, Launched, Screen, Source, Stack, Status, Updater, control};
use serde::Deserialize;
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    iterator::Signals,
};
use tauri::{
    AppHandle, Manager, RunEvent, Runtime, State, Url, WindowEvent,
    async_runtime::block_on,
    menu::{Menu, MenuItem, MenuItemKind, PredefinedMenuItem, Submenu},
    plugin::{self, TauriPlugin},
    webview::PageLoadEvent,
};
use tauri_plugin_updater::UpdaterExt;

#[derive(Deserialize, Default)]
struct Config {
    repo_path: Option<PathBuf>,
    /// The remembered answer to whether the model server keeps running after the app quits; unset asks each time.
    keep_model_server: Option<bool>,
    /// The model a packaged app's backend asks the model server for.
    model: Option<String>,
}

/// The path of the app's config.toml.
struct ConfigPath(PathBuf);

/// Whether the model server keeps running after this quit, once that is settled.
#[derive(Default)]
struct KeepModelServer(Mutex<Option<bool>>);

fn read_config(path: &Path) -> Config {
    fs::read_to_string(path).ok().and_then(|text| toml::from_str(&text).ok()).unwrap_or_default()
}

/// Writes `keep_model_server` into the app's config.toml, beside what it holds. A file that does not parse is left as
/// it is.
fn remember_keep_model_server(path: &Path, keep: bool) -> Result<(), String> {
    let mut table = match fs::read_to_string(path) {
        Ok(text) => toml::from_str::<toml::Table>(&text)
            .map_err(|e| format!("{} does not parse: {e}", path.display()))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => toml::Table::new(),
        Err(e) => return Err(e.to_string()),
    };
    table.insert("keep_model_server".into(), keep.into());
    let text = toml::to_string(&table).map_err(|e| e.to_string())?;
    fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))
        .and_then(|()| fs::write(path, text))
        .map_err(|e| e.to_string())
}

/// Settles whether the model server keeps running when the app quits without asking: on a signal or a relaunch.
pub fn keep_model_server_without_asking(app: &AppHandle, keep: bool) {
    app.state::<KeepModelServer>().0.lock().unwrap().get_or_insert(keep);
}

/// The checkout the stack runs from: `repo_path` in the app's config.toml, else the checkout the app was built from.
fn repo_path(config: &Path) -> PathBuf {
    let path = match read_config(config).repo_path {
        Some(path) => match (path.strip_prefix("~"), env::var_os("HOME")) {
            (Ok(rest), Some(home)) => PathBuf::from(home).join(rest),
            _ => path,
        },
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
    };
    path.canonicalize().unwrap_or(path)
}

/// A packaged app (ADR 0079) when the backend is a sidecar beside the app's own binary, where Tauri puts `externalBin`;
/// else the checkout of [`repo_path`].
fn source(app: &AppHandle, config: &Path, resources: &Path) -> Source {
    let bin = env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    match bin.filter(|bin| bin.join("personal-assistant").is_file()) {
        Some(bin) => Source::Packaged {
            bin,
            client: resources.join("client"),
            model: read_config(config).model,
            updater: updater(app),
        },
        None => Source::Checkout(repo_path(config)),
    }
}

/// Update in a packaged app (ADR 0082): the Tauri updater reads the release's `latest.json`, which
/// tauri.appimage.conf.json points at, and checks the AppImage's signature against its public key.
// ponytail: the endpoint is a release of a private repository, which an app outside the team cannot read; where the
// releases go for outside users is the owner's decision, and changes only that endpoint.
fn updater(app: &AppHandle) -> Updater {
    let (checking, installing) = (app.clone(), app.clone());
    Updater {
        check: Box::new(move || {
            block_on(async { checking.updater()?.check().await })
                .map(|update| update.is_some())
                .map_err(|e| e.to_string())
        }),
        install: Box::new(move || install(&installing)),
    }
}

/// Replaces the AppImage with the newer version and relaunches into it, as Restart does, keeping the model server.
fn install(app: &AppHandle) -> Result<Infallible, String> {
    let update = block_on(async { app.updater()?.check().await })
        .map_err(|e| e.to_string())?
        .ok_or("the release offers no newer version")?;
    app.state::<Arc<Stack>>().note(&format!("installing version {}", update.version));
    block_on(update.download_and_install(|_, _| {}, || {})).map_err(|e| e.to_string())?;
    keep_model_server_without_asking(app, true);
    app.restart()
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

/// The Chat menu's items, which the client runs (client/src/ui/shortcuts.ts). The ids are its `MenuCommand`s.
const CLIENT_COMMANDS: [&str; 6] = ["new-chat", "palette", "mail", "calendar", "notebook", "settings"];

/// Hands a Chat menu item to the client as a DOM event. The Status screen has no listener, so there it does nothing.
fn send_to_client(app: &AppHandle, command: &str) {
    let Some(window) = app.get_webview_window("main") else { return };
    let _ = window
        .eval(format!("window.dispatchEvent(new CustomEvent('pa:shortcut', {{ detail: '{command}' }}))"));
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::default(app)?;
    let chat = Submenu::with_items(
        app,
        "Chat",
        true,
        &[
            &MenuItem::with_id(app, "new-chat", "New Chat", true, Some("CmdOrCtrl+N"))?,
            &MenuItem::with_id(app, "palette", "Command Palette…", true, Some("CmdOrCtrl+K"))?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "mail", "Mail", true, Some("CmdOrCtrl+Shift+M"))?,
            &MenuItem::with_id(app, "calendar", "Calendar", true, Some("CmdOrCtrl+Shift+C"))?,
            &MenuItem::with_id(app, "notebook", "Notebook", true, Some("CmdOrCtrl+Shift+N"))?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "settings", "Settings…", true, Some("CmdOrCtrl+,"))?,
        ],
    )?;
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
    menu.insert_items(&[&chat, &stack], before_window_and_help)?;
    own_quit(app, &menu)?;
    Ok(menu)
}

/// Swaps the default menu's Quit for one that goes through `AppHandle::exit`. On macOS the default one ends the app
/// without a `RunEvent::ExitRequested`, so the question whether the model server keeps running would be skipped.
/// Predefined items do not say what they are, so Quit is found by its label ("Quit <app>" on macOS, "&Quit" on Linux).
fn own_quit(app: &AppHandle, menu: &Menu<tauri::Wry>) -> tauri::Result<()> {
    for item in menu.items()? {
        let Some(submenu) = item.as_submenu() else { continue };
        for (position, item) in submenu.items()?.iter().enumerate() {
            let MenuItemKind::Predefined(predefined) = item else { continue };
            let label = predefined.text()?.trim_start_matches('&').to_owned();
            if label.starts_with("Quit") {
                submenu.remove(predefined)?;
                submenu
                    .insert(&MenuItem::with_id(app, "quit", label, true, Some("CmdOrCtrl+Q"))?, position)?;
            }
        }
    }
    Ok(())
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

/// The answer to the quit question: keep the model server running or stop it, and quit; or `None` to stay.
#[tauri::command]
fn answer_quit(app: AppHandle, stack: State<Arc<Stack>>, keep: Option<bool>, remember: bool) {
    let Some(keep) = keep else {
        stack.cancel_quit();
        if stack.assistant_up() {
            show(&app, &app.state::<Url>(), Screen::Assistant);
        }
        return;
    };
    if remember && let Err(e) = remember_keep_model_server(&app.state::<ConfigPath>().0, keep) {
        stack.note(&format!("could not remember the answer: {e}"));
    }
    *app.state::<KeepModelServer>().0.lock().unwrap() = Some(keep);
    app.exit(0);
}

/// Update and Restart from the client: a relaunch is pending once `make desktop` rebuilt the app.
struct Window(AppHandle);

impl control::Host for Window {
    fn relaunch_pending(&self) -> bool {
        self.0.state::<Launched>().relaunch_pending()
    }

    fn relaunch(&self) {
        keep_model_server_without_asking(&self.0, true);
        self.0.request_restart();
    }
}

/// A terminal's Ctrl+C (`make desktop-dev`) or a `kill` quits the app as its menu does, so the stack stops with it. No
/// one is there to answer the quit question: the remembered answer holds, else the model server stops.
fn quit_on_signal(app: AppHandle) {
    let Ok(mut signals) = Signals::new([SIGINT, SIGTERM, SIGHUP]) else { return };
    thread::spawn(move || {
        if signals.forever().next().is_some() {
            let remembered = read_config(&app.state::<ConfigPath>().0).keep_model_server;
            keep_model_server_without_asking(&app, remembered.unwrap_or(false));
            app.exit(0);
        }
    });
}

/// With the `webdriver` feature, `PA_DESKTOP_CLIENT_URL` is the client a demo is recorded against. The app then starts
/// no stack, no control endpoint and no Assistant menu, so nothing starts the user's own backend on :18080.
#[cfg(feature = "webdriver")]
fn demo_client() -> Option<Url> {
    let url = env::var("PA_DESKTOP_CLIENT_URL").ok()?;
    Some(url.parse().unwrap_or_else(|e| panic!("PA_DESKTOP_CLIENT_URL {url:?} is not a URL: {e}")))
}

#[cfg(not(feature = "webdriver"))]
fn demo_client() -> Option<Url> {
    None
}

fn main() {
    let builder = tauri::Builder::default();
    #[cfg(feature = "webdriver")]
    let builder = builder.plugin(tauri_plugin_wdio_webdriver::init());
    let app = builder
        .plugin(external_links())
        // The client shows shortcut hints only in this window, where the Chat menu sends the shortcuts.
        .on_page_load(|webview, payload| {
            if payload.event() == PageLoadEvent::Finished {
                let _ = webview.eval("document.documentElement.dataset.desktop = ''");
            }
        })
        .invoke_handler(tauri::generate_handler![status, restart, log, assistant, answer_quit])
        // Closing the window quits the app through the same question as Quit.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                window.app_handle().exit(0);
            }
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let status_url = app.get_webview_window("main").expect("the main window").url()?;
            let config = app.path().app_config_dir()?.join("config.toml");
            let source = source(&handle, &config, &app.path().resource_dir()?);
            // Only the packaged app has the updater's config (tauri.appimage.conf.json).
            if let Source::Packaged { .. } = source {
                handle.plugin(tauri_plugin_updater::Builder::new().build())?;
            }
            app.manage(ConfigPath(config));
            app.manage(KeepModelServer::default());
            let to_screen = {
                let (handle, status_url) = (handle.clone(), status_url.clone());
                move |screen| show(&handle, &status_url, screen)
            };
            let stack = Stack::new(source, &app.path().app_log_dir()?, Box::new(to_screen))?;
            app.manage(status_url);
            app.manage(Launched::now());
            app.manage(stack.clone());
            if let Some(client) = demo_client() {
                app.get_webview_window("main").expect("the main window").navigate(client)?;
                quit_on_signal(handle);
                return Ok(());
            }
            app.set_menu(menu(&handle)?)?;
            control::serve(stack.clone(), Window(handle.clone()));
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
                "quit" => app.exit(0),
                id if CLIENT_COMMANDS.contains(&id) => send_to_client(app, id),
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("the desktop app to build");
    app.run(|app, event| match event {
        RunEvent::ExitRequested { code, api, .. } => {
            let stack = app.state::<Arc<Stack>>();
            let settled = app.state::<KeepModelServer>();
            let mut keep = settled.0.lock().unwrap();
            if keep.is_none() && stack.owns_model_server() {
                match read_config(&app.state::<ConfigPath>().0).keep_model_server {
                    Some(remembered) => *keep = Some(remembered),
                    // `None` is the last window gone, with nowhere to ask; `exit` and Quit bring a code.
                    None if code.is_some() => {
                        api.prevent_exit();
                        stack.ask_to_quit();
                    }
                    None => *keep = Some(false),
                }
            }
        }
        RunEvent::Exit => {
            let keep = app.state::<KeepModelServer>().0.lock().unwrap().unwrap_or(false);
            app.state::<Arc<Stack>>().quit(keep);
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_the_answer_beside_the_other_settings() {
        let dir = env::temp_dir().join(format!("pa-desktop-config-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");
        remember_keep_model_server(&path, true).unwrap();
        assert_eq!(read_config(&path).keep_model_server, Some(true));

        fs::write(&path, "repo_path = \"~/pa\"\nkeep_model_server = true\n").unwrap();
        remember_keep_model_server(&path, false).unwrap();
        let config = read_config(&path);
        assert_eq!((config.repo_path, config.keep_model_server), (Some("~/pa".into()), Some(false)));

        fs::write(&path, "repo_path = ").unwrap();
        assert!(remember_keep_model_server(&path, true).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "repo_path = ");
        let _ = fs::remove_dir_all(&dir);
    }
}
