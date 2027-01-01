//! What Update moves the checkout to, and which version a checkout is (ADR 0091).

use std::{
    fmt, fs, io,
    path::Path,
    process::{Command, Stdio},
};

use serde::Serialize;

/// Beside `.model`, so `make desktop-update` reads it too.
const CHANNEL_FILE: &str = ".update-channel";
const MAIN: &str = "refs/remotes/origin/main";
const TEST_DRIVE: &str = "refs/remotes/origin/test-drive";
/// `scripts/checkout-release.sh` writes it: the commit it checked out for a test drive, and the commit it left.
const TEST_DRIVE_FILE: &str = ".test-drive";

type Env = [(String, String)];

/// Which versions Update moves to: the releases, each commit on main, or main with Pull Requests that are not merged.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Channel {
    Stable,
    Latest,
    TestDrive,
}

impl Channel {
    /// The saved channel. Stable when there is none, or when the file holds anything else.
    pub fn read(repo: &Path) -> Self {
        match fs::read_to_string(repo.join(CHANNEL_FILE)) {
            Ok(saved) if saved.trim() == "latest" => Self::Latest,
            Ok(saved) if saved.trim() == "test-drive" => Self::TestDrive,
            _ => Self::Stable,
        }
    }

    pub fn write(self, repo: &Path) -> io::Result<()> {
        fs::write(repo.join(CHANNEL_FILE), format!("{self}\n"))
    }
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Stable => "stable",
            Self::Latest => "latest",
            Self::TestDrive => "test-drive",
        })
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct Version {
    /// `v0.1.0`, `v0.1.0 + 12 commits`, or the short commit when it contains no release.
    pub name: String,
    /// Whether the commit is a release itself.
    pub released: bool,
}

/// Runs git without a prompt. Err says why it failed (offline, no origin, a key that needs a passphrase).
fn git(repo: &Path, env: &Env, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(repo)
        .env_clear()
        .envs(env.iter().cloned())
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("could not run git: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(format!("`git {}` failed: {}", args.join(" "), String::from_utf8_lossy(&output.stderr).trim()))
    }
}

/// Whether a tag names a release: `vX.Y.Z` and nothing after it, so a test tag is never offered.
fn is_release(tag: &str) -> bool {
    tag.strip_prefix('v').is_some_and(|version| {
        let parts: Vec<_> = version.split('.').collect();
        parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    })
}

pub fn fetch(repo: &Path, env: &Env) -> Result<(), String> {
    git(repo, env, &["fetch", "--quiet", "--tags", "origin"]).map(|_| ())
}

pub fn head(repo: &Path, env: &Env) -> Result<String, String> {
    git(repo, env, &["rev-parse", "HEAD"])
}

/// The commit the checkout was on before its test drive. None when it is not on one.
fn left_for_test_drive(repo: &Path, env: &Env) -> Option<String> {
    let saved = fs::read_to_string(repo.join(TEST_DRIVE_FILE)).ok()?;
    let (on, left) = saved.trim().split_once('\n')?;
    (head(repo, env).ok()? == on).then(|| left.to_owned())
}

/// What Update would move the checkout to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Newer {
    pub name: String,
    pub target: String,
    /// The checkout is on a test drive, so the move may put the user's database back.
    pub from_test_drive: bool,
}

/// The version of the channel, when the checkout does not contain it, from what was fetched last. The branch that is
/// checked out plays no part, and a version the checkout is ahead of is never offered, except on the way back from a test
/// drive. `scripts/checkout-release.sh` makes the same choice.
pub fn newer(repo: &Path, env: &Env, channel: Channel) -> Result<Option<Newer>, String> {
    let left = left_for_test_drive(repo, env);
    let (target, name) = match channel {
        Channel::Stable => {
            let tags = git(repo, env, &["tag", "--list", "v*", "--sort=-v:refname"])?;
            let Some(newest) = tags.lines().find(|tag| is_release(tag)) else {
                return Ok(None);
            };
            let release = format!("refs/tags/{newest}");
            match &left {
                Some(left) if git(repo, env, &["merge-base", "--is-ancestor", left, &release]).is_err() => {
                    (left.clone(), "the version from before the test drive".to_owned())
                }
                _ => (release, newest.to_owned()),
            }
        }
        Channel::Latest => (MAIN.to_owned(), "a newer main".to_owned()),
        Channel::TestDrive => {
            if git(repo, env, &["rev-parse", "--quiet", "--verify", TEST_DRIVE]).is_err() {
                return Ok(None);
            }
            (TEST_DRIVE.to_owned(), "a newer test drive".to_owned())
        }
    };
    let from_test_drive = left.is_some();
    let moves = if from_test_drive {
        git(repo, env, &["rev-parse", &format!("{target}^{{commit}}")])? != head(repo, env)?
    } else {
        git(repo, env, &["rev-list", "--count", &format!("HEAD..{target}")])? != "0"
    };
    Ok(moves.then_some(Newer { name, target, from_test_drive }))
}

