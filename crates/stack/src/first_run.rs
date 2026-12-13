//! What a packaged app downloads on its first run (ADR 0079, ADR 0081): the pinned prebuilt `llama-server`, a chat
//! model that fits the machine and the embedding model, each checked against its size and SHA-256 before it is kept.

use std::{
    fs::{self, File},
    io::Read,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use serde::Serialize;
use sha2::{Digest, Sha256};

/// The Makefile's `LLAMA_CPP_TAG`. llama.cpp publishes its prebuilt binaries under the build tag of the same commit.
pub const LLAMA_CPP_TAG: &str = "v1.1.1";
const LLAMA_CPP_BUILD: &str = "b12977";
pub const EMBED_PORT: u16 = 8001;
const GIB: u64 = 1 << 30;
/// Room beside the model's weights: the context, the embedding model, the backend and the desktop.
const HEADROOM: u64 = 4 * GIB;
/// The VRAM the catalog's offload flags were measured with (an RTX 4070, Makefile). A smaller GPU gets `--fit`.
const TUNED_VRAM: u64 = 12 * GIB;

/// A file as its host publishes it: the size and the SHA-256 the download must have.
pub struct Download {
    pub file: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

/// A model of the Makefile's llama.cpp catalog, served by the router under `name`.
pub struct Model {
    pub name: &'static str,
    pub repo: &'static str,
    pub gguf: Download,
    pub mmproj: Option<Download>,
    /// The Makefile's `CPU_MOE_`, `CPU_OT_` or `NGL_` flags, for a GPU of [`TUNED_VRAM`] or more.
    pub gpu: &'static [(&'static str, &'static str)],
    /// The Makefile's `PRESET_` keys.
    pub preset: &'static [(&'static str, &'static str)],
}

impl Model {
    pub fn bytes(&self) -> u64 {
        self.gguf.bytes + self.mmproj.as_ref().map_or(0, |m| m.bytes)
    }

    fn files(&self) -> impl Iterator<Item = &Download> {
        std::iter::once(&self.gguf).chain(&self.mmproj)
    }

    fn url(&self, download: &Download) -> String {
        format!("https://huggingface.co/{}/resolve/main/{}", self.repo, download.file)
    }
}

/// The Makefile's `MODELS_ALL` in its order, which is the order of preference. Sizes and hashes are the `lfs` fields of
/// `https://huggingface.co/api/models/<repo>/tree/main`.
pub static MODELS: [Model; 4] = [
    Model {
        name: "gemma-4-26b-a4b-it-Q4_K_M",
        repo: "unsloth/gemma-4-26B-A4B-it-GGUF",
        gguf: Download {
            file: "gemma-4-26B-A4B-it-UD-Q4_K_M.gguf",
            bytes: 16_947_541_728,
            sha256: "f2c28b3dc4776931ac6f879e11f203dec637ea0f14267a86ec8f6165f63f293f",
        },
        mmproj: Some(Download {
            file: "mmproj-F16.gguf",
            bytes: 1_193_058_784,
            sha256: "418a6d8723067cd712235facbbc5cba6c8fbbd413fc1292d2aace5a027d5a42f",
        }),
        gpu: &[("n-gpu-layers", "99"), ("n-cpu-moe", "99")],
        preset: &[],
    },
    Model {
        name: "Qwen3.6-35B-A3B-Q4_K_M",
        repo: "unsloth/Qwen3.6-35B-A3B-GGUF",
        gguf: Download {
            file: "Qwen3.6-35B-A3B-UD-Q4_K_M.gguf",
            bytes: 22_134_528_992,
            sha256: "ac0e2c1189e055faa36eff361580e79c5bd6f8e76bffb4ce547f167d53e31a61",
        },
        mmproj: Some(Download {
            file: "mmproj-F16.gguf",
            bytes: 899_283_680,
            sha256: "8971ee4f331ff0a4c609374f32984b3d4e6dc086c0aa35f1d637fad1829e887f",
        }),
        gpu: &[("n-gpu-layers", "99"), ("n-cpu-moe", "28")],
        preset: &[],
    },
    Model {
        name: "Qwen3.8-27B-Q4_K_M",
        repo: "unsloth/Qwen3.8-27B-GGUF",
        gguf: Download {
            file: "Qwen3.8-27B-UD-Q4_K_M.gguf",
            bytes: 16_564_259_744,
            sha256: "1bce504dfecd84153666928a41d8a66706f0158d3a317bc5196b72819d7dc529",
        },
        mmproj: Some(Download {
            file: "mmproj-F16.gguf",
            bytes: 927_607_488,
            sha256: "cbb841a9ee0636b2ec172f5bb8df2ea8dfeb01e90fe7c6126581d662a0b4e43e",
        }),
        gpu: &[("n-gpu-layers", "32")],
        preset: &[
            ("ubatch-size", "512"),
            ("temp", "0.7"),
            ("top-p", "0.8"),
            ("top-k", "20"),
            ("min-p", "0"),
            ("presence-penalty", "1.5"),
        ],
    },
    Model {
        name: "Inkling-2-Mini-Q4_K_M",
        repo: "unsloth/Inkling-2-Mini-GGUF",
        gguf: Download {
            file: "Inkling-2-Mini-UD-Q4_K_M.gguf",
            bytes: 16_610_544_608,
            sha256: "78fcedcf93c5d1bfe83e225513b71392bb52259be0eaa5f8899c856a2e5834ae",
        },
        mmproj: Some(Download {
            file: "mmproj-F16.gguf",
            bytes: 639_348_160,
            sha256: "3bff75ffeb2d6e0371ba7bd42e30d26a7d98aea681fa44b03b5a20891cfa2c5f",
        }),
        gpu: &[("n-gpu-layers", "99"), ("override-tensor", r"blk\.([0-5]|1[89]|2[0-3])\.ffn_.*_exps.*=CPU")],
        preset: &[
            ("ubatch-size", "64"),
            ("no-op-offload", "true"),
            ("temp", "1.0"),
            ("top-p", "1.0"),
            ("top-k", "0"),
            ("min-p", "0"),
            ("reasoning-effort", "low"),
        ],
    },
];

/// The Makefile's `EMBED_MODEL` (ADR 0017), served on [`EMBED_PORT`] on the CPU.
pub static EMBEDDING: Model = Model {
    name: "Qwen3-Embedding-0.6B-Q8_0",
    repo: "Qwen/Qwen3-Embedding-0.6B-GGUF",
    gguf: Download {
        file: "Qwen3-Embedding-0.6B-Q8_0.gguf",
        bytes: 639_150_592,
        sha256: "06507c7b42688469c4e7298b0a1e16deff06caf291cf0a5b278c308249c3e439",
    },
    mmproj: None,
    gpu: &[],
    preset: &[],
};

/// llama.cpp's prebuilt Linux x64 archives of [`LLAMA_CPP_BUILD`]. The hashes are of the release assets as downloaded.
const LLAMA_CPU: Download = Download {
    file: "llama-b12977-bin-ubuntu-x64.tar.gz",
    bytes: 23_770_604,
    sha256: "59087e9af2e630a53bc41949c297b69a34d8c2b5aa6b60e1aa1fe11804d0a76b",
};
const LLAMA_VULKAN: Download = Download {
    file: "llama-b12977-bin-ubuntu-vulkan-x64.tar.gz",
    bytes: 36_505_403,
    sha256: "0c594d3959fc30b3bec61f7a6a488552bc78d97f3793ebd9e96400a4c168381a",
};

pub fn model(name: &str) -> Option<&'static Model> {
    MODELS.iter().find(|model| model.name == name)
}

/// The memory a model can use, and whether llama.cpp reaches the GPU through Vulkan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Machine {
    pub ram: u64,
    pub vram: u64,
    pub vulkan: bool,
}

