//! ADR 0092: a chat model of the catalog is fetched with curl, resumed after an interruption, checked, and only then
//! put where the model server looks.

use std::path::Path;
use std::time::Duration;

use pa_adapters::outbound::model_download::{HubDownloads, HubToken};
use pa_application::port::outbound::{
    CatalogModel, DownloadRefusal, HubLogin, ModelDownload, ModelDownloads, ModelOnDisk,
};

/// The SHA-256 of "abcdef".
const SHA: &str = "bef57ec7f53a6d40beb640a780a639c83bc29ac8a9816f1fc6c5c6dcd93c4721";

struct Hub {
    bin: tempfile::TempDir,
    models: tempfile::TempDir,
}

impl Hub {
    /// A `curl` that answers for Hugging Face: the list of files, and "abcdef" for each file, from the byte the file on
    /// disk ends at. While `cut` exists it writes three bytes of a file and fails. It logs each address.
    fn new(files: &str) -> Self {
        let hub = Self { bin: tempfile::tempdir().unwrap(), models: tempfile::tempdir().unwrap() };
        std::fs::write(
            hub.bin.path().join("list.json"),
            format!(r#"{{"sha":"c0ffee","siblings":[{files}]}}"#),
        )
        .unwrap();
        // Linked, not written: a program that is written while another test starts one can fail with "text file busy".
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-curl.sh");
        std::os::unix::fs::symlink(script, hub.bin.path().join("curl")).unwrap();
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-hf.sh");
        std::os::unix::fs::symlink(script, hub.bin.path().join("hf")).unwrap();
        hub
    }

    fn downloads(&self, files: &[&str]) -> HubDownloads {
        let model = CatalogModel {
            name: "gemma".into(),
            repo: "org/gemma-GGUF".into(),
            size: "6 B".into(),
            files: files.iter().map(ToString::to_string).collect(),
            note: String::new(),
            fits: String::new(),
        };
        let path = vec![self.bin.path().into(), "/usr/bin".into(), "/bin".into()];
        let token = HubToken { value: None, file: Some(self.bin.path().join("token")) };
        HubDownloads::new(vec![model], self.models.path().into(), path, token)
    }

    fn cut(&self, cut: bool) {
        let file = self.bin.path().join("cut");
        if cut { std::fs::write(file, "").unwrap() } else { std::fs::remove_file(file).unwrap() }
    }

    fn log(&self) -> Vec<String> {
        let log = std::fs::read_to_string(self.bin.path().join("log")).unwrap_or_default();
        log.lines().map(str::to_string).collect()
    }

    fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.models.path().join(path)).ok()
    }
}

