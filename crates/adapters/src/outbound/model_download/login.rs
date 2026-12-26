//! The login at Hugging Face, through its own `hf` program (ADR 0092). `hf` asks Hugging Face for a code, the user enters
//! it in a browser, and `hf` keeps the token in its own file. The backend stores nothing.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pa_application::port::outbound::HubLogin;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use super::super::program::{self, find};

/// `hf` is a Python program that asks Hugging Face something first.
const ANSWER: Duration = Duration::from_secs(20);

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
        plain(&self.value.clone().or_else(stored)?)
    }

    /// The token as `hf` gives it: it renews one from a login in the browser that is about to end.
    pub(super) async fn fresh(&self, search_path: &[PathBuf]) -> Option<String> {
        let stored = self.read()?;
        if self.value.is_some() {
            return Some(stored);
        }
        let renewed = async {
            let hf = find(search_path, "hf")?;
            let (_child, mut lines) = program::start(search_path, &hf, &["auth", "token"])?;
            plain(&lines.next_line().await.ok()??)
        };
        timeout(ANSWER, renewed).await.ok().flatten().or(Some(stored))
    }
}

/// It becomes a line of curl's configuration.
fn plain(token: &str) -> Option<String> {
    let token = token.trim();
    let safe = token.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c));
    (safe && !token.is_empty()).then(|| token.to_string())
}

#[derive(Default)]
struct Progress {
    waiting: Option<(String, String)>,
    problem: Option<String>,
}

pub(super) struct Login {
    pub(super) token: HubToken,
    search_path: Vec<PathBuf>,
    progress: Arc<Mutex<Progress>>,
    attempt: tokio::sync::Mutex<Option<JoinHandle<()>>>,
}

impl Login {
    pub(super) fn new(token: HubToken, search_path: Vec<PathBuf>) -> Self {
        Self { token, search_path, progress: Arc::default(), attempt: tokio::sync::Mutex::new(None) }
    }

    pub(super) fn state(&self) -> HubLogin {
        let progress = self.progress.lock().expect("login progress");
        match &progress.waiting {
            Some((url, code)) => HubLogin::Waiting { url: url.clone(), code: code.clone() },
            None if self.token.read().is_some() => HubLogin::LoggedIn,
            None => HubLogin::LoggedOut { problem: progress.problem.clone() },
        }
    }

    /// Returns once the user has a code to enter, or a reason why not.
    pub(super) async fn start(&self) {
        let mut attempt = self.attempt.lock().await;
        if let Some(earlier) = attempt.take() {
            earlier.abort();
            let _ = earlier.await;
        }
        let set = |progress| *self.progress.lock().expect("login progress") = progress;
        set(Progress::default());
        let Some(hf) = find(&self.search_path, "hf") else {
            return set(failed("The hf program is not installed. Run make setup"));
        };
        // This format prints the link and the code at once, and never asks for input. An older hf does not have it.
        let started = program::start(&self.search_path, &hf, &["auth", "login", "--format", "agent"]);
        let Some((mut child, mut lines)) = started else {
            return set(failed("The hf program did not start"));
        };
        let asked = async {
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(found) = link_and_code(&line) {
                    return Some(found);
                }
            }
            None
        };
        let Some(waiting) = timeout(ANSWER, asked).await.ok().flatten() else {
            return set(failed("The hf program gave no link. Update it, or run hf auth login in a terminal"));
        };
        set(Progress { waiting: Some(waiting), problem: None });
        let progress = self.progress.clone();
        *attempt = Some(tokio::spawn(async move {
            // Read to the end, so hf can write its last line.
            while let Ok(Some(_)) = lines.next_line().await {}
            let done = child.wait().await.is_ok_and(|status| status.success());
            *progress.lock().expect("login progress") =
                if done { Progress::default() } else { failed("The login was not finished. Try again") };
        }));
    }
}

fn failed(problem: &str) -> Progress {
    Progress { waiting: None, problem: Some(problem.into()) }
}

/// The address and the code in a line such as "open https://hf.co/oauth/device in a browser and enter the code
/// ABCD-1234." The client shows the address as a link, so only one at Hugging Face counts.
fn link_and_code(line: &str) -> Option<(String, String)> {
    let words = || line.split_whitespace().map(|word| word.trim_end_matches(['.', ',']));
    let ours =
        |word: &&str| ["https://hf.co/", "https://huggingface.co/"].iter().any(|host| word.starts_with(host));
    let half = |s: &str| s.len() == 4 && s.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    let code = |word: &&str| word.split_once('-').is_some_and(|(a, b)| half(a) && half(b));
    Some((words().find(ours)?.to_string(), words().find(code)?.to_string()))
}

#[cfg(test)]
mod tests {
    use super::link_and_code;

    #[test]
    fn the_link_and_the_code_are_read_from_what_hf_says_and_another_host_is_not_a_link() {
        let line = "Ask the user to open https://hf.co/oauth/device in a browser and enter the code OYTG-LJ4P. The code \
                    expires in 300 seconds. Waiting for authorization...";
        assert_eq!(link_and_code(line), Some(("https://hf.co/oauth/device".into(), "OYTG-LJ4P".into())));
        assert_eq!(link_and_code("open https://hf.co.example.org/x and enter OYTG-LJ4P"), None);
        assert_eq!(link_and_code("Error: No such option: --format"), None);
    }
}
