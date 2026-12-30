//! ADR 0081: a Mail Inbox Run Report offers Inform, text from the stored summary added to a Vault note the run picks, and
//! the user can change the note and the text. Applying asks the Vault's Approval, Once; nothing is written before it, and
//! Undo all takes the text out again under an Approval of its own. Nothing becomes a Fact.
//!
//! The fake clock stands on Thursday 2026-09-24. The fake mail m1 has the subject "Viewing" and the summary
//! "Mail summary.".

use std::sync::Arc;

use pa_application::port::inbound::{
    Erase as _, EverythingErasure, HarnessSave, HarnessSettings as _, InboxReport, InboxRow, MailAct,
    MailActOutcome, MailActs as _, MailInboxRuns as _, MailInforms as _, MailRunActs as _, ProposedTask,
};
use pa_application::port::outbound::{
    Connector as _, DisclosureStore, MailAssistStore, MailInboxRunStore as _,
};
use pa_application::service::Services;
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_domain::connector::{ApprovalChoice, Disclosure};
use pa_domain::context::TokenCounter;
use pa_domain::mail::{
    AppliedDraft, InboxRowClosed, MailAssistEntry, MailAssistKind, MailAssistOrigin, MailProposal,
    ProposedAct, VerdictReply,
};
use pa_domain::vault::VaultChoice;

const VAULT: &str = "/home/me/vault";
const PLAN: &str = "Projects/Viewing plan.md";

fn estimate(text: &str) -> usize {
    (text.encode_utf16().count() * 2).div_ceil(7)
}

fn fakes() -> Fakes {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.vault.folder(VAULT);
    fakes.vault.put(PLAN, "# Viewing plan\n\nBring the papers.\n", "2026-09-20T10:00:00Z");
    fakes.model.proposal(Ok(MailProposal::new(ProposedAct::Inform, "Anna only tells the time.")));
    fakes
}

async fn services_over(fakes: &Fakes) -> Services {
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let settings = Settings { vault: Some(VaultChoice::new(VAULT, None)), ..Settings::default() };
    let services = Services::new(fakes.ports(), settings, tokens).expect("valid Connectors");
    let values = vec![
        ("mail_inbox_run.enabled".to_string(), "true".to_string()),
        ("mail_assist.enabled".to_string(), "true".to_string()),
    ];
    assert!(matches!(services.harness.save(&values).await.unwrap(), HarnessSave::Saved(_)));
    services
}

async fn run(services: &Services) -> InboxReport {
    services.mail_inbox_runs.run_now().await.unwrap().expect("the run started");
    while services.mail_inbox_runs.running() {
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    services.mail_inbox_runs.report().await.unwrap().expect("a report")
}

async fn row(services: &Services) -> InboxRow {
    services.mail_inbox_runs.report().await.unwrap().expect("a report").rows.remove(0)
}

fn disclosures(fakes: &Fakes) -> Vec<Disclosure> {
    DisclosureStore::all(&*fakes.store).unwrap()
}

/// The text the report proposes, the way the client shows it, as the user would send it back.
async fn proposed(services: &Services) -> (String, String) {
    let inform = row(services).await.proposals.remove(0);
    assert_eq!(inform.act, ProposedAct::Inform);
    (inform.note.unwrap(), inform.text.unwrap())
}

#[tokio::test]
async fn an_informing_mail_gets_inform_with_its_summary_for_the_note_its_subject_matches_and_archive() {
    let fakes = fakes();
    let services = services_over(&fakes).await;

    let report = run(&services).await;

    let proposals = &report.rows[0].proposals;
    assert_eq!(
        proposals.iter().map(|p| p.act).collect::<Vec<_>>(),
        [ProposedAct::Inform, ProposedAct::Archive]
    );
    assert_eq!(proposals[0].note.as_deref(), Some(PLAN));
    assert_eq!(proposals[0].text.as_deref(), Some("### 2026-09-24 Viewing\n\nMail summary."));
}

#[tokio::test]
async fn a_subject_that_matches_no_note_proposes_a_new_note_named_by_day_and_subject_in_the_writable_folder()
{
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.vault.folder(VAULT);
    fakes.vault.put("Projects/Garden.md", "Roses.", "2026-09-20T10:00:00Z");
    fakes.model.proposal(Ok(MailProposal::new(ProposedAct::Inform, "Only news.")));
    let services = services_over(&fakes).await;

    run(&services).await;

    let (note, _) = proposed(&services).await;
    assert_eq!(note, "Assistant/2026-09-24 Viewing.md");
}

#[tokio::test]
async fn without_a_vault_or_a_stored_summary_the_mail_gets_archive_and_no_inform() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(MailProposal::new(ProposedAct::Inform, "Only news.")));
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let services = Services::new(fakes.ports(), Settings::default(), tokens).unwrap();
    let values = vec![
        ("mail_inbox_run.enabled".to_string(), "true".to_string()),
        ("mail_assist.enabled".to_string(), "true".to_string()),
    ];
    services.harness.save(&values).await.unwrap();

    let report = run(&services).await;

    assert_eq!(report.rows[0].proposals.iter().map(|p| p.act).collect::<Vec<_>>(), [ProposedAct::Archive]);
}

#[tokio::test]
async fn inform_without_an_answer_asks_the_approval_with_the_note_and_the_exact_text_and_writes_nothing() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    let before = fakes.vault.get(PLAN);

    let asked = services.mail_informs.inform("m1", &note, &text, None).await.unwrap();

    let MailActOutcome::ApprovalNeeded(request) = asked else { panic!("{asked:?}") };
    assert_eq!((request.connector.as_str(), request.tool.as_str()), ("vault", "edit"));
    assert_eq!(
        request.arguments,
        serde_json::json!({ "does": "Adds the text to the end of the note", "note": PLAN, "text": text })
            .to_string()
    );
    assert_eq!(request.offered, [ApprovalChoice::Once, ApprovalChoice::Deny]);
    assert_eq!(fakes.vault.get(PLAN), before);
    assert!(disclosures(&fakes).is_empty());
    assert_eq!(row(&services).await.closed_as, None);
}

#[tokio::test]
async fn a_denied_inform_writes_nothing_and_leaves_the_row_open() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;

    let denied = services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Deny)).await.unwrap();

    assert!(matches!(denied, MailActOutcome::Denied(_)));
    assert_eq!(fakes.vault.get(PLAN).as_deref(), Some("# Viewing plan\n\nBring the papers.\n"));
    assert!(disclosures(&fakes).is_empty());
    assert_eq!(row(&services).await.closed_as, None);
}

