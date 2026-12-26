//! ADR 0092: a chat model of the catalog is fetched with curl, resumed after an interruption, checked, and only then
//! put where the model server looks.

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::time::Duration;

use pa_adapters::outbound::model_download::HubDownloads;
use pa_application::port::outbound::{
    CatalogModel, DownloadRefusal, ModelDownload, ModelDownloads, ModelOnDisk,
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
        let script = r#"#!/bin/sh
here=$(dirname "$0")
while [ $# -gt 1 ]; do [ "$1" = -o ] && out=$2; shift; done
echo "$1" >> "$here/log"
case "$1" in *'?blobs=true') exec /bin/cp "$here/list.json" "$out";; esac
if [ -e "$here/cut" ]; then printf abc >> "$out"; echo "curl: (18) transfer closed" >&2; exit 18; fi
at=$(/usr/bin/wc -c < "$out")
printf abcdef | /usr/bin/tail -c +$((at + 1)) >> "$out"
"#;
        let curl = hub.bin.path().join("curl");
        std::fs::write(&curl, script).unwrap();
        std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).unwrap();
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
        HubDownloads::new(vec![model], self.models.path().into(), path)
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