impl Machine {
    pub fn detect() -> Self {
        let ram = fs::read_to_string("/proc/meminfo").ok().and_then(|text| mem_total(&text)).unwrap_or(0);
        Self { ram, vram: vram(), vulkan: vulkan() }
    }

    /// The memory the weights can take: the RAM, and the VRAM when llama-server can use the GPU.
    fn budget(&self) -> u64 {
        self.ram + if self.vulkan { self.vram } else { 0 }
    }

    pub fn fits(&self, model: &Model) -> bool {
        model.bytes() + HEADROOM <= self.budget()
    }

    /// The first model of the catalog that fits, else the smallest.
    pub fn propose(&self) -> &'static Model {
        MODELS
            .iter()
            .find(|model| self.fits(model))
            .unwrap_or_else(|| MODELS.iter().min_by_key(|model| model.bytes()).expect("a catalog"))
    }

    pub fn describe(&self) -> String {
        let gb = |bytes: u64| bytes as f64 / 1e9;
        match (self.vram, self.vulkan) {
            (0, _) => format!("{:.0} GB of memory, no GPU found", gb(self.ram)),
            (vram, true) => format!("{:.0} GB of memory and a GPU with {:.0} GB", gb(self.ram), gb(vram)),
            (vram, false) => {
                format!(
                    "{:.0} GB of memory; a GPU with {:.0} GB, but no Vulkan driver",
                    gb(self.ram),
                    gb(vram)
                )
            }
        }
    }

    fn llama_asset(&self) -> &'static Download {
        if self.vulkan { &LLAMA_VULKAN } else { &LLAMA_CPU }
    }
}