#[tokio::test]
async fn once_adds_the_exact_text_at_the_end_of_the_note_with_a_disclosure_and_makes_no_fact() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;

    let done = services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();

    assert!(matches!(done, MailActOutcome::Done(_)));
    assert_eq!(
        fakes.vault.get(PLAN).unwrap(),
        format!("# Viewing plan\n\nBring the papers.\n\n{text}\n"),
        "the text shown is the text written"
    );
    let disclosures = disclosures(&fakes);
    assert_eq!(disclosures.len(), 1);
    assert_eq!((disclosures[0].connector.as_str(), disclosures[0].tool.as_str()), ("vault", "edit"));
    assert_eq!((disclosures[0].session_id.as_ref(), disclosures[0].choice), (None, ApprovalChoice::Once));
    let applied = row(&services).await;
    assert_eq!(
        (applied.closed_as, applied.applied),
        (Some(InboxRowClosed::Applied), vec![ProposedAct::Inform])
    );
    assert!(fakes.store.facts().is_empty(), "no Fact comes from a note Inform wrote");
}

#[tokio::test]
async fn the_user_can_change_the_note_and_the_text_and_a_new_note_is_made_with_the_changed_text() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;

    let done = services
        .mail_informs
        .inform(
            "m1",
            "Journal/Viewings",
            "  Viewing is at 14:00, Kerkstraat 3.  ",
            Some(ApprovalChoice::Once),
        )
        .await
        .unwrap();

    assert!(matches!(done, MailActOutcome::Done(_)));
    assert_eq!(
        fakes.vault.get("Journal/Viewings.md").as_deref(),
        Some("Viewing is at 14:00, Kerkstraat 3.\n")
    );
    assert_eq!(disclosures(&fakes)[0].tool, "write");
    assert_eq!(disclosures(&fakes)[0].destination.as_deref(), Some("Journal/Viewings.md"));
    // The note the run picked is untouched.
    assert_eq!(fakes.vault.get(PLAN).as_deref(), Some("# Viewing plan\n\nBring the papers.\n"));
}

#[tokio::test]
async fn inform_refuses_a_flagged_mail_a_blank_text_a_bad_note_a_second_inform_and_a_closed_row() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let once = Some(ApprovalChoice::Once);

    let blank = services.mail_informs.inform("m1", PLAN, "  ", once).await.unwrap();
    let hidden = services.mail_informs.inform("m1", ".obsidian/x", "Text", once).await.unwrap();
    let long = services.mail_informs.inform("m1", PLAN, &"x".repeat(4_001), once).await.unwrap();
    let unknown = services.mail_informs.inform("nope", PLAN, "Text", once).await.unwrap();
    assert!(matches!(blank, MailActOutcome::Invalid));
    assert!(matches!(hidden, MailActOutcome::Invalid));
    assert!(matches!(long, MailActOutcome::Invalid));
    assert!(matches!(unknown, MailActOutcome::NotInRun));
    assert!(disclosures(&fakes).is_empty());

    services.mail_informs.inform("m1", PLAN, "First", once).await.unwrap();
    let second = services.mail_informs.inform("m1", PLAN, "Second", once).await.unwrap();
    assert!(matches!(second, MailActOutcome::NotAllowed));
    assert_eq!(fakes.vault.get(PLAN).unwrap().matches("First").count(), 1);
}

#[tokio::test]
async fn a_flagged_mail_a_kept_row_and_an_archived_row_get_no_inform() {
    let flagged = fakes();
    flagged.model.verdict(Ok(VerdictReply {
        spam_or_phishing: true,
        assistant_instructions: false,
        reason: "Phishing.".into(),
    }));
    let services = services_over(&flagged).await;
    let report = run(&services).await;
    assert_eq!(report.rows[0].proposals.iter().map(|p| p.act).collect::<Vec<_>>(), [ProposedAct::Archive]);
    let refused = services.mail_informs.inform("m1", PLAN, "Text", Some(ApprovalChoice::Once)).await.unwrap();
    assert!(matches!(refused, MailActOutcome::NotAllowed));
    assert_eq!(flagged.vault.get(PLAN).as_deref(), Some("# Viewing plan\n\nBring the papers.\n"));

    let kept = fakes();
    let services = services_over(&kept).await;
    run(&services).await;
    services.mail_inbox_runs.close("m1", InboxRowClosed::Kept).await.unwrap();
    let refused = services.mail_informs.inform("m1", PLAN, "Text", Some(ApprovalChoice::Once)).await.unwrap();
    assert!(matches!(refused, MailActOutcome::NotAllowed));
}

#[tokio::test]
async fn undo_of_text_added_to_a_note_asks_its_approval_then_removes_only_that_text_and_opens_the_row() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    // The user typed more in the note since.
    let current = fakes.vault.get(PLAN).unwrap();
    fakes.vault.put(PLAN, &format!("{current}\nMy own line.\n"), "2026-09-26T10:00:00Z");

    let asked = services.mail_informs.undo("m1", None).await.unwrap();
    let MailActOutcome::ApprovalNeeded(request) = asked else { panic!("{asked:?}") };
    assert_eq!(request.tool, "edit");
    assert!(fakes.vault.get(PLAN).unwrap().contains(&text), "nothing is removed before the answer");
    let done = services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();

    assert!(matches!(done, MailActOutcome::Done(_)));
    assert_eq!(fakes.vault.get(PLAN).unwrap(), "# Viewing plan\n\nBring the papers.\n\nMy own line.\n");
    let open = row(&services).await;
    assert_eq!((open.closed_as, open.applied), (None, vec![]));
    assert_eq!(disclosures(&fakes).len(), 2);
}

#[tokio::test]
async fn undo_of_a_note_inform_made_moves_it_to_trash_while_its_text_is_unchanged_and_else_takes_the_text_out()
 {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    services
        .mail_informs
        .inform("m1", "Journal/Viewings", "Viewing at 14:00.", Some(ApprovalChoice::Once))
        .await
        .unwrap();

    services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();

    assert_eq!(fakes.vault.get("Journal/Viewings.md"), None);
    assert_eq!(fakes.vault.get(".trash/Viewings.md").as_deref(), Some("Viewing at 14:00.\n"));
    assert_eq!(disclosures(&fakes)[0].tool, "trash");

    // Made again, then changed by the user: the note stays, only Inform's text goes.
    services
        .mail_informs
        .inform("m1", "Journal/Other", "Viewing at 14:00.", Some(ApprovalChoice::Once))
        .await
        .unwrap();
    fakes.vault.put("Journal/Other.md", "Intro.\nViewing at 14:00.\n", "2026-09-26T10:00:00Z");
    services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();
    assert_eq!(fakes.vault.get("Journal/Other.md").as_deref(), Some("Intro.\n"));
}

