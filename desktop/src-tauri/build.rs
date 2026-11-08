fn main() {
    let commands = &["status", "restart", "log", "assistant", "update_available", "check_for_updates", "update", "relaunch_pending", "relaunch"];
    let manifest = tauri_build::AppManifest::new().commands(commands);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("tauri-build to run");
}
