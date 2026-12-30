//! ADR 0081 against the real Vault folder (`VaultDirectory`) on a temp folder: whether a note is there is decided by
//! reading the note, not by the listing of its folder, which fails for a folder that is not there yet, stops at 200
//! entries and skips links.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::sync::Arc;

use pa_adapters::outbound::vault::VaultDirectory;
use pa_application::port::inbound::{
    HarnessSave, HarnessSettings as _, MailActOutcome, MailInboxRuns as _, MailInforms as _,
};
use pa_application::service::Services;
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_domain::connector::ApprovalChoice;
use pa_domain::context::TokenCounter;
use pa_domain::mail::{MailProposal, ProposedAct};
use pa_domain::vault::VaultChoice;
use tempfile::TempDir;

const ONCE: Option<ApprovalChoice> = Some(ApprovalChoice::Once);

struct Setup {
    _dir: TempDir,
    root: PathBuf,
    services: Services,
}

/// A report with one row (m1) that proposes Inform, over a real folder as the Vault.
async fn setup() -> Setup {
    let dir = TempDir::new().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap().join("vault");
    fs::create_dir_all(&root).unwrap();
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(MailProposal::new(ProposedAct::Inform, "Only news.")));
    let mut ports = fakes.ports();
    ports.vault = Arc::new(VaultDirectory::new([], None));
    let tokens: Arc<dyn TokenCounter> = Arc::new(|text: &str| (text.encode_utf16().count() * 2).div_ceil(7));
    let settings =
        Settings { vault: Some(VaultChoice::new(root.to_str().unwrap(), None)), ..Settings::default() };
    let services = Services::new(ports, settings, tokens).expect("valid Connectors");
    let values = vec![
        ("mail_inbox_run.enabled".to_string(), "true".to_string()),
        ("mail_assist.enabled".to_string(), "true".to_string()),
    ];
    assert!(matches!(services.harness.save(&values).await.unwrap(), HarnessSave::Saved(_)));
    services.mail_inbox_runs.run_now().await.unwrap().expect("the run started");
    while services.mail_inbox_runs.running() {
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    Setup { _dir: dir, root, services }
}

impl Setup {
    async fn inform(&self, note: &str, text: &str) -> MailActOutcome {
        self.services.mail_informs.inform("m1", note, text, ONCE).await.unwrap()
    }

    async fn undo(&self) -> MailActOutcome {
        self.services.mail_informs.undo("m1", ONCE).await.unwrap()
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap()
    }
}

#[tokio::test]
async fn a_new_note_in_a_folder_that_does_not_exist_yet_is_made_and_undone() {
    let s = setup().await;
    assert!(!s.root.join("Assistant").exists());

    let done = s.inform("Assistant/2026-09-24 Viewing.md", "Viewing at 14:00.").await;

    assert!(matches!(done, MailActOutcome::Done(_)), "{done:?}");
    assert_eq!(s.read("Assistant/2026-09-24 Viewing.md"), "Viewing at 14:00.\n");
    let undone = s.undo().await;
    assert!(matches!(undone, MailActOutcome::Done(_)), "{undone:?}");
    assert!(!s.root.join("Assistant/2026-09-24 Viewing.md").exists(), "moved to .trash");
}

#[tokio::test]
async fn a_note_past_the_200th_entry_of_a_big_folder_is_found_for_inform_and_for_undo() {
    let s = setup().await;
    fs::create_dir_all(s.root.join("Daily")).unwrap();
    for n in 0..250 {
        fs::write(s.root.join(format!("Daily/n{n:03}.md")), "x\n").unwrap();
    }
    fs::write(s.root.join("Daily/zzz.md"), "Last line.\n").unwrap();

    let done = s.inform("Daily/zzz.md", "Added.").await;

    assert!(matches!(done, MailActOutcome::Done(_)), "{done:?}");
    assert_eq!(s.read("Daily/zzz.md"), "Last line.\n\nAdded.\n");
    let undone = s.undo().await;
    assert!(matches!(undone, MailActOutcome::Done(_)), "{undone:?}");
    assert_eq!(s.read("Daily/zzz.md"), "Last line.\n", "the text is taken out, not taken for gone");
}

#[tokio::test]
async fn a_note_that_is_a_link_inside_the_vault_gets_the_text_where_it_leads() {
    let s = setup().await;
    fs::write(s.root.join("Real.md"), "Real note.\n").unwrap();
    symlink(s.root.join("Real.md"), s.root.join("Link.md")).unwrap();

    let done = s.inform("Link.md", "Added.").await;

    assert!(matches!(done, MailActOutcome::Done(_)), "{done:?}");
    assert_eq!(s.read("Real.md"), "Real note.\n\nAdded.\n");
    assert!(fs::symlink_metadata(s.root.join("Link.md")).unwrap().file_type().is_symlink());
}

#[tokio::test]
async fn a_note_named_in_another_letter_case_is_the_note_where_the_file_system_says_so() {
    let s = setup().await;
    fs::write(s.root.join("House.md"), "House.\n").unwrap();
    let same_file = s.root.join("house.md").exists();

    let done = s.inform("house.md", "Added.").await;

    assert!(matches!(done, MailActOutcome::Done(_)), "{done:?}");
    // On a file system that ignores case the note is the existing one; on one that does not, a new note is made.
    if same_file {
        assert_eq!(s.read("House.md"), "House.\n\nAdded.\n");
    } else {
        assert_eq!(s.read("House.md"), "House.\n");
        assert_eq!(s.read("house.md"), "Added.\n");
    }
}

#[tokio::test]
async fn a_folder_that_cannot_be_read_is_unavailable_and_never_a_note_that_is_gone() {
    let s = setup().await;
    fs::create_dir_all(s.root.join("Locked")).unwrap();
    fs::write(s.root.join("Locked/n.md"), "Note.\n").unwrap();
    let done = s.inform("Locked/n.md", "Added.").await;
    assert!(matches!(done, MailActOutcome::Done(_)), "{done:?}");

    fs::set_permissions(s.root.join("Locked"), fs::Permissions::from_mode(0o000)).unwrap();
    let locked = s.undo().await;
    fs::set_permissions(s.root.join("Locked"), fs::Permissions::from_mode(0o755)).unwrap();

    assert!(matches!(locked, MailActOutcome::Unavailable), "{locked:?}");
    assert_eq!(s.read("Locked/n.md"), "Note.\n\nAdded.\n");
    let undone = s.undo().await;
    assert!(matches!(undone, MailActOutcome::Done(_)), "the record stayed: {undone:?}");
    assert_eq!(s.read("Locked/n.md"), "Note.\n");
}

#[tokio::test]
async fn a_note_named_below_a_file_or_as_a_folder_is_refused_by_the_vault_and_not_called_unavailable() {
    let s = setup().await;
    fs::write(s.root.join("Blocker.md"), "A note.\n").unwrap();
    fs::create_dir_all(s.root.join("Dir.md")).unwrap();

    let below_a_file = s.inform("Blocker.md/child", "Added.").await;
    let as_a_folder = s.inform("Dir.md", "Added.").await;

    assert!(matches!(below_a_file, MailActOutcome::Refused), "{below_a_file:?}");
    assert!(matches!(as_a_folder, MailActOutcome::Refused), "{as_a_folder:?}");
}