fn mem_total(meminfo: &str) -> Option<u64> {
    let line = meminfo.lines().find_map(|line| line.strip_prefix("MemTotal:"))?;
    line.trim().strip_suffix("kB")?.trim().parse::<u64>().ok().map(|kb| kb * 1024)
}

/// `nvidia-smi`'s total in MiB per GPU, else the VRAM an AMD driver lists in sysfs; 0 when neither answers.
/// ponytail: an Intel GPU shares the RAM and counts as none.
fn vram() -> u64 {
    let nvidia = Command::new("nvidia-smi")
        .args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"])
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| nvidia_vram(&String::from_utf8_lossy(&output.stdout)));
    nvidia.filter(|&bytes| bytes > 0).unwrap_or_else(|| {
        fs::read_dir("/sys/class/drm")
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|card| fs::read_to_string(card.path().join("device/mem_info_vram_total")).ok())
            .filter_map(|text| text.trim().parse::<u64>().ok())
            .max()
            .unwrap_or(0)
    })
}

fn nvidia_vram(csv: &str) -> u64 {
    csv.lines().filter_map(|line| line.trim().parse::<u64>().ok()).sum::<u64>() * 1024 * 1024
}

/// The Vulkan build loads `libvulkan.so.1`, and needs a driver for a real GPU: Mesa's `lvp` runs on the CPU.
fn vulkan() -> bool {
    let loader = ["/usr/lib/x86_64-linux-gnu", "/usr/lib64", "/usr/lib", "/lib/x86_64-linux-gnu"]
        .iter()
        .any(|dir| Path::new(dir).join("libvulkan.so.1").exists());
    let drivers: Vec<String> = ["/usr/share/vulkan/icd.d", "/etc/vulkan/icd.d"]
        .iter()
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    vulkan_usable(loader, &drivers)
}

fn vulkan_usable(loader: bool, drivers: &[String]) -> bool {
    loader && drivers.iter().any(|name| name.ends_with(".json") && !name.starts_with("lvp"))
}

/// Where a packaged app keeps what it downloads, in its XDG data folder.
pub struct Layout {
    pub data: PathBuf,
}

impl Layout {
    pub fn llama_server(&self) -> PathBuf {
        self.llama_dir().join("llama-server")
    }

    fn llama_dir(&self) -> PathBuf {
        self.data.join("llama.cpp").join(LLAMA_CPP_TAG)
    }

    pub fn file(&self, model: &Model, download: &Download) -> PathBuf {
        self.data.join("models").join(model.name).join(download.file)
    }

    pub fn router_dir(&self) -> PathBuf {
        self.data.join("llama-router")
    }