#[tokio::test]
async fn inform_with_a_task_applies_as_a_set_and_the_row_stays_applied_until_both_are_undone() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    let task = ProposedTask { act: ProposedAct::Task, title: "Call Anna".into(), due: None };
    services.mail_run_acts.apply("m1", &[task]).await.unwrap();
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();

    services.mail_run_acts.undo("m1").await.unwrap();
    let after_tasks = row(&services).await;
    assert_eq!(
        (after_tasks.closed_as, after_tasks.applied),
        (Some(InboxRowClosed::Applied), vec![ProposedAct::Inform])
    );

    services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();
    assert_eq!(row(&services).await.closed_as, None);
}

/// Replaces the stored verdict of m1 with one whose sender check has the given result.
fn verdict_with_auth(fakes: &Fakes, auth: &str) {
    let body = serde_json::json!({
        "spamOrPhishing": false, "assistantInstructions": false, "auth": auth, "authDomain": "example.com",
        "reason": "Checked.",
    });
    let now = chrono::Utc::now();
    MailAssistStore::save(
        &*fakes.store,
        &MailAssistEntry {
            mail_id: "m1".into(),
            thread_id: "t-m1".into(),
            kind: MailAssistKind::Verdict,
            body: body.to_string(),
            model: None,
            origin: Some(MailAssistOrigin::User),
            created_at: now,
            updated_at: now,
        },
    )
    .unwrap();
}

#[tokio::test]
async fn undo_with_the_vault_off_is_unavailable_and_keeps_the_record_until_the_vault_is_back() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    fakes.vault.remove_folder(VAULT);

    let off = services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();

    assert!(matches!(off, MailActOutcome::Unavailable), "{off:?}");
    assert_eq!(row(&services).await.applied, [ProposedAct::Inform], "the record stays");
    fakes.vault.folder(VAULT);
    let done = services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();
    assert!(matches!(done, MailActOutcome::Done(_)), "{done:?}");
    assert_eq!(fakes.vault.get(PLAN).unwrap(), "# Viewing plan\n\nBring the papers.\n");
}

#[tokio::test]
async fn text_with_and_lt_gt_characters_is_written_as_shown_in_a_new_and_in_an_existing_note_and_undone() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let text = "R&D <b>Anna</b> &amp; Bob &lt;x&gt; AT&T";
    let once = Some(ApprovalChoice::Once);

    services.mail_informs.inform("m1", "Journal/Escapes", text, once).await.unwrap();
    assert_eq!(fakes.vault.get("Journal/Escapes.md"), Some(format!("{text}\n")));
    let undone = services.mail_informs.undo("m1", once).await.unwrap();
    assert!(matches!(undone, MailActOutcome::Done(_)), "{undone:?}");
    assert_eq!(fakes.vault.get("Journal/Escapes.md"), None);

    services.mail_informs.inform("m1", PLAN, text, once).await.unwrap();
    assert_eq!(fakes.vault.get(PLAN), Some(format!("# Viewing plan\n\nBring the papers.\n\n{text}\n")));
    let undone = services.mail_informs.undo("m1", once).await.unwrap();
    assert!(matches!(undone, MailActOutcome::Done(_)), "{undone:?}");
    assert_eq!(fakes.vault.get(PLAN).unwrap(), "# Viewing plan\n\nBring the papers.\n");
}

#[tokio::test]
async fn a_txt_note_gets_the_text_added_and_no_md_copy_is_made() {
    let fakes = fakes();
    fakes.vault.put("Projects/Meeting.txt", "Agenda.\n", "2026-09-20T10:00:00Z");
    let services = services_over(&fakes).await;
    run(&services).await;

    let done = services
        .mail_informs
        .inform("m1", "Projects/Meeting.txt", "Viewing at 14:00.", Some(ApprovalChoice::Once))
        .await
        .unwrap();

    assert!(matches!(done, MailActOutcome::Done(_)), "{done:?}");
    assert_eq!(fakes.vault.get("Projects/Meeting.txt").as_deref(), Some("Agenda.\n\nViewing at 14:00.\n"));
    assert_eq!(fakes.vault.get("Projects/Meeting.txt.md"), None);
}

#[tokio::test]
async fn an_edit_sends_only_the_added_text_with_a_one_line_anchor_and_says_what_it_does() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;

    let asked = services.mail_informs.inform("m1", &note, &text, None).await.unwrap();
    let MailActOutcome::ApprovalNeeded(request) = asked else { panic!("{asked:?}") };
    let shown: serde_json::Value = serde_json::from_str(&request.arguments).unwrap();
    assert_eq!(shown["does"], "Adds the text to the end of the note");
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();

    let sent: serde_json::Value = serde_json::from_str(&disclosures(&fakes)[0].arguments).unwrap();
    assert_eq!((sent["note"].as_str(), sent["text"].as_str()), (Some(PLAN), Some(text.as_str())));
    assert_eq!(fakes.vault.get(PLAN).unwrap(), format!("# Viewing plan\n\nBring the papers.\n\n{text}\n"));
    let undo = services.mail_informs.undo("m1", None).await.unwrap();
    let MailActOutcome::ApprovalNeeded(request) = undo else { panic!("{undo:?}") };
    let shown: serde_json::Value = serde_json::from_str(&request.arguments).unwrap();
    assert_eq!(shown["does"], "Removes the text from the note");
}

#[tokio::test]
async fn a_failed_sender_check_or_a_missing_verdict_gets_no_inform() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    verdict_with_auth(&fakes, "fail");

    let failed = services.mail_informs.inform("m1", PLAN, "Text", Some(ApprovalChoice::Once)).await.unwrap();
    assert!(matches!(failed, MailActOutcome::NotAllowed), "{failed:?}");

    MailAssistStore::delete_for_mail(&*fakes.store, "m1").unwrap();
    let none = services.mail_informs.inform("m1", PLAN, "Text", Some(ApprovalChoice::Once)).await.unwrap();
    assert!(matches!(none, MailActOutcome::NotAllowed), "{none:?}");
    assert_eq!(fakes.vault.get(PLAN).as_deref(), Some("# Viewing plan\n\nBring the papers.\n"));
    assert!(disclosures(&fakes).is_empty());
}

#[tokio::test]
async fn always_is_not_offered_for_inform_or_its_undo_and_sends_nothing() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;

    let always =
        services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Always)).await.unwrap();
    assert!(matches!(always, MailActOutcome::NotOffered), "{always:?}");
    assert!(disclosures(&fakes).is_empty());

    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    let always = services.mail_informs.undo("m1", Some(ApprovalChoice::Always)).await.unwrap();
    assert!(matches!(always, MailActOutcome::NotOffered), "{always:?}");
    assert_eq!(disclosures(&fakes).len(), 1);
}

