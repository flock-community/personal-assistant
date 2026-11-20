//! ADR 0052: the backend starts whisper.cpp's whisper-server on demand, only with what is installed, and uses a server
//! that already answers as it is.

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pa_adapters::outbound::transcription::{WhisperProcess, WhisperProcessConfig};
use pa_application::port::outbound::{InstallRefusal, NotReady, SpeechServer, SpeechServerState};
use pa_application::testing::InMemoryStore;
use pa_application::transcription::speech_model;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A port nothing listens on.
const CLOSED: &str = "http://127.0.0.1:9";

fn process(base_url: &str, models_dir: &Path, search_path: Vec<PathBuf>) -> WhisperProcess {
    let config = WhisperProcessConfig {
        base_url: base_url.into(),
        language: "auto".into(),
        models_dir: models_dir.into(),
        program: None,
        search_path,
    };
    WhisperProcess::new(config, Arc::new(InMemoryStore::default())).unwrap()
}

/// A `whisper-server` in `dir` that exits at once, as one that cannot load its model does.
fn program_that_exits(dir: &Path) {
    let program = dir.join("whisper-server");
    std::fs::write(&program, "#!/bin/sh\nexit 1\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[tokio::test]
async fn without_the_program_or_the_model_nothing_starts_and_the_status_says_what_is_missing() {
    let models = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let small = speech_model("small").unwrap();
    let whisper = process(CLOSED, models.path(), vec![bin.path().into()]);

    let status = whisper.status().await;
    assert_eq!((status.program, status.installed, status.server), (None, vec![], SpeechServerState::Stopped));
    assert_eq!(
        whisper.ready(small).await,
        Err(NotReady::NotInstalled("whisper-server is not installed".into()))
    );

    program_that_exits(bin.path());
    assert_eq!(
        whisper.ready(small).await,
        Err(NotReady::NotInstalled("The model small is not installed".into()))
    );

    // A file of another size is a download that did not finish.
    let file = std::fs::File::create(models.path().join("ggml-small.bin")).unwrap();
    file.set_len(small.bytes - 1).unwrap();
    assert!(whisper.status().await.installed.is_empty());
}

#[tokio::test]
async fn a_server_that_exits_while_it_loads_is_unavailable_and_stopped() {
    let models = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let small = speech_model("small").unwrap();
    program_that_exits(bin.path());
    let file = std::fs::File::create(models.path().join(small.file_name())).unwrap();
    file.set_len(small.bytes).unwrap();
    let whisper = process(CLOSED, models.path(), vec![bin.path().into()]);
    assert_eq!(whisper.status().await.installed, ["small"]);

    assert_eq!(
        whisper.ready(small).await,
        Err(NotReady::Failed("whisper-server stopped while it loaded the model".into()))
    );
    assert_eq!(whisper.status().await.server, SpeechServerState::Stopped);
    assert!(!models.path().join("whisper-server.pid").exists());
}

#[tokio::test]
async fn a_server_another_program_runs_is_used_as_it_is_and_never_stopped() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let models = tempfile::tempdir().unwrap();
    let whisper = process(&server.uri(), models.path(), vec![]);

    assert_eq!(whisper.ready(speech_model("large-v3-turbo").unwrap()).await, Ok(()));
    whisper.stop().await;
    assert_eq!(whisper.status().await.server, SpeechServerState::Elsewhere);
}

#[tokio::test]
async fn a_server_address_off_this_machine_is_never_started_or_installed() {
    let models = tempfile::tempdir().unwrap();
    let whisper = process("http://studio.invalid:8002", models.path(), vec![]);
    let small = speech_model("small").unwrap();

    assert!(matches!(whisper.ready(small).await, Err(NotReady::Failed(_))));
    assert_eq!(whisper.install(small), Err(InstallRefusal::NotConfigured));
    assert_eq!(whisper.status().await.installer, None);
}