    /// The downloads `model` still needs: llama-server, the embedding model and the model's files. A file is kept only
    /// after its check, so one on disk needs nothing.
    pub fn missing(&self, model: &'static Model, machine: &Machine) -> Vec<Missing> {
        let llama = (!self.llama_server().is_file()).then(|| Missing {
            label: format!("llama-server {LLAMA_CPP_TAG}"),
            url: format!(
                "https://github.com/ggml-org/llama.cpp/releases/download/{LLAMA_CPP_BUILD}/{}",
                machine.llama_asset().file
            ),
            download: machine.llama_asset(),
            to: self.data.join("llama.cpp").join(machine.llama_asset().file),
            unpack: Some(self.llama_dir()),
        });
        let models = [&EMBEDDING, model].into_iter().flat_map(|model| {
            model
                .files()
                .map(move |download| (model, download))
                .filter(|(model, download)| !self.file(model, download).is_file())
        });
        llama
            .into_iter()
            .chain(models.map(|(model, download)| Missing {
                label: format!("{} ({})", model.name, download.file),
                url: model.url(download),
                download,
                to: self.file(model, download),
                unpack: None,
            }))
            .collect()
    }
}

/// One download that a first run still needs.
pub struct Missing {
    pub label: String,
    url: String,
    download: &'static Download,
    to: PathBuf,
    /// The folder a llama.cpp archive is unpacked into; the archive is deleted after.
    unpack: Option<PathBuf>,
}

impl Missing {
    pub fn bytes(&self) -> u64 {
        self.download.bytes
    }

    /// Downloads, checks and keeps the file, and unpacks an archive. `progress` gets the bytes on disk, and `child` the
    /// process group of each program it runs, so a stop can end it.
    pub fn fetch(
        &self,
        env: &[(String, String)],
        progress: &dyn Fn(u64),
        child: &dyn Fn(Option<i32>),
    ) -> Result<(), String> {
        fetch(&self.url, &self.to, self.download, env, progress, child)?;
        let Some(dir) = &self.unpack else { return Ok(()) };
        let staging = dir.with_extension("part");
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&staging).map_err(|e| format!("Could not create {}: {e}", staging.display()))?;
        let unpacked = Command::new("tar")
            .arg("-xzf")
            .arg(&self.to)
            .arg("--strip-components=1")
            .arg("-C")
            .arg(&staging)
            .stdin(Stdio::null())
            .status()
            .map_err(|e| format!("Could not run tar: {e}"))?;
        if !unpacked.success() {
            return Err(format!("tar could not unpack {} ({unpacked})", self.to.display()));
        }
        let _ = fs::remove_dir_all(dir);
        fs::rename(&staging, dir).map_err(|e| format!("Could not keep {}: {e}", dir.display()))?;
        let _ = fs::remove_file(&self.to);
        Ok(())
    }
}

/// Downloads `url` to `to` with `curl`, which follows the redirects of Hugging Face and GitHub (ADR 0068). It resumes
/// from `<to>.part`, and keeps the file only when its size and SHA-256 match; else it deletes the part.
fn fetch(
    url: &str,
    to: &Path,
    download: &Download,
    env: &[(String, String)],
    progress: &dyn Fn(u64),
    child: &dyn Fn(Option<i32>),
) -> Result<(), String> {
    let dir = to.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let part = to.with_file_name(format!("{}.part", download.file));
    let on_disk = || fs::metadata(&part).map_or(0, |meta| meta.len());
    if on_disk() < download.bytes {
        let mut curl = Command::new("curl")
            .args(["--location", "--fail", "--silent", "--show-error", "--continue-at", "-", "--output"])
            .arg(&part)
            .arg(url)
            .env_clear()
            .envs(env.iter().cloned())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .map_err(|e| format!("Could not run curl: {e}"))?;
        child(Some(curl.id() as i32));
        let status = loop {
            progress(on_disk());
            match curl.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => thread::sleep(Duration::from_millis(500)),
                Err(e) => return Err(format!("Could not watch curl: {e}")),
            }
        };
        child(None);
        if !status.success() {
            let mut errors = String::new();
            let _ = curl.stderr.take().map(|mut stderr| stderr.read_to_string(&mut errors));
            return Err(format!(
                "The download of {} stopped ({status}): {}. Restart to resume it.",
                download.file,
                errors.trim()
            ));
        }
    }
    progress(on_disk());
    if sha256_of(&part) != Some((download.bytes, download.sha256.to_owned())) {
        let _ = fs::remove_file(&part);
        return Err(format!(
            "The download of {} does not match its checksum, so it was deleted.",
            download.file
        ));
    }
    fs::rename(&part, to).map_err(|e| format!("Could not keep {}: {e}", to.display()))
}