#[tokio::test]
async fn inform_makes_no_recall_row_and_no_notebook_page() {
    let fakes = fakes().with_folder();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;

    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();

    assert!(fakes.store.facts().is_empty());
    assert!(fakes.folder.as_ref().unwrap().paths().is_empty());
}

#[tokio::test]
async fn undo_of_text_the_user_changed_drops_the_record_and_says_the_text_stays() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    let edited = fakes.vault.get(PLAN).unwrap().replace("Mail summary.", "My own words.");
    fakes.vault.put(PLAN, &edited, "2026-09-26T10:00:00Z");

    let stays = services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();

    let MailActOutcome::TextStays(request) = stays else { panic!("{stays:?}") };
    assert!(request.arguments.contains(PLAN));
    assert_eq!(fakes.vault.get(PLAN).unwrap(), edited, "nothing is written");
    let open = row(&services).await;
    assert_eq!((open.closed_as, open.applied), (None, vec![]), "the record is gone, the row is open");
    assert_eq!(disclosures(&fakes).len(), 1, "no call was sent");
}

#[tokio::test]
async fn undo_of_text_in_a_note_over_24_kb_says_the_text_stays() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    let long = format!("{}\n{text}\n", "A long line.\n".repeat(3_000));
    fakes.vault.put(PLAN, &long, "2026-09-26T10:00:00Z");

    let stays = services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();

    assert!(matches!(stays, MailActOutcome::TextStays(_)), "{stays:?}");
    assert_eq!(row(&services).await.applied, Vec::<ProposedAct>::new());
}

#[tokio::test]
async fn undo_of_a_note_that_is_gone_or_moved_says_the_text_may_still_be_in_it_and_sends_nothing() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    services
        .mail_informs
        .inform("m1", "Journal/Viewings", "Viewing at 14:00.", Some(ApprovalChoice::Once))
        .await
        .unwrap();
    fakes.vault.remove("Journal/Viewings.md");

    let done = services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();

    let MailActOutcome::TextStays(request) = done else { panic!("{done:?}") };
    assert!(request.arguments.contains("If you moved it, the text is still in it"), "{request:?}");
    assert_eq!(disclosures(&fakes).len(), 1);
    assert_eq!(row(&services).await.applied, Vec::<ProposedAct>::new());
}

#[tokio::test]
async fn a_subject_search_matches_whole_words_only() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.vault.folder(VAULT);
    // The fake mail's subject is "Viewing"; "Viewings" holds it only as a part of a word.
    fakes.vault.put("Projects/Viewings.md", "Many viewings.", "2026-09-22T10:00:00Z");
    fakes.model.proposal(Ok(MailProposal::new(ProposedAct::Inform, "Only news.")));
    let services = services_over(&fakes).await;

    run(&services).await;

    let (note, _) = proposed(&services).await;
    assert_eq!(note, "Assistant/2026-09-24 Viewing.md", "a part of a word is no match");
}

/// A clock the test moves forward by hand.
struct Jumping(std::sync::Mutex<chrono::DateTime<chrono::Utc>>);

impl pa_application::port::outbound::Clock for Jumping {
    fn now(&self) -> chrono::DateTime<chrono::Utc> {
        *self.0.lock().unwrap()
    }
}

#[tokio::test]
async fn a_new_notes_name_and_heading_carry_the_day_of_the_run_not_the_day_the_report_is_built() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.vault.folder(VAULT);
    fakes.model.proposal(Ok(MailProposal::new(ProposedAct::Inform, "Only news.")));
    let clock = Arc::new(Jumping(std::sync::Mutex::new("2026-09-24T10:00:00Z".parse().unwrap())));
    let mut ports = fakes.ports();
    ports.clock = clock.clone();
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let settings = Settings { vault: Some(VaultChoice::new(VAULT, None)), ..Settings::default() };
    let services = Services::new(ports, settings, tokens).expect("valid Connectors");
    let values = vec![
        ("mail_inbox_run.enabled".to_string(), "true".to_string()),
        ("mail_assist.enabled".to_string(), "true".to_string()),
    ];
    services.harness.save(&values).await.unwrap();
    run(&services).await;

    *clock.0.lock().unwrap() = "2026-09-26T09:00:00Z".parse().unwrap();

    let inform = row(&services).await.proposals.remove(0);
    assert_eq!(inform.note.as_deref(), Some("Assistant/2026-09-24 Viewing.md"));
    assert!(inform.text.unwrap().starts_with("### 2026-09-24 Viewing"));
}

#[tokio::test]
async fn words_typed_on_after_informs_last_line_keep_the_text_in_place_and_the_undo_says_it_stays() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    let typed = fakes.vault.get(PLAN).unwrap().replace("Mail summary.", "Mail summary. Call Anna.");
    fakes.vault.put(PLAN, &typed, "2026-09-26T10:00:00Z");

    let stays = services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();

    assert!(matches!(stays, MailActOutcome::TextStays(_)), "{stays:?}");
    assert_eq!(fakes.vault.get(PLAN).unwrap(), typed);
}

#[tokio::test]
async fn a_note_that_ends_without_a_line_break_gets_the_text_and_undo_gives_the_note_back() {
    let fakes = fakes();
    fakes.vault.put(PLAN, "# Viewing plan\n\nBring the papers.", "2026-09-20T10:00:00Z");
    let services = services_over(&fakes).await;
    run(&services).await;
    let once = Some(ApprovalChoice::Once);

    services.mail_informs.inform("m1", PLAN, "Added.", once).await.unwrap();
    assert_eq!(fakes.vault.get(PLAN).unwrap(), "# Viewing plan\n\nBring the papers.\n\nAdded.\n");
    services.mail_informs.undo("m1", once).await.unwrap();

    assert_eq!(fakes.vault.get(PLAN).unwrap(), "# Viewing plan\n\nBring the papers.");
}

#[tokio::test]
async fn a_last_line_that_occurs_twice_is_no_anchor_and_the_whole_note_is_sent() {
    let fakes = fakes();
    let note = "- item\nOther.\n- item\n";
    fakes.vault.put(PLAN, note, "2026-09-20T10:00:00Z");
    let services = services_over(&fakes).await;
    run(&services).await;

    let done = services.mail_informs.inform("m1", PLAN, "Added.", Some(ApprovalChoice::Once)).await.unwrap();

    assert!(matches!(done, MailActOutcome::Done(_)), "{done:?}");
    assert_eq!(fakes.vault.get(PLAN).unwrap(), format!("{note}\nAdded.\n"));
    // The Disclosure keeps the note's name and the added text, not the note.
    let kept: serde_json::Value = serde_json::from_str(&disclosures(&fakes)[0].arguments).unwrap();
    assert_eq!((kept["note"].as_str(), kept["text"].as_str()), (Some(PLAN), Some("Added.")));
    assert!(kept.get("changes").is_none(), "{kept}");
    assert!(!disclosures(&fakes)[0].arguments.contains("Other."), "the note is not copied");
}