fn weights(name: &str, sha: &str) -> String {
    format!(r#"{{"rfilename":"{name}","size":6,"lfs":{{"sha256":"{sha}","size":6}}}}"#)
}

async fn finished(downloads: &HubDownloads) -> ModelDownload {
    for _ in 0..200 {
        let state = downloads.list().download;
        if !matches!(state, ModelDownload::Running { .. }) {
            return state;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the download did not finish");
}

fn on_disk(downloads: &HubDownloads) -> ModelOnDisk {
    downloads.list().models[0].1
}

fn complete(models: &Path) -> bool {
    models.join("gemma/.download-complete").exists()
}

#[tokio::test]
async fn the_named_files_land_in_the_folder_of_the_model_at_one_commit_with_the_mark_make_reads() {
    let hub = Hub::new(&[weights("Q4/a.gguf", SHA), weights("other.gguf", SHA)].join(","));
    let downloads = hub.downloads(&["Q4/a.gguf"]);
    assert_eq!(on_disk(&downloads), ModelOnDisk::Absent);

    downloads.start("gemma").unwrap();
    assert_eq!(downloads.start("gemma"), Err(DownloadRefusal::Running));
    assert_eq!(finished(&downloads).await, ModelDownload::Idle);

    assert_eq!(on_disk(&downloads), ModelOnDisk::Ready);
    assert!(complete(hub.models.path()));
    assert_eq!(hub.read("gemma/a.gguf").as_deref(), Some("abcdef"));
    assert_eq!(
        hub.log(),
        [
            "https://huggingface.co/api/models/org/gemma-GGUF?blobs=true",
            "https://huggingface.co/org/gemma-GGUF/resolve/c0ffee/Q4/a.gguf",
        ]
    );
    assert_eq!(downloads.start("gemma"), Err(DownloadRefusal::OnDisk));
    assert_eq!(downloads.start("llama"), Err(DownloadRefusal::NotInCatalog));
}

#[tokio::test]
async fn an_interrupted_download_goes_on_after_a_restart_from_the_byte_it_stopped_at() {
    let config = r#"{"rfilename":"config.json","size":6}"#;
    let hub = Hub::new(&[weights("model.safetensors", SHA), config.to_string()].join(","));
    hub.cut(true);
    let downloads = hub.downloads(&[]);
    downloads.start("gemma").unwrap();
    assert_eq!(
        finished(&downloads).await,
        ModelDownload::Failed {
            model: "gemma".into(),
            problem: "curl failed: curl: (18) transfer closed".into()
        }
    );
    assert_eq!(hub.read(".downloads/gemma/model.safetensors.part").as_deref(), Some("abc"));
    assert_eq!(hub.read("gemma/model.safetensors"), None);

    hub.cut(false);
    let restarted = hub.downloads(&[]);
    assert_eq!(on_disk(&restarted), ModelOnDisk::Partial);
    restarted.start("gemma").unwrap();
    assert_eq!(finished(&restarted).await, ModelDownload::Idle);
    assert_eq!(hub.read("gemma/model.safetensors").as_deref(), Some("abcdef"));
    assert_eq!(hub.read("gemma/config.json").as_deref(), Some("abcdef"));
}

#[tokio::test]
async fn the_login_at_hugging_face_is_sent_out_of_sight_and_a_refused_one_is_left_out() {
    let hub = Hub::new(&weights("a.gguf", SHA));
    let read = |name: &str| std::fs::read_to_string(hub.bin.path().join(name)).unwrap_or_default();
    std::fs::write(hub.bin.path().join("token"), "hf_secret\n").unwrap();
    let downloads = hub.downloads(&["a.gguf"]);
    downloads.start("gemma").unwrap();
    assert_eq!(finished(&downloads).await, ModelDownload::Idle);
    assert_eq!(read("input").matches("header = \"Authorization: Bearer hf_secret\"").count(), 2);
    assert!(!read("args").contains("hf_secret"), "the list of processes shows the arguments");

    std::fs::remove_dir_all(hub.models.path().join("gemma")).unwrap();
    std::fs::write(hub.bin.path().join("refuse"), "").unwrap();
    downloads.start("gemma").unwrap();
    assert_eq!(finished(&downloads).await, ModelDownload::Idle);
}

async fn login_after(downloads: &HubDownloads) -> HubLogin {
    for _ in 0..200 {
        let login = downloads.list().login;
        if !matches!(login, HubLogin::Waiting { .. }) {
            return login;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the login did not finish");
}

#[tokio::test]
async fn the_user_logs_in_with_a_code_in_the_browser_and_the_next_download_uses_the_login() {
    let hub = Hub::new(&weights("a.gguf", SHA));
    let mark = |name: &str| std::fs::write(hub.bin.path().join(name), "hf_renewed\n").unwrap();
    let downloads = hub.downloads(&["a.gguf"]);
    assert_eq!(downloads.list().login, HubLogin::LoggedOut { problem: None });

    downloads.log_in().await;
    let waiting = HubLogin::Waiting { url: "https://hf.co/oauth/device".into(), code: "ABCD-1234".into() };
    assert_eq!(downloads.list().login, waiting);
    downloads.log_in().await;
    assert_eq!(downloads.list().login, waiting, "a second click asks again");

    mark("approved");
    assert_eq!(login_after(&downloads).await, HubLogin::LoggedIn);

    mark("renewed");
    downloads.start("gemma").unwrap();
    assert_eq!(finished(&downloads).await, ModelDownload::Idle);
    let sent = std::fs::read_to_string(hub.bin.path().join("input")).unwrap();
    assert!(sent.contains("Bearer hf_renewed"), "hf renews the token: {sent}");
}

#[tokio::test]
async fn a_login_that_does_not_work_says_why() {
    let hub = Hub::new("");
    let downloads = hub.downloads(&[]);
    std::fs::write(hub.bin.path().join("old"), "").unwrap();
    downloads.log_in().await;
    let HubLogin::LoggedOut { problem: Some(problem) } = downloads.list().login else { panic!() };
    assert!(problem.contains("Update it"), "{problem}");

    std::fs::remove_file(hub.bin.path().join("old")).unwrap();
    downloads.log_in().await;
    std::fs::write(hub.bin.path().join("expired"), "").unwrap();
    let problem = Some("The login was not finished. Try again".to_string());
    assert_eq!(login_after(&downloads).await, HubLogin::LoggedOut { problem });

    std::fs::remove_file(hub.bin.path().join("hf")).unwrap();
    downloads.log_in().await;
    let HubLogin::LoggedOut { problem: Some(problem) } = downloads.list().login else { panic!() };
    assert!(problem.contains("not installed"), "{problem}");
}

#[tokio::test]
async fn a_small_file_of_an_earlier_commit_is_fetched_again() {
    let hub = Hub::new(r#"{"rfilename":"config.json","size":6}"#);
    let staging = hub.models.path().join(".downloads/gemma");
    std::fs::create_dir_all(&staging).unwrap();
    std::fs::write(staging.join(".commit"), "01d").unwrap();
    std::fs::write(staging.join("config.json.part"), "ABCDEF").unwrap();

    let downloads = hub.downloads(&[]);
    downloads.start("gemma").unwrap();
    assert_eq!(finished(&downloads).await, ModelDownload::Idle);
    assert_eq!(hub.read("gemma/config.json").as_deref(), Some("abcdef"));
}

#[tokio::test]
async fn a_curl_that_outlives_the_backend_keeps_the_next_download_out() {
    let hub = Hub::new(&weights("a.gguf", SHA));
    let staging = hub.models.path().join(".downloads");
    std::fs::create_dir_all(&staging).unwrap();
    let lock = std::fs::File::create(staging.join(".lock")).unwrap();
    lock.try_lock().unwrap();
    let mut orphan = std::process::Command::new("sleep").arg("30").stdin(lock).spawn().unwrap();

    let downloads = hub.downloads(&["a.gguf"]);
    downloads.start("gemma").unwrap();
    let ModelDownload::Failed { problem, .. } = finished(&downloads).await else { panic!() };
    assert!(problem.contains("still goes on"), "{problem}");

    orphan.kill().unwrap();
    orphan.wait().unwrap();
    downloads.start("gemma").unwrap();
    assert_eq!(finished(&downloads).await, ModelDownload::Idle);
}

#[tokio::test]
async fn the_parts_of_a_model_that_make_fetched_since_are_removed() {
    let hub = Hub::new("");
    let staging = hub.models.path().join(".downloads/gemma");
    std::fs::create_dir_all(&staging).unwrap();
    std::fs::write(staging.join("a.gguf.part"), "abc").unwrap();
    std::fs::create_dir(hub.models.path().join("gemma")).unwrap();
    std::fs::write(hub.models.path().join("gemma/.download-complete"), "").unwrap();

    hub.downloads(&["a.gguf"]);
    assert!(!staging.exists());
}

#[tokio::test]
async fn a_file_that_does_not_match_its_checksum_is_deleted_and_the_model_is_not_kept() {
    let hub = Hub::new(&weights("a.gguf", &"0".repeat(64)));
    let downloads = hub.downloads(&["a.gguf"]);
    downloads.start("gemma").unwrap();

    let ModelDownload::Failed { problem, .. } = finished(&downloads).await else { panic!() };
    assert!(problem.starts_with("a.gguf does not match its checksum"), "{problem}");
    assert_eq!(hub.read(".downloads/gemma/a.gguf.part"), None);
    assert!(!complete(hub.models.path()));
}

#[tokio::test]
async fn a_folder_without_the_mark_is_left_alone() {
    let hub = Hub::new(&weights("a.gguf", SHA));
    std::fs::create_dir(hub.models.path().join("gemma")).unwrap();
    let downloads = hub.downloads(&["a.gguf"]);

    assert_eq!(on_disk(&downloads), ModelOnDisk::Unmanaged);
    assert_eq!(downloads.start("gemma"), Err(DownloadRefusal::OnDisk));
    assert!(hub.log().is_empty());
}