pub fn version(repo: &Path, env: &Env, commit: &str) -> Result<Version, String> {
    let tags = git(repo, env, &["tag", "--list", "v*", "--merged", commit, "--sort=-v:refname"])?;
    let Some(release) = tags.lines().find(|tag| is_release(tag)) else {
        return Ok(Version { name: git(repo, env, &["rev-parse", "--short", commit])?, released: false });
    };
    let ahead = git(repo, env, &["rev-list", "--count", &format!("refs/tags/{release}..{commit}")])?;
    Ok(match ahead.as_str() {
        "0" => Version { name: release.to_owned(), released: true },
        "1" => Version { name: format!("{release} + 1 commit"), released: false },
        _ => Version { name: format!("{release} + {ahead} commits"), released: false },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Stack;
    use std::{env, path::PathBuf};

    /// An origin with one commit, and a checkout of it.
    struct Repos {
        dir: PathBuf,
        origin: PathBuf,
        checkout: PathBuf,
        env: Vec<(String, String)>,
    }

    impl Repos {
        fn new(name: &str) -> Self {
            let dir = env::temp_dir().join(format!("pa-stack-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            let repos = Self {
                origin: dir.join("origin"),
                checkout: dir.join("checkout"),
                env: env::vars().collect(),
                dir,
            };
            repos.git(&repos.dir, &["init", "--quiet", "origin"]);
            repos.commit();
            repos.git(&repos.dir, &["clone", "--quiet", "origin", "checkout"]);
            repos
        }

        fn git(&self, cwd: &Path, args: &[&str]) {
            let identity = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "init.defaultBranch=main"];
            let args = [&identity, args].concat();
            git(cwd, &self.env, &args).unwrap();
        }

        fn commit(&self) {
            self.git(&self.origin, &["commit", "--quiet", "--allow-empty", "-m", "change"]);
        }

        fn tag(&self, tag: &str) {
            self.git(&self.origin, &["tag", tag]);
        }

        fn check_out(&self, target: &str) {
            self.git(&self.checkout, &["checkout", "--quiet", "--detach", target]);
        }

        fn newer(&self, channel: Channel) -> Option<String> {
            fetch(&self.checkout, &self.env).unwrap();
            newer(&self.checkout, &self.env, channel).unwrap().map(|newer| newer.name)
        }

        fn version(&self) -> Version {
            fetch(&self.checkout, &self.env).unwrap();
            version(&self.checkout, &self.env, &head(&self.checkout, &self.env).unwrap()).unwrap()
        }
    }

    impl Drop for Repos {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn stable_offers_the_newest_release_the_checkout_lacks() {
        let repos = Repos::new("stable");
        assert_eq!(repos.newer(Channel::Stable), None);

        repos.commit();
        repos.tag("v0.10.0-rc.1");
        assert_eq!(repos.newer(Channel::Stable), None);

        repos.tag("v0.9.0");
        repos.commit();
        repos.tag("v0.10.0");
        repos.git(&repos.checkout, &["switch", "--quiet", "-c", "feature"]);
        assert_eq!(repos.newer(Channel::Stable).as_deref(), Some("v0.10.0"));

        repos.check_out("v0.10.0");
        assert_eq!(repos.newer(Channel::Stable), None);
    }

    #[test]
    fn latest_offers_each_commit_on_main() {
        let repos = Repos::new("latest");
        assert_eq!(repos.newer(Channel::Latest), None);

        repos.commit();
        assert_eq!(repos.newer(Channel::Stable), None);
        assert!(repos.newer(Channel::Latest).is_some());

        repos.check_out("origin/main");
        assert_eq!(repos.newer(Channel::Latest), None);
    }

    #[test]
    fn from_latest_back_to_stable_waits_for_a_release_the_checkout_lacks() {
        let repos = Repos::new("back-to-stable");
        repos.tag("v0.1.0");
        repos.commit();
        repos.newer(Channel::Latest);
        repos.check_out("origin/main");
        assert_eq!(repos.newer(Channel::Stable), None);

        repos.tag("v0.2.0");
        assert_eq!(repos.newer(Channel::Stable), None, "the checkout is this release");

        repos.commit();
        repos.tag("v0.3.0");
        assert_eq!(repos.newer(Channel::Stable).as_deref(), Some("v0.3.0"));
    }

    /// What `scripts/checkout-release.sh` writes when it checks the test drive out.
    fn start_test_drive(repos: &Repos) {
        let left = head(&repos.checkout, &repos.env).unwrap();
        repos.check_out("origin/test-drive");
        let on = head(&repos.checkout, &repos.env).unwrap();
        fs::write(repos.checkout.join(TEST_DRIVE_FILE), format!("{on}\n{left}\n")).unwrap();
    }

    #[test]
    fn a_test_drive_is_offered_each_time_its_branch_moves_and_has_a_way_back() {
        let repos = Repos::new("test-drive");
        repos.tag("v0.1.0");
        repos.commit();
        assert_eq!(repos.newer(Channel::TestDrive), None, "there is no such branch");
        repos.check_out("origin/main");

        repos.git(&repos.origin, &["switch", "--quiet", "-c", "test-drive"]);
        repos.commit();
        assert!(repos.newer(Channel::TestDrive).is_some());
        start_test_drive(&repos);
        assert_eq!(repos.newer(Channel::TestDrive), None);
        assert!(repos.newer(Channel::Latest).is_some(), "main is behind, and still the way back");
        assert_eq!(
            repos.newer(Channel::Stable).as_deref(),
            Some("the version from before the test drive"),
            "the release is older than what ran before"
        );

        repos.git(&repos.origin, &["reset", "--quiet", "--hard", "v0.1.0"]);
        assert!(repos.newer(Channel::TestDrive).is_some(), "the branch was made again");

        repos.check_out("origin/main");
        assert_eq!(repos.newer(Channel::Latest), None, "the note of a test drive that ended says nothing");
    }

    #[test]
    fn a_checkout_ahead_of_main_is_offered_nothing() {
        let repos = Repos::new("ahead");
        repos.git(&repos.checkout, &["commit", "--quiet", "--allow-empty", "-m", "local"]);
        assert_eq!(repos.newer(Channel::Latest), None);
    }

    #[test]
    fn a_version_counts_the_commits_since_its_release() {
        let repos = Repos::new("version");
        let bare = repos.version();
        assert!(!bare.released);
        assert!(bare.name.len() >= 7 && bare.name.bytes().all(|b| b.is_ascii_hexdigit()), "{}", bare.name);

        repos.tag("v0.1.0");
        assert_eq!(repos.version(), Version { name: "v0.1.0".into(), released: true });

        repos.commit();
        repos.tag("v0.2.0-rc.1");
        repos.git(&repos.checkout, &["pull", "--quiet"]);
        assert_eq!(repos.version(), Version { name: "v0.1.0 + 1 commit".into(), released: false });

        repos.commit();
        repos.git(&repos.checkout, &["pull", "--quiet"]);
        assert_eq!(repos.version(), Version { name: "v0.1.0 + 2 commits".into(), released: false });
    }

    #[test]
    fn the_channel_is_kept_and_anything_else_is_stable() {
        let repos = Repos::new("channel");
        assert_eq!(Channel::read(&repos.checkout), Channel::Stable);
        Channel::Latest.write(&repos.checkout).unwrap();
        assert_eq!(Channel::read(&repos.checkout), Channel::Latest);
        Channel::TestDrive.write(&repos.checkout).unwrap();
        assert_eq!(Channel::read(&repos.checkout), Channel::TestDrive);
        Channel::Stable.write(&repos.checkout).unwrap();
        assert_eq!(Channel::read(&repos.checkout), Channel::Stable);
        fs::write(repos.checkout.join(CHANNEL_FILE), "nightly").unwrap();
        assert_eq!(Channel::read(&repos.checkout), Channel::Stable);
    }

    #[test]
    fn choosing_a_channel_changes_what_is_available_at_once() {
        let repos = Repos::new("choose");
        repos.commit();
        fetch(&repos.checkout, &repos.env).unwrap();
        let stack = Stack::new(repos.checkout.clone(), &repos.dir.join("log"), Box::new(|_| {})).unwrap();
        assert!(!stack.update_available());
        stack.set_channel(Channel::Latest).unwrap();
        assert!(stack.update_available());
        stack.set_channel(Channel::Stable).unwrap();
        assert!(!stack.update_available());
    }

    #[test]
    fn a_checkout_without_an_origin_says_why_it_cannot_check() {
        let repos = Repos::new("no-origin");
        repos.git(&repos.checkout, &["remote", "remove", "origin"]);
        assert!(fetch(&repos.checkout, &repos.env).is_err());
    }
}
