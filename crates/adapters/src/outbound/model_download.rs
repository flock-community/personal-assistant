//! Downloads a chat model of the catalog from Hugging Face into the folder the model server reads (ADR 0092). `curl`
//! does the transfer, outside the Egress Allowlist, as in the install of Whisper (ADR 0068): Hugging Face redirects to
//! its download hosts, and the backend's own clients follow no redirect. Only a download the user starts runs it. The
//! requests carry the name of the model's repository, and the user's Hugging Face token when they are logged in there.

use std::fs::{self, File};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pa_application::port::outbound::{
    CatalogModel, DownloadRefusal, DownloadableModels, ModelDownload, ModelDownloads, ModelOnDisk,
};
use serde::Deserialize;

use super::program::{self, find, sha256_of};

const HUB: &str = "https://huggingface.co";

/// The Makefile writes and reads the same mark.
const COMPLETE: &str = ".download-complete";

/// Where a download is put together, in the folder of the models. The model server does not look this deep, and every
/// file there keeps the ending `.part` until all are checked.
const STAGING: &str = ".downloads";

/// Left free on the disk: the database is often on the same one.
const HEADROOM: u64 = 2_000_000_000;

/// The user's login at Hugging Face, where its own `hf` program keeps it. Without one, Hugging Face limits the downloads.
#[derive(Clone, Debug, Default)]
pub struct HubToken {
    /// From the environment; it wins over the file.
    pub value: Option<String>,
    /// Where `hf auth login` writes it. Read at each download, so a login needs no restart.
    pub file: Option<PathBuf>,
}

impl HubToken {
    fn read(&self) -> Option<String> {
        let stored = || fs::read_to_string(self.file.as_ref()?).ok();
        let token = self.value.clone().or_else(stored)?.trim().to_string();
        // It becomes a line of curl's configuration.
        let plain = token.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c));
        (plain && !token.is_empty()).then_some(token)
    }
}

pub struct HubDownloads {
    catalog: Vec<CatalogModel>,
    models_dir: PathBuf,
    search_path: Vec<PathBuf>,
    token: HubToken,
    state: Arc<Mutex<ModelDownload>>,
}

impl HubDownloads {
    pub fn new(
        catalog: Vec<CatalogModel>,
        models_dir: PathBuf,
        search_path: Vec<PathBuf>,
        token: HubToken,
    ) -> Self {
        let downloads = Self {
            catalog,
            models_dir,
            search_path,
            token,
            state: Arc::new(Mutex::new(ModelDownload::Idle)),
        };
        downloads.clear_left_over();
        downloads
    }

    /// Removes the parts of a model that `make` has fetched since.
    fn clear_left_over(&self) {
        let staging = self.models_dir.join(STAGING);
        let ready = self.catalog.iter().filter(|model| self.on_disk(model) == ModelOnDisk::Ready);
        let parts: Vec<PathBuf> =
            ready.map(|model| staging.join(&model.name)).filter(|folder| folder.exists()).collect();
        if parts.is_empty() {
            return;
        }
        let Ok(_lock) = lock(&staging) else { return };
        for folder in parts {
            let _ = fs::remove_dir_all(folder);
        }
    }

    fn on_disk(&self, model: &CatalogModel) -> ModelOnDisk {
        let folder = self.models_dir.join(&model.name);
        if folder.join(COMPLETE).exists() {
            ModelOnDisk::Ready
        } else if folder.exists() {
            ModelOnDisk::Unmanaged
        } else if self.models_dir.join(STAGING).join(&model.name).exists() {
            ModelOnDisk::Partial
        } else {
            ModelOnDisk::Absent
        }
    }
}

impl ModelDownloads for HubDownloads {
    fn list(&self) -> DownloadableModels {
        DownloadableModels {
            models: self.catalog.iter().map(|model| (model.clone(), self.on_disk(model))).collect(),
            download: self.state.lock().expect("download state").clone(),
        }
    }

