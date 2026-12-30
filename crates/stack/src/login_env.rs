use std::{
    env,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

const MARKER: &str = "__PA_LOGIN_ENV__";

/// A GUI app on macOS starts with launchd's minimal environment, not the user's shell profile, so cargo, npm, brew and
/// omlx are not on its PATH. The login shell's environment is the one `make dev` runs with.
pub fn login_env() -> Vec<(String, String)> {
    let shell = env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let output = Command::new(shell)
            .args(["-ilc", &format!("printf '\\n{MARKER}\\n'; env -0")])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        let _ = tx.send(output);
    });
    // A profile that waits for input would hang the start; fall back instead.
    let parsed = match rx.recv_timeout(Duration::from_secs(15)) {
        Ok(Ok(output)) => parse(&String::from_utf8_lossy(&output.stdout)),
        _ => None,
    };
    parsed.unwrap_or_else(fallback)
}

fn parse(stdout: &str) -> Option<Vec<(String, String)>> {
    let (_, vars) = stdout.split_once(&format!("\n{MARKER}\n"))?;
    let vars: Vec<_> = vars
        .split('\0')
        .filter_map(|entry| entry.split_once('='))
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    vars.iter().any(|(key, _)| key == "PATH").then_some(vars)
}

fn fallback() -> Vec<(String, String)> {
    let home = env::var("HOME").unwrap_or_default();
    let path = env::var("PATH").unwrap_or_default();
    let mut vars: Vec<_> = env::vars().filter(|(key, _)| key != "PATH").collect();
    vars.push(("PATH".into(), format!("{home}/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:{path}")));
    vars
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_variables_after_the_marker() {
        let stdout = format!("motd noise\n{MARKER}\nPATH=/a:/b\0MULTI=one\ntwo\0EMPTY=\0");
        let vars = parse(&stdout).unwrap();
        assert_eq!(
            vars,
            [
                ("PATH".into(), "/a:/b".into()),
                ("MULTI".into(), "one\ntwo".into()),
                ("EMPTY".into(), String::new())
            ]
        );
    }

    #[test]
    fn rejects_output_without_the_marker_or_a_path() {
        assert!(parse("PATH=/a\0").is_none());
        assert!(parse(&format!("\n{MARKER}\nHOME=/h\0")).is_none());
    }
}
