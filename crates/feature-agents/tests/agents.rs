//! The agents are scripts here, in a PATH of their own, and the folder is a real git repository.

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use pa_application::feature::{Feature as _, FieldInput, Refusal, Stage};
use pa_application::port::outbound::{Agents as _, ExtensionStorage};
use pa_application::testing::InMemoryStore;
use pa_domain::delegation::{Agent, Delegation, DelegationState};
use pa_domain::model::DelegationId;
use pa_feature_agents::AgentsFeature;

struct Desk {
    dir: tempfile::TempDir,
    feature: AgentsFeature,
}

fn git(folder: &Path, args: &[&str]) -> String {
    let done = Command::new("git").arg("-C").arg(folder).args(args).output().unwrap();
    assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
    String::from_utf8(done.stdout).unwrap().trim().into()
}

impl Desk {
    /// With `script` as the program `name`, and the folder listed.
    async fn with(name: &str, script: &str) -> Self {
        let dir = tempfile::TempDir::new().unwrap();
        let (bin, folder) = (dir.path().join("bin"), dir.path().join("code"));
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(bin.join(name), format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        git(&folder, &["init", "--quiet", "--initial-branch", "main"]);
        std::fs::write(folder.join("readme.txt"), "one\n").unwrap();
        let who = ["-c", "user.name=T", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
        git(&folder, &["add", "."]);
        git(&folder, &[&who[..], &["commit", "--quiet", "-m", "start"]].concat());
        let home = dir.path().to_str().unwrap().to_string();
        let mut path: Vec<PathBuf> = vec![bin];
        path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()).filter(|dir| {
            // The real agents of this machine are not run.
            !dir.join("pi").exists() && !dir.join("claude").exists()
        }));
        let variable = move |name: &str| match name {
            "HOME" => Some(home.clone()),
            "GMAIL_CLIENT_SECRET" | "SSH_AUTH_SOCK" => Some("secret".into()),
            _ => None,
        };
        let storage = ExtensionStorage::new(Arc::new(InMemoryStore::default()), "agents");
        let feature = AgentsFeature::new(storage, path, variable, dir.path().join("copies")).unwrap();
        feature.save(&[input("folder", "~/code")]).await.unwrap().unwrap();
        Self { dir, feature }
    }

    fn folder(&self) -> PathBuf {
        self.dir.path().join("code")
    }

    fn work(&self, agent: Agent) -> Delegation {
        Delegation {
            id: DelegationId::mint(),
            session_id: None,
            source: None,
            agent: Some(agent),
            folder: Some(self.feature.folders().remove(0)),
            brief: "Add a \"dark\" theme.\n$(touch injected)".into(),
            state: DelegationState::Working,
            branch: None,
            changes: None,
            result: None,
            created_at: chrono::Utc::now(),
            started_at: None,
            ended_at: None,
        }
    }
}

fn input(key: &str, value: &str) -> FieldInput {
    FieldInput { key: key.into(), value: Some(value.into()), values: None }
}

fn is_running(pid: &str) -> bool {
    // A killed process can stay as a zombie until it is reaped, which counts as stopped.
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .is_ok_and(|stat| !stat.rsplit(')').next().unwrap().trim_start().starts_with('Z'))
}