#[tokio::test]
async fn a_folder_that_cannot_be_read_is_unavailable_for_inform_and_undo_and_the_record_stays() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    fakes.vault.set_unreadable(true);
    let blocked = services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    assert!(matches!(blocked, MailActOutcome::Unavailable), "{blocked:?}");
    fakes.vault.set_unreadable(false);
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();

    fakes.vault.set_unreadable(true);
    let off = services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();

    assert!(matches!(off, MailActOutcome::Unavailable), "{off:?}");
    assert_eq!(
        row(&services).await.applied,
        [ProposedAct::Inform],
        "a read error is not a note that is gone"
    );
    fakes.vault.set_unreadable(false);
    let done = services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();
    assert!(matches!(done, MailActOutcome::Done(_)), "{done:?}");
}

#[tokio::test]
async fn the_note_search_needs_three_words_of_the_subject_and_all_four_are_tried_first() {
    let fakes = fakes();
    fakes.vault.put("Flat/Kerkstraat.md", "Kerkstraat is the street.", "2026-09-21T10:00:00Z");
    fakes.vault.put("Flat/Offer.md", "Kerkstraat offer price.", "2026-09-20T10:00:00Z");
    let services = services_over(&fakes).await;

    let four = services.vault.matching_note("Kerkstraat offer price weeks");
    let only_one = services.vault.matching_note("Kerkstraat garden fence cellar");

    assert_eq!(
        four.as_deref(),
        Some("Flat/Offer.md"),
        "three of the four words, not the newer note with one"
    );
    assert_eq!(only_one, None, "one word is not enough for a subject of four words");
    assert_eq!(services.vault.matching_note("Kerkstraat").as_deref(), Some("Flat/Kerkstraat.md"));
}

#[tokio::test]
async fn after_the_text_stays_the_tasks_are_still_undone_and_the_row_is_open() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    let task = ProposedTask { act: ProposedAct::Task, title: "Call Anna".into(), due: None };
    services.mail_run_acts.apply("m1", &[task]).await.unwrap();
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    let edited = fakes.vault.get(PLAN).unwrap().replace("Mail summary.", "My own words.");
    fakes.vault.put(PLAN, &edited, "2026-09-26T10:00:00Z");

    let stays = services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();
    assert!(matches!(stays, MailActOutcome::TextStays(_)), "{stays:?}");
    let after_stays = row(&services).await;
    assert_eq!(after_stays.applied, [ProposedAct::Task], "the Task is still there to undo");
    assert_eq!(after_stays.inform_note, None);
    services.mail_run_acts.undo("m1").await.unwrap();

    let open = row(&services).await;
    assert_eq!((open.closed_as, open.applied), (None, vec![]));
}

#[tokio::test]
async fn a_second_inform_with_text_the_note_already_holds_is_refused_after_the_text_stays() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    let typed = fakes.vault.get(PLAN).unwrap().replace("Mail summary.", "Mail summary. Call Anna.");
    fakes.vault.put(PLAN, &typed, "2026-09-26T10:00:00Z");
    let stays = services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();
    assert!(matches!(stays, MailActOutcome::TextStays(_)), "{stays:?}");

    let again = services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();

    assert!(matches!(again, MailActOutcome::NotAllowed), "{again:?}");
    assert_eq!(fakes.vault.get(PLAN).unwrap(), typed, "the note is unchanged");
    assert_eq!(disclosures(&fakes).len(), 1, "nothing was sent");
}

#[tokio::test]
async fn a_report_searches_the_vault_once_for_an_open_row_and_never_for_a_done_row() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    let searched = fakes.vault.searches();
    assert!(searched >= 1);

    row(&services).await;
    row(&services).await;
    assert_eq!(fakes.vault.searches(), searched, "the note of an open row is kept, not searched again");

    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    row(&services).await;
    services.mail_inbox_runs.close("m1", InboxRowClosed::Skipped).await.unwrap();
    row(&services).await;
    assert_eq!(fakes.vault.searches(), searched, "a done row triggers no search");
}

#[tokio::test]
async fn the_note_search_needs_three_words_when_the_subject_has_four_and_ignores_a_forward_prefix() {
    let fakes = fakes();
    fakes.vault.put("Flat/Garden.md", "Kerkstraat garden.", "2026-09-21T10:00:00Z");
    let services = services_over(&fakes).await;

    let two_of_four = services.vault.matching_note("Kerkstraat garden fence cellar");
    let forwarded = services.vault.matching_note("Forward: Kerkstraat garden");

    assert_eq!(two_of_four, None, "two of four words are too few");
    assert_eq!(forwarded.as_deref(), Some("Flat/Garden.md"), "\"Forward\" is no word of the subject");
}

#[tokio::test]
async fn a_row_closed_as_spam_is_not_offered_inform_and_the_backend_refuses_it() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    services.mail_inbox_runs.close("m1", InboxRowClosed::Spam).await.unwrap();

    let refused = services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();

    assert!(matches!(refused, MailActOutcome::NotAllowed), "{refused:?}");
    let proposals = row(&services).await.proposals;
    assert!(proposals.iter().all(|p| p.act != ProposedAct::Inform), "{proposals:?}");
    assert_eq!(fakes.vault.get(PLAN).as_deref(), Some("# Viewing plan\n\nBring the papers.\n"));
}

#[tokio::test]
async fn a_row_with_an_inform_record_is_not_searched_for_a_note_and_proposes_inform_from_the_record() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    // A new process: nothing is remembered of the note, so only the record can name it.
    let reloaded = services_over(&fakes).await;
    let searched = fakes.vault.searches();

    let done = row(&reloaded).await;

    assert_eq!(fakes.vault.searches(), searched, "no search for a row with an Inform record");
    let inform = done.proposals.iter().find(|p| p.act == ProposedAct::Inform).expect("Inform is proposed");
    assert_eq!((inform.note.as_deref(), inform.text.as_deref()), (Some(PLAN), Some(text.trim())));
    assert_eq!(done.applied, [ProposedAct::Inform]);
}

#[tokio::test]
async fn undo_all_after_a_reload_brings_the_row_back_with_its_form() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    // A new process: the note cache of the report is empty, and the note the subject matches is gone.
    let reloaded = services_over(&fakes).await;
    fakes.vault.put(PLAN, "# Other\n", "2026-09-27T10:00:00Z");

    let done = row(&reloaded).await;
    reloaded.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();
    let open = row(&reloaded).await;

    assert_eq!(done.proposals[0].act, ProposedAct::Inform);
    assert_eq!(done.proposals[0].note.as_deref(), Some(PLAN));
    assert_eq!(open.proposals[0].act, ProposedAct::Inform);
    assert_eq!((open.closed_as, open.applied), (None, vec![]));
}

