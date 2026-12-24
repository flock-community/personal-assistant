pub mod client;
pub mod error;
pub mod types;

#[cfg(test)]
mod tests;

pub use client::Things;
pub use error::Error;
pub use types::{
    Area, AreaRef, List, MoveTarget, NewProject, NewToDo, Project, ProjectRef, Snapshot, Status, ToDo,
    ToDoChange, TodosFilter,
};

pub trait Runner {
    fn run(&self, script: &str, args: &[String]) -> Result<String, Error>;
}

pub struct Osascript;

impl Runner for Osascript {
    fn run(&self, script: &str, args: &[String]) -> Result<String, Error> {
        use std::process::Command;

        let mut cmd = Command::new("osascript");
        cmd.args(["-l", "JavaScript", "-e", script, "--"]);
        cmd.args(args);

        let output = cmd.output().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error::OsascriptMissing
            } else {
                Error::Io(e.to_string())
            }
        })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
            return Err(classify_stderr(&stderr));
        }

        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    }
}

pub(crate) fn classify_stderr(stderr: &str) -> Error {
    if stderr.contains("-1743") || stderr.contains("not allowed assistive access") {
        return Error::PermissionDenied;
    }
    if stderr.contains("Application isn't running") || stderr.contains("Can't get application") {
        return Error::ThingsNotRunning;
    }
    if stderr.contains("-1728") || stderr.contains("Can't get object") || stderr.contains("Invalid id") {
        return Error::NotFound(stderr.to_owned());
    }
    Error::Script(stderr.to_owned())
}
