fn main() {
    let commands = &["status", "restart", "log", "assistant", "answer_quit"];
    let manifest = tauri_build::AppManifest::new().commands(commands);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("tauri-build to run");
}