#[tokio::test]
async fn a_row_with_an_inform_record_and_no_task_stays_in_the_report_after_a_later_run_until_undo() {
    let fakes = Fakes::new().with_gmail_mails(2);
    fakes.vault.folder(VAULT);
    fakes.vault.put(PLAN, "# Viewing plan\n\nBring the papers.\n", "2026-09-20T10:00:00Z");
    fakes.model.proposal(Ok(MailProposal::new(ProposedAct::Inform, "Anna only tells the time.")));
    fakes.model.proposal(Ok(MailProposal::new(ProposedAct::Inform, "Anna only tells the time.")));
    let services = services_over(&fakes).await;
    services.harness.save(&[("mail_inbox_run.max_mails".into(), "1".into())]).await.unwrap();
    let first = run(&services).await;
    let taken = first.rows[0].mail_id.clone();
    let (note, text) = proposed(&services).await;
    services.mail_informs.inform(&taken, &note, &text, Some(ApprovalChoice::Once)).await.unwrap();

    let second = run(&services).await;

    assert_eq!(second.run.id, 2, "the second run took the other mail");
    let kept = second.rows.iter().find(|r| r.mail_id == taken).expect("the informed row stays");
    assert_eq!(kept.applied, [ProposedAct::Inform]);
    services.mail_informs.undo(&taken, Some(ApprovalChoice::Once)).await.unwrap();
    let after = services.mail_inbox_runs.report().await.unwrap().unwrap();
    let undone = after.rows.iter().find(|r| r.mail_id == taken).expect("undone, the row is open");
    assert_eq!((undone.closed_as, undone.applied.clone()), (None, vec![]));
}

#[tokio::test]
async fn inform_then_archive_then_unarchive_leaves_an_applied_row_and_the_inform_undo_opens_it() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    services.mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Once)).await.unwrap();
    services.mail_acts.act("m1", MailAct::Unarchive, Some(ApprovalChoice::Once)).await.unwrap();

    let applied = row(&services).await;
    assert_eq!(applied.closed_as, Some(InboxRowClosed::Applied));
    assert_eq!(applied.applied, [ProposedAct::Inform]);
    services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();

    let open = row(&services).await;
    assert_eq!((open.closed_as, open.applied), (None, vec![]));
}

#[tokio::test]
async fn the_undo_of_an_inform_leaves_the_row_applied_while_the_draft_of_a_reply_is_there() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    let draft = AppliedDraft {
        mail_id: "m1".into(),
        body: "Dear Harm".into(),
        created: true,
        applied_at: "2026-09-23T10:00:00Z".parse().unwrap(),
    };
    fakes.store.add_draft(&draft).unwrap();
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();

    assert_eq!(row(&services).await.closed_as, Some(InboxRowClosed::Applied));
    services.mail_run_acts.undo("m1").await.unwrap();
    assert_eq!(row(&services).await.closed_as, None);
}

#[tokio::test]
async fn inform_then_report_spam_then_not_spam_leaves_an_applied_row_and_the_inform_undo_opens_it() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    services.mail_acts.act("m1", MailAct::ReportSpam, Some(ApprovalChoice::Once)).await.unwrap();
    services.mail_acts.act("m1", MailAct::UnreportSpam, Some(ApprovalChoice::Once)).await.unwrap();

    let applied = row(&services).await;
    assert_eq!(applied.closed_as, Some(InboxRowClosed::Applied));
    assert_eq!(applied.applied, [ProposedAct::Inform]);
    services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();

    let open = row(&services).await;
    assert_eq!((open.closed_as, open.applied), (None, vec![]));
}

#[tokio::test]
async fn a_row_whose_proposals_do_not_include_inform_refuses_it() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.vault.folder(VAULT);
    fakes.vault.put(PLAN, "# Viewing plan\n\nBring the papers.\n", "2026-09-20T10:00:00Z");
    fakes.model.proposal(Ok(MailProposal::new(ProposedAct::Archive, "Nothing to keep.")));
    let services = services_over(&fakes).await;
    let report = run(&services).await;
    assert!(report.rows[0].proposals.iter().all(|p| p.act != ProposedAct::Inform));

    let refused = services.mail_informs.inform("m1", PLAN, "Text", Some(ApprovalChoice::Once)).await.unwrap();

    assert!(matches!(refused, MailActOutcome::NotAllowed), "{refused:?}");
    assert_eq!(fakes.vault.get(PLAN).as_deref(), Some("# Viewing plan\n\nBring the papers.\n"));
    assert!(disclosures(&fakes).is_empty(), "nothing was sent");
}

/// Two mails whose Informs go to the same note, which does not exist yet: the first makes it, the second adds to it.
async fn two_informs_in(fakes: &Fakes, services: &Services) -> (String, String) {
    let report = run(services).await;
    let ids: Vec<String> = report.rows.iter().map(|r| r.mail_id.clone()).collect();
    let once = Some(ApprovalChoice::Once);
    services.mail_informs.inform(&ids[0], "Journal/Viewings", "First text.", once).await.unwrap();
    services.mail_informs.inform(&ids[1], "Journal/Viewings", "Second text.", once).await.unwrap();
    assert_eq!(
        fakes.vault.get("Journal/Viewings.md").as_deref(),
        Some("First text.\n\nSecond text.\n"),
        "the second text is added to the note the first made"
    );
    (ids[0].clone(), ids[1].clone())
}

fn two_mails() -> Fakes {
    let fakes = Fakes::new().with_gmail_mails(2);
    fakes.vault.folder(VAULT);
    fakes.model.proposal(Ok(MailProposal::new(ProposedAct::Inform, "News.")));
    fakes.model.proposal(Ok(MailProposal::new(ProposedAct::Inform, "More news.")));
    fakes
}

async fn erase_with_vault_notes(services: &Services) -> pa_application::port::outbound::ErasedVaultNotes {
    let EverythingErasure::Erased { vault_notes, .. } =
        services.erase.erase_everything("ERASE", true).await.unwrap()
    else {
        panic!("confirmed")
    };
    vault_notes
}