/// The size and the SHA-256 in lowercase hex of a file.
fn sha256_of(path: &Path) -> Option<(u64, String)> {
    let mut file = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut bytes = 0u64;
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        bytes += read as u64;
        hasher.update(&buffer[..read]);
    }
    Some((bytes, hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()))
}

/// ADR 0031: the Makefile's `OFFLINE_ENV`, for `env`.
pub const OFFLINE_ENV: [&str; 8] = [
    "-u",
    "OMLX_MCP_CONFIG",
    "HF_HUB_OFFLINE=1",
    "TRANSFORMERS_OFFLINE=1",
    "HF_DATASETS_OFFLINE=1",
    "HF_HUB_DISABLE_TELEMETRY=1",
    "DO_NOT_TRACK=1",
    "LLAMA_OFFLINE=1",
];

/// The `make run` preset (ADR 0024) for one model: the catalog's GPU flags on a GPU they were measured for, else
/// llama-server's `--fit`, which is on by default.
pub fn router_preset(layout: &Layout, model: &Model, machine: &Machine) -> String {
    let mut lines = vec![
        "version = 1".to_owned(),
        "[*]".into(),
        "flash-attn = on".into(),
        "jinja = true".into(),
        "ctx-size = 32768".into(),
        "cache-type-k = q8_0".into(),
        "cache-type-v = q8_0".into(),
        String::new(),
        format!("[{}]", model.name),
        format!("model = {}", layout.file(model, &model.gguf).display()),
    ];
    lines.extend(
        model.mmproj.iter().map(|mmproj| format!("mmproj = {}", layout.file(model, mmproj).display())),
    );
    // ponytail: the flags were measured on CUDA; a Vulkan GPU of the same size may need lower numbers.
    let gpu = if machine.vulkan && machine.vram >= TUNED_VRAM { model.gpu } else { &[] };
    lines.extend(gpu.iter().chain(model.preset).map(|(key, value)| format!("{key} = {value}")));
    lines.push("load-on-startup = true".into());
    lines.join("\n") + "\n"
}

/// The router's arguments after `llama-server`, loopback only.
pub fn router_args(preset: &Path, port: u16) -> Vec<String> {
    let preset = preset.display().to_string();
    let port = port.to_string();
    ["--models-preset", &preset, "--models-max", "1", "--host", "127.0.0.1", "--port", &port]
        .map(str::to_owned)
        .into()
}

/// The Makefile's embedding server: on the CPU (`--device none`, as -ngl 0 alone still takes VRAM), 4 threads.
pub fn embedding_args(layout: &Layout) -> Vec<String> {
    let model = layout.file(&EMBEDDING, &EMBEDDING.gguf).display().to_string();
    let port = EMBED_PORT.to_string();
    [
        "-m",
        &model,
        "--host",
        "127.0.0.1",
        "--port",
        &port,
        "--embedding",
        "--pooling",
        "last",
        "-ngl",
        "0",
        "--device",
        "none",
        "-t",
        "4",
        "-fa",
        "on",
        "-c",
        "2048",
        "-b",
        "2048",
        "-ub",
        "2048",
    ]
    .map(str::to_owned)
    .into()
}

/// What the status screen offers on a first run.
#[derive(Clone, Serialize)]
pub struct Choice {
    machine: String,
    proposed: &'static str,
    models: Vec<Offer>,
}

#[derive(Clone, Serialize)]
struct Offer {
    name: &'static str,
    bytes: u64,
    fits: bool,
}