    fn start(&self, model: &str) -> Result<(), DownloadRefusal> {
        let model =
            self.catalog.iter().find(|known| known.name == model).ok_or(DownloadRefusal::NotInCatalog)?;
        // Taken before the look at the disk, so a download that ends now is seen as running or as on disk.
        let mut state = self.state.lock().expect("download state");
        if matches!(*state, ModelDownload::Running { .. }) {
            return Err(DownloadRefusal::Running);
        }
        if matches!(self.on_disk(model), ModelOnDisk::Ready | ModelOnDisk::Unmanaged) {
            return Err(DownloadRefusal::OnDisk);
        }
        *state = ModelDownload::Running { model: model.name.clone(), done: 0, total: 0 };
        let job = Download {
            model: model.clone(),
            models_dir: self.models_dir.clone(),
            search_path: self.search_path.clone(),
            token: Mutex::new(self.token.read()),
            state: self.state.clone(),
        };
        tokio::spawn(async move {
            let outcome = job.run().await;
            if let Err(problem) = &outcome {
                tracing::warn!(problem, model = job.model.name, "the model download stopped");
            }
            job.set(match outcome {
                Ok(()) => ModelDownload::Idle,
                Err(problem) => ModelDownload::Failed { model: job.model.name.clone(), problem },
            });
        });
        Ok(())
    }
}

/// A repository at one commit, as `/api/models/{repo}?blobs=true` describes it.
#[derive(Deserialize)]
struct Repository {
    sha: String,
    siblings: Vec<RemoteFile>,
}

#[derive(Clone, Deserialize)]
struct RemoteFile {
    rfilename: String,
    size: u64,
    /// Set for a large file, such as weights. A small one is checked by its size only.
    lfs: Option<LargeFile>,
}

#[derive(Clone, Deserialize)]
struct LargeFile {
    sha256: String,
}

struct Download {
    model: CatalogModel,
    models_dir: PathBuf,
    search_path: Vec<PathBuf>,
    /// Dropped when Hugging Face refuses it: the models are public.
    token: Mutex<Option<String>>,
    state: Arc<Mutex<ModelDownload>>,
}

impl Download {
    fn set(&self, state: ModelDownload) {
        *self.state.lock().expect("download state") = state;
    }

    fn show(&self, done: u64, total: u64) {
        self.set(ModelDownload::Running { model: self.model.name.clone(), done, total });
    }

    async fn run(&self) -> Result<(), String> {
        let staging = self.models_dir.join(STAGING);
        let folder = staging.join(&self.model.name);
        fs::create_dir_all(&folder)
            .map_err(|_| format!("could not create a folder in {}", self.models_dir.display()))?;
        let lock = lock(&staging)?;

        let repository = self.repository(&lock, &folder).await?;
        let files = wanted(&self.model, &repository)?;
        same_commit(&folder, &repository.sha, &files)
            .map_err(|e| format!("could not prepare the download folder: {e}"))?;
        let total = files.iter().map(|(file, _)| file.size).sum();
        let here: u64 = files.iter().map(|(_, path)| len(&part(&folder.join(path))).unwrap_or(0)).sum();
        self.show(here, total);
        check_space(&folder, total.saturating_sub(here))?;

        let mut done = 0;
        for (file, path) in &files {
            self.fetch(&lock, &repository.sha, file, &folder.join(path), done, total).await?;
            done += file.size;
        }
        self.show(total, total);
        keep(&folder, &files, &self.models_dir.join(&self.model.name))
            .map_err(|e| format!("could not keep the model: {e}"))
    }

    async fn repository(&self, lock: &File, folder: &Path) -> Result<Repository, String> {
        let answer = folder.join(".repository.json");
        let url = format!("{HUB}/api/models/{}?blobs=true", self.model.repo);
        self.curl(lock, &["-o", &answer.display().to_string(), &url]).await?;
        let text = fs::read(&answer).map_err(|_| "Hugging Face sent no list of files".to_string())?;
        let _ = fs::remove_file(&answer);
        serde_json::from_slice(&text)
            .map_err(|_| "Hugging Face sent a list of files that cannot be read".into())
    }