#[tokio::test]
async fn erase_everything_deletes_a_note_one_inform_made() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let once = Some(ApprovalChoice::Once);
    services.mail_informs.inform("m1", "Journal/Viewings", "Made text.", once).await.unwrap();
    assert_eq!(fakes.vault.get("Journal/Viewings.md").as_deref(), Some("Made text.\n"));

    let erased = erase_with_vault_notes(&services).await;

    assert_eq!(erased.erased, 1);
    assert_eq!(fakes.vault.get("Journal/Viewings.md"), None, "deleted, as any note the assistant wrote");
    assert_eq!(fakes.vault.get(".trash/Viewings.md"), None, "not moved to the trash");
    assert_eq!(fakes.vault.get(PLAN).as_deref(), Some("# Viewing plan\n\nBring the papers.\n"));
}

#[tokio::test]
async fn erase_everything_takes_out_every_text_inform_added_to_a_note_it_made_and_deletes_the_note() {
    let fakes = two_mails();
    let services = services_over(&fakes).await;
    two_informs_in(&fakes, &services).await;

    let erased = erase_with_vault_notes(&services).await;

    assert_eq!(erased.erased, 1);
    assert_eq!(fakes.vault.get("Journal/Viewings.md"), None, "nothing else was in the note");
    assert_eq!(fakes.vault.get(".trash/Viewings.md"), None, "not moved to the trash");
}

#[tokio::test]
async fn erase_everything_keeps_a_note_with_the_users_own_text_and_takes_only_the_inform_texts_out() {
    let fakes = two_mails();
    let services = services_over(&fakes).await;
    two_informs_in(&fakes, &services).await;
    fakes.vault.put(
        "Journal/Viewings.md",
        "First text.\n\nMy own line.\n\nSecond text.\n",
        "2026-09-26T10:00:00Z",
    );

    let erased = erase_with_vault_notes(&services).await;

    assert_eq!(erased.erased, 1);
    assert_eq!(fakes.vault.get("Journal/Viewings.md").as_deref(), Some("My own line.\n"));
    assert_eq!(fakes.vault.get(".trash/Viewings.md"), None);
}

/// Two mails, one batch of one: the first run takes one, a second run takes the other.
async fn informed_then_a_later_run(act: Option<MailAct>, task: bool) -> Vec<String> {
    let fakes = Fakes::new().with_gmail_mails(2);
    fakes.vault.folder(VAULT);
    fakes.vault.put(PLAN, "# Viewing plan\n\nBring the papers.\n", "2026-09-20T10:00:00Z");
    fakes.model.proposal(Ok(MailProposal::new(ProposedAct::Inform, "News.")));
    fakes.model.proposal(Ok(MailProposal::new(ProposedAct::Inform, "More news.")));
    let services = services_over(&fakes).await;
    services.harness.save(&[("mail_inbox_run.max_mails".into(), "1".into())]).await.unwrap();
    let first = run(&services).await;
    let taken = first.rows[0].mail_id.clone();
    let (note, text) = proposed(&services).await;
    if task {
        let task = ProposedTask { act: ProposedAct::Task, title: "Call Anna".into(), due: None };
        services.mail_run_acts.apply(&taken, &[task]).await.unwrap();
    }
    services.mail_informs.inform(&taken, &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    if let Some(act) = act {
        services.mail_acts.act(&taken, act, Some(ApprovalChoice::Once)).await.unwrap();
    }
    let second = run(&services).await;
    assert_eq!(second.run.id, 2, "the second run took the other mail");
    second.rows.iter().map(|r| r.mail_id.clone()).filter(|id| *id == taken).collect()
}

#[tokio::test]
async fn only_an_applied_row_with_an_inform_and_no_task_stays_after_a_later_run() {
    assert_eq!(informed_then_a_later_run(None, false).await.len(), 1, "applied, Inform only: stays");
    assert!(informed_then_a_later_run(Some(MailAct::Archive), false).await.is_empty(), "archived: leaves");
    assert!(informed_then_a_later_run(None, true).await.is_empty(), "with a Task: leaves");
}

#[tokio::test]
async fn a_row_with_an_inform_stays_when_the_user_archives_its_mail_in_gmail_and_undo_all_still_works() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    fakes.gmail.as_ref().unwrap().call("archive_message", r#"{"message_id":"m1"}"#).await.unwrap();

    let kept = row(&services).await;

    assert_eq!((kept.mail_id.as_str(), kept.applied), ("m1", vec![ProposedAct::Inform]));
    services.mail_informs.undo("m1", Some(ApprovalChoice::Once)).await.unwrap();
    assert_eq!(fakes.vault.get(PLAN).as_deref(), Some("# Viewing plan\n\nBring the papers.\n"));
}

#[tokio::test]
async fn erase_everything_does_not_cut_the_users_own_line_that_holds_the_inform_text() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let once = Some(ApprovalChoice::Once);
    services.mail_informs.inform("m1", "Journal/Viewings", "Call Anna", once).await.unwrap();
    let mine = "Remember to Call Anna about the lease.\n";
    fakes.vault.put("Journal/Viewings.md", mine, "2026-09-26T10:00:00Z");

    erase_with_vault_notes(&services).await;

    assert_eq!(fakes.vault.get("Journal/Viewings.md").as_deref(), Some(mine), "the user's line stays whole");
}

#[tokio::test]
async fn undo_does_not_cut_the_users_own_line_that_ends_with_the_inform_text() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let once = Some(ApprovalChoice::Once);
    services.mail_informs.inform("m1", "Journal/Viewings", "Call Anna", once).await.unwrap();
    let mine = "Remember to Call Anna\n";
    fakes.vault.put("Journal/Viewings.md", mine, "2026-09-26T10:00:00Z");

    let undone = services.mail_informs.undo("m1", once).await.unwrap();

    assert!(matches!(undone, MailActOutcome::TextStays(_)), "{undone:?}");
    assert_eq!(fakes.vault.get("Journal/Viewings.md").as_deref(), Some(mine), "the user's line stays whole");
}

#[tokio::test]
async fn erase_everything_leaves_a_note_alone_when_inform_only_added_to_it() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let (note, text) = proposed(&services).await;
    services.mail_informs.inform("m1", &note, &text, Some(ApprovalChoice::Once)).await.unwrap();
    let with_text = fakes.vault.get(PLAN).unwrap();
    assert!(with_text.contains(&text));

    let erased = erase_with_vault_notes(&services).await;

    assert_eq!((erased.erased, erased.kept), (0, 0));
    assert_eq!(fakes.vault.get(PLAN), Some(with_text), "the user's note keeps the text Inform added");
}

/// The note Inform made holds "Call Anna"; the user then rewrote it to `mine`. What Erase Everything leaves of it.
async fn after_erase_of_a_note_the_user_wrote_in(mine: &str) -> Option<String> {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let once = Some(ApprovalChoice::Once);
    services.mail_informs.inform("m1", "Journal/Viewings", "Call Anna", once).await.unwrap();
    fakes.vault.put("Journal/Viewings.md", mine, "2026-09-26T10:00:00Z");
    erase_with_vault_notes(&services).await;
    fakes.vault.get("Journal/Viewings.md")
}