impl Choice {
    pub fn for_machine(machine: &Machine) -> Self {
        Self {
            machine: machine.describe(),
            proposed: machine.propose().name,
            models: MODELS
                .iter()
                .map(|model| Offer { name: model.name, bytes: model.bytes(), fits: machine.fits(model) })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    fn scratch(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("pa-first-run-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn file_download(bytes: &[u8]) -> Download {
        let digest = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
        Download { file: "model.gguf", bytes: bytes.len() as u64, sha256: digest.leak() }
    }

    #[test]
    fn proposes_the_first_model_that_fits_and_the_smallest_when_none_does() {
        let cpu = |ram| Machine { ram, vram: 0, vulkan: false };
        assert_eq!(cpu(32 * GIB).propose().name, "gemma-4-26b-a4b-it-Q4_K_M");
        assert_eq!(cpu(16 * GIB).propose().name, "Inkling-2-Mini-Q4_K_M");
        assert!(!cpu(16 * GIB).fits(&MODELS[0]));
        let gpu = Machine { ram: 16 * GIB, vram: 12 * GIB, vulkan: true };
        assert_eq!(gpu.propose().name, "gemma-4-26b-a4b-it-Q4_K_M");
        assert!(gpu.fits(&MODELS[1]));
        let unreachable_gpu = Machine { vulkan: false, ..gpu };
        assert_eq!(unreachable_gpu.propose().name, "Inkling-2-Mini-Q4_K_M");
    }

    #[test]
    fn reads_the_memory_of_the_machine() {
        assert_eq!(mem_total("MemTotal:       16473228 kB\nMemFree: 1 kB\n"), Some(16_473_228 * 1024));
        assert_eq!(nvidia_vram("12282\n8192\n"), (12282 + 8192) * 1024 * 1024);
        assert_eq!(nvidia_vram(""), 0);
    }

    #[test]
    fn takes_the_vulkan_build_only_with_a_loader_and_a_gpu_driver() {
        let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert!(vulkan_usable(true, &names(&["nvidia_icd.json"])));
        assert!(vulkan_usable(true, &names(&["lvp_icd.x86_64.json", "radeon_icd.x86_64.json"])));
        assert!(!vulkan_usable(true, &names(&["lvp_icd.x86_64.json"])));
        assert!(!vulkan_usable(false, &names(&["nvidia_icd.json"])));
        let machine = |vulkan| Machine { ram: 0, vram: 0, vulkan };
        assert_eq!(machine(true).llama_asset().file, "llama-b12977-bin-ubuntu-vulkan-x64.tar.gz");
        assert_eq!(machine(false).llama_asset().file, "llama-b12977-bin-ubuntu-x64.tar.gz");
    }

    #[test]
    fn every_pinned_hash_has_64_hex_digits() {
        let downloads =
            MODELS.iter().chain([&EMBEDDING]).flat_map(Model::files).chain([&LLAMA_CPU, &LLAMA_VULKAN]);
        for download in downloads {
            assert_eq!(download.sha256.len(), 64, "{}", download.file);
            assert!(download.sha256.chars().all(|c| c.is_ascii_hexdigit()), "{}", download.file);
        }
    }

    #[test]
    fn lists_what_a_first_run_still_needs() {
        let layout = Layout { data: scratch("missing") };
        let machine = Machine { ram: 32 * GIB, vram: 0, vulkan: false };
        let labels = |layout: &Layout| {
            layout.missing(&MODELS[0], &machine).into_iter().map(|m| m.label).collect::<Vec<_>>()
        };
        assert_eq!(
            labels(&layout),
            [
                "llama-server v1.1.1",
                "Qwen3-Embedding-0.6B-Q8_0 (Qwen3-Embedding-0.6B-Q8_0.gguf)",
                "gemma-4-26b-a4b-it-Q4_K_M (gemma-4-26B-A4B-it-UD-Q4_K_M.gguf)",
                "gemma-4-26b-a4b-it-Q4_K_M (mmproj-F16.gguf)",
            ]
        );
        let mmproj = layout.file(&MODELS[0], MODELS[0].mmproj.as_ref().unwrap());
        fs::create_dir_all(mmproj.parent().unwrap()).unwrap();
        fs::write(&mmproj, "").unwrap();
        assert_eq!(labels(&layout).len(), 3);
        let _ = fs::remove_dir_all(&layout.data);
    }

    #[test]
    fn resumes_a_download_and_keeps_it_when_its_hash_matches() {
        let dir = scratch("resume");
        let content: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let source = dir.join("source.gguf");
        fs::write(&source, &content).unwrap();
        let download = file_download(&content);
        let to = dir.join("models/model.gguf");
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(to.with_file_name("model.gguf.part"), &content[..80_000]).unwrap();
        let url = format!("file://{}", source.display());
        let env: Vec<_> = env::vars().collect();
        fetch(&url, &to, &download, &env, &|_| {}, &|_| {}).unwrap();
        assert_eq!(fs::read(&to).unwrap(), content);
        assert!(!to.with_file_name("model.gguf.part").exists());

        fs::remove_file(&to).unwrap();
        fs::write(to.with_file_name("model.gguf.part"), vec![0u8; 80_000]).unwrap();
        let appended = fetch(&url, &to, &download, &env, &|_| {}, &|_| {}).unwrap_err();
        assert!(appended.contains("does not match its checksum"), "{appended}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_and_deletes_a_download_with_another_hash() {
        let dir = scratch("hash");
        let source = dir.join("source.gguf");
        fs::write(&source, b"not the model").unwrap();
        let download = Download { file: "model.gguf", bytes: 13, sha256: "00".repeat(32).leak() };
        let to = dir.join("model.gguf");
        let env: Vec<_> = env::vars().collect();
        let url = format!("file://{}", source.display());
        let refused = fetch(&url, &to, &download, &env, &|_| {}, &|_| {}).unwrap_err();
        assert!(refused.contains("does not match its checksum"), "{refused}");
        assert!(!to.exists());
        assert!(!dir.join("model.gguf.part").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn writes_the_preset_of_make_run_for_the_chosen_model() {
        let layout = Layout { data: PathBuf::from("/data") };
        let gpu = Machine { ram: 32 * GIB, vram: 12 * GIB, vulkan: true };
        let preset = router_preset(&layout, model("Qwen3.8-27B-Q4_K_M").unwrap(), &gpu);
        assert_eq!(
            preset,
            "version = 1\n[*]\nflash-attn = on\njinja = true\nctx-size = 32768\ncache-type-k = q8_0\n\
             cache-type-v = q8_0\n\n[Qwen3.8-27B-Q4_K_M]\n\
             model = /data/models/Qwen3.8-27B-Q4_K_M/Qwen3.8-27B-UD-Q4_K_M.gguf\n\
             mmproj = /data/models/Qwen3.8-27B-Q4_K_M/mmproj-F16.gguf\nn-gpu-layers = 32\nubatch-size = 512\n\
             temp = 0.7\ntop-p = 0.8\ntop-k = 20\nmin-p = 0\npresence-penalty = 1.5\nload-on-startup = true\n"
        );
        let small_gpu = Machine { vram: 8 * GIB, ..gpu };
        let fitted = router_preset(&layout, &MODELS[0], &small_gpu);
        assert!(!fitted.contains("n-gpu-layers") && !fitted.contains("n-cpu-moe"), "{fitted}");
        assert!(router_preset(&layout, &MODELS[0], &gpu).contains("n-gpu-layers = 99\nn-cpu-moe = 99\n"));
    }

    #[test]
    fn serves_on_loopback_only() {
        let args = router_args(Path::new("/p/models.ini"), 8000).join(" ");
        assert_eq!(args, "--models-preset /p/models.ini --models-max 1 --host 127.0.0.1 --port 8000");
        let embedding = embedding_args(&Layout { data: PathBuf::from("/data") }).join(" ");
        assert!(embedding.starts_with(
            "-m /data/models/Qwen3-Embedding-0.6B-Q8_0/Qwen3-Embedding-0.6B-Q8_0.gguf --host 127.0.0.1 --port 8001"
        ));
        assert!(embedding.contains("--device none -t 4"));
    }
}