    /// Goes on from what an earlier try left, and keeps what it got when it stops, so the next try does the same.
    async fn fetch(
        &self,
        lock: &File,
        commit: &str,
        file: &RemoteFile,
        to: &Path,
        before: u64,
        total: u64,
    ) -> Result<(), String> {
        let name = &file.rfilename;
        if len(to) == Some(file.size) {
            return Ok(());
        }
        let part = part(to);
        if let Some(parent) = part.parent() {
            fs::create_dir_all(parent).map_err(|_| format!("could not create a folder for {name}"))?;
        }
        // Creating it here covers an empty file, for which curl writes nothing.
        File::options()
            .create(true)
            .append(true)
            .open(&part)
            .map_err(|_| format!("could not write {name}"))?;
        if len(&part).is_some_and(|len| len < file.size) {
            let target = part.display().to_string();
            let url = format!("{HUB}/{}/resolve/{commit}/{name}", self.model.repo);
            let args = ["-C", "-", "-o", &target, &url];
            let transfer = self.curl(lock, &args);
            tokio::pin!(transfer);
            let mut tick = tokio::time::interval(Duration::from_millis(500));
            loop {
                tokio::select! {
                    outcome = &mut transfer => break outcome?,
                    _ = tick.tick() => self.show(before + len(&part).unwrap_or(0), total),
                }
            }
        }
        let checked = part.clone();
        let matches = match &file.lfs {
            None => len(&part) == Some(file.size),
            Some(lfs) => tokio::task::spawn_blocking(move || sha256_of(&checked))
                .await
                .ok()
                .flatten()
                .is_some_and(|(bytes, digest)| bytes == file.size && digest == lfs.sha256),
        };
        if !matches {
            let _ = fs::remove_file(&part);
            return Err(format!(
                "{name} does not match its checksum. Download again to fetch that file anew"
            ));
        }
        Ok(())
    }

    async fn curl(&self, lock: &File, args: &[&str]) -> Result<(), String> {
        let token = self.token.lock().expect("token").clone();
        let answer = self.curl_with(lock, args, token.as_deref()).await;
        match &answer {
            Err(problem) if token.is_some() && problem.ends_with("error: 401") => {
                tracing::warn!("Hugging Face refused the token, so the download goes on without it");
                *self.token.lock().expect("token") = None;
                self.curl_with(lock, args, None).await
            }
            _ => answer,
        }
    }

    async fn curl_with(&self, lock: &File, args: &[&str], token: Option<&str>) -> Result<(), String> {
        let curl = find(&self.search_path, "curl").ok_or("curl is not installed")?;
        let lock = lock.try_clone().map_err(|_| "could not share the lock of the download folder")?;
        // curl drops this header when Hugging Face redirects to its download hosts.
        let config = token.map(|token| format!("header = \"Authorization: Bearer {token}\"\n"));
        // -q leaves out ~/.curlrc, which can hold headers and cookies. A transfer under 1 kB/s for a minute has stalled.
        let fixed = [
            "-q",
            "-K",
            "-",
            "-L",
            "--fail",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--retry",
            "3",
            "--connect-timeout",
            "30",
            "--speed-limit",
            "1024",
            "--speed-time",
            "60",
        ];
        let args = [&fixed[..], args].concat();
        program::run(&self.search_path, &curl, &args, config.as_deref().unwrap_or("\n"), lock.into()).await
    }
}

/// One download at a time on this machine: a second backend, such as the one for development, shares the folder. `curl`
/// holds the lock too, so one that a killed backend left running keeps the next download from writing to its file.
fn lock(staging: &Path) -> Result<File, String> {
    let lock = File::create(staging.join(".lock")).map_err(|_| "could not lock the download folder")?;
    lock.try_lock()
        .map_err(|_| "a download from another run of the backend still goes on. Try again later")?;
    Ok(lock)
}

/// Drops the small files of an earlier try when the repository has a new commit: no checksum tells them apart. A large
/// file stays, since its checksum does.
fn same_commit(folder: &Path, commit: &str, files: &[(RemoteFile, PathBuf)]) -> std::io::Result<()> {
    let mark = folder.join(".commit");
    if fs::read_to_string(&mark).is_ok_and(|earlier| earlier == commit) {
        return Ok(());
    }
    for (_, path) in files.iter().filter(|(file, _)| file.lfs.is_none()) {
        for old in [part(&folder.join(path)), folder.join(path)] {
            if old.exists() {
                fs::remove_file(old)?;
            }
        }
    }
    fs::write(mark, commit)
}

