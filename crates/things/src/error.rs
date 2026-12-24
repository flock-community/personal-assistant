use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("osascript not found; this tool requires macOS")]
    OsascriptMissing,

    #[error("Things 3 is not running or not installed")]
    ThingsNotRunning,

    #[error(
        "Automation permission denied (-1743); grant access in System Settings → Privacy & Security → Automation"
    )]
    PermissionDenied,

    #[error("object not found: {0}")]
    NotFound(String),

    #[error("script error: {0}")]
    Script(String),

    #[error("unexpected output from Things: {0}")]
    Parse(String),

    #[error("I/O error: {0}")]
    Io(String),
}