#[tokio::test]
async fn erase_everything_keeps_the_users_lines_apart_when_it_takes_the_inform_line_out() {
    let between = after_erase_of_a_note_the_user_wrote_in("Line A\nCall Anna\nLine B\n").await;
    let first = after_erase_of_a_note_the_user_wrote_in("Call Anna\nLine B\n").await;
    let last = after_erase_of_a_note_the_user_wrote_in("Line A\nCall Anna").await;
    let blank_before = after_erase_of_a_note_the_user_wrote_in("Line A\n\nCall Anna\nLine B\n").await;

    assert_eq!(between.as_deref(), Some("Line A\nLine B\n"));
    assert_eq!(first.as_deref(), Some("Line B\n"));
    assert_eq!(last.as_deref(), Some("Line A\n"));
    assert_eq!(blank_before.as_deref(), Some("Line A\nLine B\n"));
}

#[tokio::test]
async fn undo_does_not_join_the_users_next_line_to_the_line_before_the_text() {
    let fakes = fakes();
    fakes.vault.put(PLAN, "# Plan", "2026-09-20T10:00:00Z");
    let services = services_over(&fakes).await;
    run(&services).await;
    let once = Some(ApprovalChoice::Once);
    services.mail_informs.inform("m1", PLAN, "Call Anna", once).await.unwrap();
    assert_eq!(fakes.vault.get(PLAN).as_deref(), Some("# Plan\n\nCall Anna\n"));
    fakes.vault.put(PLAN, "# Plan\n\nCall Anna\nNext step", "2026-09-26T10:00:00Z");

    let undone = services.mail_informs.undo("m1", once).await.unwrap();

    assert!(matches!(undone, MailActOutcome::Done(_)), "{undone:?}");
    assert_eq!(fakes.vault.get(PLAN).as_deref(), Some("# Plan\nNext step"));
}

#[tokio::test]
async fn erase_everything_also_deletes_the_trash_copy_undo_all_made_of_a_note_inform_made() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let once = Some(ApprovalChoice::Once);
    services.mail_informs.inform("m1", "Journal/Viewings", "Call Anna", once).await.unwrap();
    services.mail_informs.undo("m1", once).await.unwrap();
    assert_eq!(fakes.vault.get(".trash/Viewings.md").as_deref(), Some("Call Anna\n"), "Undo moved it");

    let erased = erase_with_vault_notes(&services).await;

    assert_eq!(fakes.vault.get(".trash/Viewings.md"), None, "no mail text stays in the Vault");
    assert_eq!(erased.erased, 1);
}

/// A Disclosure of a call the model made in a Session, approved by the user, with arguments that carry the fields
/// Inform's own Disclosures have.
fn a_model_disclosure(
    fakes: &Fakes,
    tool: &str,
    destination: Option<&str>,
    text: &str,
    does: &str,
    note: &str,
) {
    DisclosureStore::save(
        &*fakes.store,
        &Disclosure {
            id: pa_domain::model::DisclosureId::mint(),
            session_id: Some(pa_domain::model::SessionId::mint()),
            reply_id: None,
            connector: "vault".into(),
            tool: tool.into(),
            arguments: serde_json::json!({ "path": note, "does": does, "note": note, "text": text })
                .to_string(),
            destination: destination.map(String::from),
            approval_id: pa_domain::model::ApprovalId::mint(),
            choice: ApprovalChoice::Once,
            disclosed_at: "2026-09-24T10:00:00Z".parse().unwrap(),
        },
    )
    .unwrap();
}

#[tokio::test]
async fn erase_everything_ignores_a_model_disclosure_that_carries_the_fields_of_an_inform() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    fakes.vault.put("Diary.md", "Secret diary.\n", "2026-09-20T10:00:00Z");
    fakes.vault.put(".trash/Old.md", "Old.\n", "2026-09-20T10:00:00Z");
    a_model_disclosure(&fakes, "edit", None, "Secret diary.", "Makes the note with the text", "Diary.md");
    a_model_disclosure(&fakes, "edit", None, "Secret", "Adds the text to the end of the note", "Diary.md");
    a_model_disclosure(&fakes, "trash", Some(".trash/Old.md"), "Old.", "Moves the note to .trash", "Old.md");

    let erased = erase_with_vault_notes(&services).await;

    assert_eq!((erased.erased, erased.kept), (0, 0));
    assert_eq!(fakes.vault.get("Diary.md").as_deref(), Some("Secret diary.\n"), "neither deleted nor cut");
    assert_eq!(fakes.vault.get(".trash/Old.md").as_deref(), Some("Old.\n"), "a note the model trashed stays");
}

#[tokio::test]
async fn erase_everything_skips_a_made_entry_that_has_no_destination() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    fakes.vault.put("Diary.md", "Secret diary.\n", "2026-09-20T10:00:00Z");
    DisclosureStore::save(
        &*fakes.store,
        &Disclosure {
            id: pa_domain::model::DisclosureId::mint(),
            session_id: None,
            reply_id: None,
            connector: "vault".into(),
            tool: "write".into(),
            arguments: serde_json::json!({ "path": "Diary.md", "does": "Makes the note with the text", "note": "Diary.md", "text": "Secret diary." })
                .to_string(),
            destination: None,
            approval_id: pa_domain::model::ApprovalId::mint(),
            choice: ApprovalChoice::Once,
            disclosed_at: "2026-09-24T10:00:00Z".parse().unwrap(),
        },
    )
    .unwrap();

    let erased = erase_with_vault_notes(&services).await;

    assert_eq!((erased.erased, erased.kept), (0, 0));
    assert_eq!(
        fakes.vault.get("Diary.md").as_deref(),
        Some("Secret diary.\n"),
        "no destination, no deletion"
    );
}

#[tokio::test]
async fn erase_everything_keeps_and_counts_a_trash_copy_the_user_changed() {
    let fakes = fakes();
    let services = services_over(&fakes).await;
    run(&services).await;
    let once = Some(ApprovalChoice::Once);
    services.mail_informs.inform("m1", "Journal/Viewings", "Call Anna", once).await.unwrap();
    services.mail_informs.undo("m1", once).await.unwrap();
    fakes.vault.put(".trash/Viewings.md", "Call Anna\nMy own addition.\n", "2026-09-26T10:00:00Z");

    let erased = erase_with_vault_notes(&services).await;

    assert_eq!((erased.erased, erased.kept), (0, 1));
    assert_eq!(fakes.vault.get(".trash/Viewings.md").as_deref(), Some("Call Anna\nMy own addition.\n"));
}