fn len(path: &Path) -> Option<u64> {
    fs::metadata(path).ok().map(|m| m.len())
}

fn part(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".part");
    name.into()
}

/// The files to fetch, each with its place in the folder of the model. The files the catalog names go in the folder
/// itself, where the model server looks for them; without names the repository keeps its layout.
fn wanted(model: &CatalogModel, repository: &Repository) -> Result<Vec<(RemoteFile, PathBuf)>, String> {
    let found: Vec<(RemoteFile, PathBuf)> = if model.files.is_empty() {
        repository.siblings.iter().map(|file| (file.clone(), PathBuf::from(&file.rfilename))).collect()
    } else {
        model
            .files
            .iter()
            .map(|name| {
                let file = repository.siblings.iter().find(|file| file.rfilename == *name);
                let place = Path::new(name).file_name().map(PathBuf::from);
                file.cloned().zip(place).ok_or_else(|| format!("{} no longer has {name}", model.repo))
            })
            .collect::<Result<_, _>>()?
    };
    if found.is_empty() {
        return Err(format!("{} has no files", model.repo));
    }
    // The names come from the network, and become paths on this machine and a part of an address.
    match found.iter().find(|(file, _)| !plain(&file.rfilename)) {
        Some(_) => Err(format!("{} has a file with a name that is not safe to use", model.repo)),
        None => Ok(found),
    }
}

fn plain(name: &str) -> bool {
    name.chars().all(|c| c.is_ascii_alphanumeric() || "._-+/".contains(c))
        && Path::new(name).components().all(|part| matches!(part, Component::Normal(_)))
}

fn check_space(folder: &Path, needed: u64) -> Result<(), String> {
    let Ok(disk) = rustix::fs::statvfs(folder) else { return Ok(()) };
    let free = disk.f_bavail.saturating_mul(disk.f_frsize);
    if free >= needed.saturating_add(HEADROOM) {
        return Ok(());
    }
    let gb = |bytes: u64| bytes.div_ceil(1_000_000_000);
    Err(format!(
        "the disk has {} GB free, and the download needs {} GB",
        free / 1_000_000_000,
        gb(needed + HEADROOM)
    ))
}

/// The files get their names, and the folder moves to where the model server looks, with the mark that it is complete.
fn keep(folder: &Path, files: &[(RemoteFile, PathBuf)], to: &Path) -> std::io::Result<()> {
    for (_, path) in files {
        let part = part(&folder.join(path));
        if part.exists() {
            fs::rename(part, folder.join(path))?;
        }
    }
    fs::remove_file(folder.join(".commit"))?;
    File::create(folder.join(COMPLETE))?;
    fs::rename(folder, to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_that_leaves_the_folder_or_changes_the_address_is_not_used() {
        for name in ["config.json", "UD-Q4_K_XL/model-00001-of-00002.gguf"] {
            assert!(plain(name), "{name}");
        }
        for name in ["../x", "/etc/x", "a/../../x", "a?b", "a#b", "a b", ""] {
            let repository = Repository {
                sha: "c0".into(),
                siblings: vec![RemoteFile { rfilename: name.into(), size: 1, lfs: None }],
            };
            let model = CatalogModel {
                name: "m".into(),
                repo: "o/m".into(),
                size: String::new(),
                files: vec![],
                note: String::new(),
                fits: String::new(),
            };
            assert!(name.is_empty() || wanted(&model, &repository).is_err(), "{name}");
        }
    }

    #[test]
    fn a_download_that_would_fill_the_disk_does_not_start() {
        let dir = tempfile::tempdir().unwrap();
        assert!(check_space(dir.path(), 0).is_ok());
        assert!(check_space(dir.path(), u64::MAX / 2).unwrap_err().starts_with("the disk has"));
    }
}
