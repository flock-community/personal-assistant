//! The stack runner of the desktop app (ADR 0029) and of the headless `pa-stack` (ADR 0060), without Tauri.

mod client;
pub mod control;
mod first_run;
mod login_env;
mod stack;

use std::{fs, path::PathBuf, time::SystemTime};

pub use stack::{
    BACKEND_PORT, CLIENT_PORT, CONTROL_PORT, Check, Phase, Screen, Source, Stack, Status, Updater,
    write_config,
};

pub struct Launched {
    exe: Option<PathBuf>,
    at: SystemTime,
}

impl Launched {
    pub fn now() -> Self {
        Self { exe: std::env::current_exe().ok(), at: SystemTime::now() }
    }

    /// The binary as it was at the start. On Linux a rebuild replaces the file, after which `current_exe` names a
    /// deleted one.
    pub fn exe(&self) -> Option<&PathBuf> {
        self.exe.as_ref()
    }

    /// Whether the running binary was rebuilt since it started, so a relaunch would run the new one.
    pub fn relaunch_pending(&self) -> bool {
        self.exe
            .as_ref()
            .and_then(|exe| fs::metadata(exe).and_then(|meta| meta.modified()).ok())
            .is_some_and(|modified| modified > self.at)
    }
}