#[tokio::test]
async fn pi_gets_the_brief_in_a_copy_and_its_changes_land_on_a_branch_of_their_own() {
    let desk =
        Desk::with("pi", r#"cat > brief.txt; echo "$@" > args.txt; env > env.txt; echo "It is done.""#).await;
    desk.feature.save(&[input("pi-model", "local/qwen")]).await.unwrap().unwrap();
    std::fs::write(desk.folder().join("readme.txt"), "mine, not committed\n").unwrap();
    let work = desk.work(Agent::Pi);

    assert_eq!(desk.feature.work(&work).await.unwrap().trim(), "It is done.");
    let changes = desk.feature.collect(&work).await;

    let branch = changes.branch.unwrap();
    assert_eq!(branch, work.work_branch());
    assert!(changes.note.contains("3 files"), "{}", changes.note);
    let show = |file: &str| git(&desk.folder(), &["show", &format!("{branch}:{file}")]);
    assert_eq!(show("brief.txt"), work.brief);
    assert!(show("args.txt").contains("--print") && show("args.txt").contains("--model local/qwen"));
    assert!(!show("args.txt").contains("dark"), "the brief is not in the list of processes");
    assert!(!show("env.txt").contains("secret"), "{}", show("env.txt"));
    assert_eq!(show("readme.txt"), "one");
    assert_eq!(git(&desk.folder(), &["status", "--porcelain"]), "M readme.txt");
    assert_eq!(git(&desk.folder(), &["branch", "--show-current"]), "main");
    assert_eq!(git(&desk.folder(), &["worktree", "list"]).lines().count(), 1);
    assert!(!desk.dir.path().join("copies").join(work.id.to_string()).exists());
}

#[tokio::test]
async fn claude_answers_as_json_and_an_error_of_it_is_a_failure() {
    let desk = Desk::with(
        "claude",
        r#"grep -q dark && echo '{"type":"result","is_error":false,"result":"Nothing to change."}'"#,
    )
    .await;
    let work = desk.work(Agent::Claude);
    assert_eq!(desk.feature.work(&work).await.unwrap(), "Nothing to change.");
    let changes = desk.feature.collect(&work).await;
    assert_eq!((changes.branch, changes.note.as_str()), (None, "It changed no files."));
    assert_eq!(git(&desk.folder(), &["branch", "--format=%(refname:short)"]), "main");

    let desk = Desk::with("claude", r#"echo '{"is_error":true,"result":"Please sign in."}'; exit 1"#).await;
    let failed = desk.feature.work(&desk.work(Agent::Claude)).await.unwrap_err();
    assert!(failed.contains("Please sign in."), "{failed}");
}

#[tokio::test]
async fn a_failed_agent_says_why_and_what_it_did_is_kept() {
    let desk = Desk::with("pi", "echo half > half.txt; echo 'No model selected.' >&2; exit 3").await;
    let work = desk.work(Agent::Pi);
    assert!(desk.feature.work(&work).await.unwrap_err().contains("No model selected."));
    let branch = desk.feature.collect(&work).await.branch.unwrap();
    assert_eq!(git(&desk.folder(), &["show", &format!("{branch}:half.txt")]), "half");
}

#[tokio::test]
async fn commits_of_the_agent_and_a_branch_it_made_are_reported() {
    let script = "git checkout --quiet -b theme; echo x > x.txt; git add .; \
                  git -c user.name=P -c user.email=p@example.com commit --quiet -m x; echo ok";
    let desk = Desk::with("pi", script).await;
    let work = desk.work(Agent::Pi);
    desk.feature.work(&work).await.unwrap();
    let changes = desk.feature.collect(&work).await;
    assert_eq!(changes.branch.as_deref(), Some("theme"));
    assert!(changes.note.contains("1 file "), "{}", changes.note);
}

#[tokio::test]
async fn a_push_to_a_remote_is_turned_away() {
    let desk = Desk::with("pi", "git push https://example.com/x.git HEAD 2>&1 || echo refused").await;
    let said = desk.feature.work(&desk.work(Agent::Pi)).await.unwrap();
    assert!(said.contains("assistant-does-not-push") && said.contains("refused"), "{said}");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn stopping_stops_the_commands_the_agent_started_too() {
    let desk = Desk::with("pi", "sleep 300 & echo $! > \"$HOME/child\"; wait").await;
    let work = desk.work(Agent::Pi);
    let child = desk.dir.path().join("child");
    let started = async {
        while std::fs::read_to_string(&child).unwrap_or_default().trim().is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::select! {
        ended = desk.feature.work(&work) => panic!("it ended: {ended:?}"),
        () = started => {}
    }
    let pid = std::fs::read_to_string(&child).unwrap().trim().to_string();
    for _ in 0..200 {
        if !is_running(&pid) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the command of the agent still runs");
}

#[tokio::test]
async fn a_server_the_agent_left_running_does_not_keep_it_working() {
    let desk = Desk::with("pi", "sleep 300 & echo done").await;
    let work = desk.work(Agent::Pi);
    let said = tokio::time::timeout(Duration::from_secs(20), desk.feature.work(&work)).await;
    assert_eq!(said.expect("it ends with the agent").unwrap().trim(), "done");
}

#[tokio::test]
async fn only_the_top_folder_of_a_git_repository_can_be_listed() {
    let desk = Desk::with("pi", "true").await;
    std::fs::create_dir(desk.folder().join("src")).unwrap();
    std::fs::create_dir(desk.dir.path().join("plain")).unwrap();
    for entered in ["", "code", "~/nowhere", "~/plain", "~/code/src"] {
        let refused = desk.feature.save(&[input("folder", entered)]).await.unwrap();
        assert!(matches!(refused, Err(Refusal::Invalid { .. })), "{entered}: {refused:?}");
    }
    let refused = desk.feature.save(&[input("pi-model", "--tools")]).await.unwrap();
    assert!(matches!(refused, Err(Refusal::Invalid { .. })));
    assert_eq!(desk.feature.folders().len(), 1);
}

#[tokio::test]
async fn it_is_off_until_the_user_switches_it_on_and_goes_off_with_its_last_folder() {
    let desk = Desk::with("pi", "true").await;
    assert!(!desk.feature.on());
    assert_eq!(desk.feature.detail().await.unwrap().state.stage, Stage::Ready);
    assert_eq!(desk.feature.installed(), [Agent::Pi]);
    desk.feature.switch(true).await.unwrap().unwrap();
    assert!(desk.feature.on());

    let folder = desk.feature.folders().remove(0);
    desk.feature.act("remove-folder", Some(&folder)).await.unwrap().unwrap();

    assert!(!desk.feature.on());
    assert_eq!(desk.feature.detail().await.unwrap().state.stage, Stage::NotSetUp);
}
