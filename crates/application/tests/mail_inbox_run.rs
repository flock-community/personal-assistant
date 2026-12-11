//! ADR 0074: a Mail Inbox Run takes the oldest inbox mails no run took, up to the number of open rows the report may
//! hold, gives each its verdict, summary and Proposal, and writes one summary of the batch. It changes nothing.
//!
//! The fake mailbox lists `m1` as the newest mail, so the oldest mail is the one with the highest number.

use std::sync::Arc;

use chrono::Utc;
use pa_application::port::inbound::{
    Approvals as _, HarnessSave, HarnessSettings as _, InboxReport, MailAct, MailActs as _, MailAssist as _,
    MailInboxRuns as _, RunRefusal, SendMessages, Sessions as _,
};
use pa_application::port::outbound::{
    Connector as _, DisclosureStore, MailAssistStore, MailInboxRunStore, ModelError,
};
use pa_application::service::Services;
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_domain::connector::{ApprovalChoice, ApprovalOrigin, StandingApproval};
use pa_domain::context::TokenCounter;
use pa_domain::mail::{
    InboxRowClosed, InboxRowState, MailAssistKind, MailFailureCause, MailRunOutcome, ProposedAct,
    VerdictReply,
};
use pa_domain::model::{ApprovalId, MessageId, SessionId, UserMessage};

const BODY: &str = "See you at 14:00";

fn estimate(text: &str) -> usize {
    (text.encode_utf16().count() * 2).div_ceil(7)
}

async fn services_with(fakes: &Fakes, pairs: &[(&str, &str)]) -> Services {
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let services = Services::new(fakes.ports(), Settings::default(), tokens).expect("valid Connectors");
    let mut values: Vec<(String, String)> =
        vec![("mail_inbox_run.enabled".into(), "true".into()), ("mail_assist.enabled".into(), "true".into())];
    values.extend(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    assert!(matches!(services.harness.save(&values).await.unwrap(), HarnessSave::Saved(_)));
    services
}

/// Starts a run and waits for it to end: Run now answers at once and the run goes on in the background.
async fn run(services: &Services) {
    services.mail_inbox_runs.run_now().await.unwrap().expect("the run started");
    wait(services).await;
}

async fn wait(services: &Services) {
    while services.mail_inbox_runs.running() {
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
}

async fn report(services: &Services) -> InboxReport {
    services.mail_inbox_runs.report().await.unwrap().expect("a report")
}

fn row_ids(report: &InboxReport) -> Vec<&str> {
    report.rows.iter().map(|row| row.mail_id.as_str()).collect()
}

fn taken_ids(fakes: &Fakes) -> Vec<String> {
    fakes.store.mails().unwrap().into_iter().map(|m| m.mail_id).collect()
}

fn verdict(spam_or_phishing: bool, assistant_instructions: bool) -> Result<VerdictReply, ModelError> {
    Ok(VerdictReply { spam_or_phishing, assistant_instructions, reason: "scripted".into() })
}

fn gmail_calls(fakes: &Fakes, tool: &str) -> usize {
    fakes.gmail.as_ref().unwrap().calls().iter().filter(|(called, _)| called == tool).count()
}

#[tokio::test]
async fn the_batch_is_the_oldest_mails_up_to_the_maximum_and_a_later_run_never_takes_them_again() {
    let fakes = Fakes::new().with_gmail_mails(5);
    let services = services_with(&fakes, &[("mail_inbox_run.max_mails", "3")]).await;

    run(&services).await;

    let first = report(&services).await;
    assert_eq!(row_ids(&first), ["m5", "m4", "m3"]);
    assert_eq!(first.run.outcome, Some(MailRunOutcome::Done));
    assert_eq!(first.open, 3);
    // The rows are full: a second run takes nothing and writes no run row.
    let model_calls = fakes.model.mail_prompts.lock().unwrap().len();
    run(&services).await;
    assert_eq!(fakes.store.runs().unwrap().len(), 1);
    assert_eq!(fakes.model.mail_prompts.lock().unwrap().len(), model_calls);

    services.mail_inbox_runs.close("m5", InboxRowClosed::Skipped).await.unwrap();
    services.mail_inbox_runs.close("m4", InboxRowClosed::Kept).await.unwrap();
    run(&services).await;

    let second = report(&services).await;
    assert_eq!(second.run.id, 2);
    let of_second: Vec<&str> =
        second.rows.iter().filter(|r| r.run_id == 2).map(|r| r.mail_id.as_str()).collect();
    assert_eq!(of_second, ["m2", "m1"]);
    // The closed rows of the first run are not listed again; its open row is.
    assert_eq!(row_ids(&second), ["m3", "m2", "m1"]);
    assert_eq!(taken_ids(&fakes).len(), 5);
}

#[tokio::test]
async fn a_run_tops_the_report_up_to_the_maximum() {
    let fakes = Fakes::new().with_gmail_mails(30);
    let services = services_with(&fakes, &[("mail_inbox_run.max_mails", "5")]).await;
    run(&services).await;
    services.harness.save(&[("mail_inbox_run.max_mails".into(), "20".into())]).await.unwrap();

    run(&services).await;

    let report = report(&services).await;
    assert_eq!(report.run.id, 2);
    assert_eq!(report.rows.iter().filter(|r| r.run_id == 2).count(), 15);
    assert_eq!(report.open, 20);
    assert_eq!(taken_ids(&fakes).len(), 20);
}

#[tokio::test]
async fn a_mail_that_left_the_inbox_makes_room_for_another() {
    let fakes = Fakes::new().with_gmail_mails(4);
    let services = services_with(&fakes, &[("mail_inbox_run.max_mails", "2")]).await;
    run(&services).await;
    assert_eq!(row_ids(&report(&services).await), ["m4", "m3"]);
    fakes.gmail.as_ref().unwrap().call("archive_message", r#"{"message_id":"m4"}"#).await.unwrap();

    run(&services).await;

    let report = report(&services).await;
    assert_eq!(row_ids(&report), ["m3", "m2"]);
}

#[tokio::test]
async fn an_instructing_mail_gets_no_proposal_and_its_text_reaches_no_later_prompt() {
    let fakes = Fakes::new().with_gmail_mails(3);
    fakes.model.verdict(verdict(false, true));
    fakes.model.mail_summary(Ok("Summary of the second."));
    fakes.model.mail_summary(Ok("Summary of the third."));
    fakes.model.mail_summary(Ok("The batch."));
    let services = services_with(&fakes, &[]).await;

    run(&services).await;

    let report = report(&services).await;
    assert_eq!(row_ids(&report), ["m3", "m2", "m1"]);
    assert_eq!(report.rows[0].state, InboxRowState::Instructing);
    assert!(report.rows[0].proposals.is_empty());
    assert_eq!(report.rows[1].state, InboxRowState::Proposed);
    assert!(fakes.store.find("m3", MailAssistKind::Triage).unwrap().is_none());
    assert!(fakes.store.find("m3", MailAssistKind::Summary).unwrap().is_none());
    // One verdict for the instructing mail; a verdict, a Proposal and a summary for each of the others; the batch.
    let prompts = fakes.model.mail_prompts.lock().unwrap();
    assert_eq!(prompts.len(), 1 + 3 + 3 + 1);
    let batch = prompts.last().unwrap();
    assert!(batch.mail.contains("1. Summary of the second.\n2. Summary of the third."));
    assert!(!batch.mail.contains(BODY));
    assert_eq!(report.run.summary.as_deref(), Some("The batch."));
}

#[tokio::test]
async fn a_model_that_does_not_answer_ends_the_run_as_failed_and_leaves_every_mail_untaken() {
    let fakes = Fakes::new().with_gmail_mails(2);
    fakes.model.verdict(Err(ModelError::Failed("down".into())));
    let services = services_with(&fakes, &[]).await;

    run(&services).await;

    assert_eq!(fakes.store.runs().unwrap()[0].outcome, Some(MailRunOutcome::Failed));
    assert!(taken_ids(&fakes).is_empty());
    // The next run, with the model back, takes them.
    run(&services).await;
    assert_eq!(row_ids(&report(&services).await), ["m2", "m1"]);
}

/// Services over the same fakes with a window that leaves no room for the mail: it cannot be sent to the model.
fn without_room(fakes: &Fakes) -> Services {
    let mut settings = Settings::default();
    settings.budget.window = 1024;
    settings.budget.reply = 1000;
    settings.mail_inbox_run.enabled = true;
    settings.mail_assist.enabled = true;
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    Services::new(fakes.ports(), settings, tokens).expect("valid Connectors")
}

#[tokio::test]
async fn a_mail_too_long_for_the_model_has_no_verdict_and_the_report_says_why() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let services = without_room(&fakes);

    run(&services).await;

    let report = report(&services).await;
    assert_eq!(report.rows[0].state, InboxRowState::NoVerdict);
    assert_eq!(report.rows[0].failure, Some(MailFailureCause::NoRoom));
    assert!(report.rows[0].proposals.is_empty());
    assert!(fakes.store.find("m1", MailAssistKind::Triage).unwrap().is_none());
}

#[tokio::test]
async fn a_proposal_that_cannot_be_made_is_its_own_state_and_never_shows_a_summary_failure() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let services = services_with(&fakes, &[]).await;
    services.mail_assist.verdict("m1").await.unwrap();
    // An old failure of the summary must not be shown for the Proposal.
    fakes
        .store
        .note_failure(
            "m1",
            MailAssistKind::Summary,
            MailFailureCause::Model,
            false,
            "2026-09-24T09:00:00Z".parse().unwrap(),
        )
        .unwrap();
    let services = without_room(&fakes);

    run(&services).await;

    let report = report(&services).await;
    assert_eq!(report.rows[0].state, InboxRowState::NoProposal);
    assert_eq!(report.rows[0].failure, None);
    assert!(report.rows[0].proposals.is_empty());
}

#[tokio::test]
async fn a_mail_without_a_verdict_is_checked_first_and_a_stored_verdict_is_not_asked_again() {
    let fakes = Fakes::new().with_gmail_mails(2);
    let services = services_with(&fakes, &[]).await;
    services.mail_assist.verdict("m1").await.unwrap();

    run(&services).await;

    assert!(fakes.store.find("m2", MailAssistKind::Verdict).unwrap().is_some());
    // m1 was checked before the run: the model is asked for 1 verdict, then for m2 a verdict, a Proposal and a
    // summary, for m1 a Proposal and a summary, and once for the batch.
    assert_eq!(fakes.model.mail_prompts.lock().unwrap().len(), 1 + 3 + 2 + 1);
}

#[tokio::test]
async fn a_spam_mail_gets_archive_without_a_reason_and_no_other_model_call() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.verdict(verdict(true, false));
    let services = services_with(&fakes, &[]).await;

    run(&services).await;

    let report = report(&services).await;
    let proposal = report.rows[0].proposals[0].clone();
    assert_eq!((proposal.act, proposal.reason.as_str()), (ProposedAct::Archive, ""));
    assert!(report.rows[0].spam);
    assert_eq!(fakes.model.mail_prompts.lock().unwrap().len(), 1);
    assert!(report.run.summary.is_none());
    assert!(fakes.store.find("m1", MailAssistKind::Triage).unwrap().is_none());
}

#[tokio::test]
async fn a_proposal_to_reply_is_shown_as_keep_with_the_models_reason() {
    let fakes = Fakes::new().with_gmail_mails(2);
    fakes.model.proposal(Ok(pa_domain::mail::MailProposal::new(ProposedAct::Reply, "Anna asks.")));
    fakes.model.proposal(Ok(pa_domain::mail::MailProposal::new(ProposedAct::Archive, "Old.")));
    let services = services_with(&fakes, &[]).await;

    run(&services).await;

    let report = report(&services).await;
    let acts: Vec<(ProposedAct, &str)> = report
        .rows
        .iter()
        .map(|r| {
            let p = &r.proposals[0];
            (p.act, p.reason.as_str())
        })
        .collect();
    assert_eq!(acts, [(ProposedAct::Keep, "Anna asks."), (ProposedAct::Archive, "Old.")]);
    assert!(report.rows.iter().all(|r| !r.spam));
}

#[tokio::test]
async fn the_run_sends_no_outward_act_and_writes_no_disclosure() {
    let fakes = Fakes::new().with_gmail_mails(3);
    fakes.model.verdict(verdict(true, false));
    let services = services_with(&fakes, &[]).await;

    run(&services).await;

    assert_eq!(gmail_calls(&fakes, "archive_message") + gmail_calls(&fakes, "unarchive_message"), 0);
    assert!(DisclosureStore::all(&*fakes.store).unwrap().is_empty());
}

async fn send(services: &Services, text: &str) -> SessionId {
    let message = UserMessage::new(MessageId::mint(), "2026-11-01T08:00:00Z".parse().unwrap(), text);
    let outcome = services
        .sessions
        .send(SendMessages {
            attached: Default::default(),
            session_id: None,
            client_group_ref: None,
            messages: vec![message],
        })
        .await
        .unwrap();
    match outcome {
        pa_application::port::inbound::SendOutcome::Accepted { session_id, .. } => session_id,
        other => panic!("not accepted: {other:?}"),
    }
}

#[tokio::test]
async fn a_turn_that_starts_stops_the_run_and_the_next_run_takes_the_mails_it_did_not_finish() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let services = Arc::new(services_with(&fakes, &[]).await);
    let summary = fakes.model.hold_next_mail_summary();
    services.mail_inbox_runs.run_now().await.unwrap().expect("the run started");
    summary.started.notified().await;
    let turn = fakes.model.hold_next_turn();

    let session = send(&services, "hi").await;
    turn.started.notified().await;
    wait(&services).await;

    // The run took no mail, so it leaves no report.
    let stopped = fakes.store.runs().unwrap();
    assert_eq!((stopped[0].outcome, stopped[0].summary.as_deref()), (Some(MailRunOutcome::Stopped), None));
    assert!(services.mail_inbox_runs.report().await.unwrap().is_none());
    // A run during a turn does not start.
    assert_eq!(services.mail_inbox_runs.run_now().await.unwrap(), Err(RunRefusal::Turn));
    turn.released.notify_one();
    services.replies.idle(&session).await;

    run(&services).await;

    let done = report(&services).await;
    assert_eq!((done.run.id, done.run.outcome), (2, Some(MailRunOutcome::Done)));
    assert_eq!(row_ids(&done), ["m3", "m2", "m1"]);
}

#[tokio::test]
async fn a_second_run_while_one_is_going_is_refused_and_nothing_is_queued() {
    let fakes = Fakes::new().with_gmail_mails(2);
    let services = Arc::new(services_with(&fakes, &[]).await);
    let summary = fakes.model.hold_next_mail_summary();
    services.mail_inbox_runs.run_now().await.unwrap().expect("the first run started");
    summary.started.notified().await;

    assert!(services.mail_inbox_runs.running());
    assert_eq!(services.mail_inbox_runs.run_now().await.unwrap(), Err(RunRefusal::Running));

    summary.released.notify_one();
    wait(&services).await;
    assert_eq!(fakes.store.runs().unwrap().len(), 1);
}

#[tokio::test]
async fn a_run_is_refused_while_the_feature_is_off_or_gmail_is_not_connected() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let off = Services::new(fakes.ports(), Settings::default(), tokens.clone()).unwrap();
    assert_eq!(off.mail_inbox_runs.run_now().await.unwrap(), Err(RunRefusal::Off));

    let none = Fakes::new();
    let unconnected = services_with(&none, &[]).await;
    assert_eq!(unconnected.mail_inbox_runs.run_now().await.unwrap(), Err(RunRefusal::Mailbox));
    assert!(fakes.store.runs().unwrap().is_empty());
}

#[tokio::test]
async fn close_marks_the_row_as_kept_or_skipped_sends_nothing_to_gmail_and_the_mail_is_not_taken_again() {
    let fakes = Fakes::new().with_gmail_mails(2);
    let services = services_with(&fakes, &[("mail_inbox_run.max_mails", "1")]).await;
    run(&services).await;
    assert_eq!(row_ids(&report(&services).await), ["m2"]);

    assert!(services.mail_inbox_runs.close("m2", InboxRowClosed::Kept).await.unwrap());
    assert!(!services.mail_inbox_runs.close("m9", InboxRowClosed::Skipped).await.unwrap());

    let closed = report(&services).await;
    assert_eq!((closed.rows[0].closed_as, closed.open), (Some(InboxRowClosed::Kept), 0));
    assert_eq!(gmail_calls(&fakes, "archive_message"), 0);
    run(&services).await;
    assert_eq!(row_ids(&report(&services).await), ["m1"]);
}

#[tokio::test]
async fn the_report_keeps_a_mail_archived_from_it_with_undo_and_drops_one_archived_elsewhere() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let services = services_with(&fakes, &[]).await;
    run(&services).await;
    fakes.gmail.as_ref().unwrap().call("archive_message", r#"{"message_id":"m3"}"#).await.unwrap();

    services.mail_acts.act("m2", MailAct::Archive, Some(ApprovalChoice::Once)).await.unwrap();

    let archived = report(&services).await;
    assert_eq!(row_ids(&archived), ["m2", "m1"]);
    assert_eq!((archived.rows[0].closed_as, archived.open), (Some(InboxRowClosed::Archived), 1));
    services.mail_acts.act("m2", MailAct::Unarchive, Some(ApprovalChoice::Once)).await.unwrap();
    let undone = report(&services).await;
    assert_eq!((undone.rows[0].closed_as, undone.open), (None, 2));
}

#[tokio::test]
async fn with_more_inbox_mail_than_the_listing_reaches_the_oldest_of_the_newest_200_is_taken_and_the_report_says_so()
 {
    let fakes = Fakes::new().with_gmail_mails(210);
    let services = services_with(&fakes, &[("mail_inbox_run.max_mails", "2")]).await;

    run(&services).await;

    let report = report(&services).await;
    assert_eq!(row_ids(&report), ["m200", "m199"]);
    assert!(report.run.older_not_read);
}

#[tokio::test]
async fn a_summary_that_fails_leaves_the_run_failed_with_its_rows_kept() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.mail_summary(Ok("Of the mail."));
    fakes.model.mail_summary(Err(ModelError::Failed("down".into())));
    let services = services_with(&fakes, &[]).await;

    run(&services).await;

    let report = report(&services).await;
    assert_eq!((report.run.outcome, report.run.summary.as_deref()), (Some(MailRunOutcome::Failed), None));
    assert_eq!(row_ids(&report), ["m1"]);
}

#[tokio::test]
async fn open_rows_outside_the_listing_still_count_so_the_report_never_grows_past_the_maximum() {
    let fakes = Fakes::new().with_gmail_mails(210);
    let services = services_with(&fakes, &[("mail_inbox_run.max_mails", "2")]).await;
    run(&services).await;
    assert_eq!(row_ids(&report(&services).await), ["m200", "m199"]);
    // Two new mails push the two taken ones out of the newest 200, though both are still in the inbox.
    fakes.gmail.as_ref().unwrap().arrive(2);

    run(&services).await;

    assert_eq!(report(&services).await.open, 2);
    assert_eq!(fakes.store.runs().unwrap().len(), 1);
    assert_eq!(taken_ids(&fakes).len(), 2);
}

#[tokio::test]
async fn a_row_closed_since_the_latest_run_started_stays_with_its_undo_and_an_older_closed_one_goes() {
    let fakes = Fakes::new().with_gmail_mails(4);
    let services = services_with(&fakes, &[("mail_inbox_run.max_mails", "2")]).await;
    run(&services).await;
    services.mail_inbox_runs.close("m4", InboxRowClosed::Skipped).await.unwrap();
    run(&services).await;
    assert_eq!(report(&services).await.run.id, 2);

    services.mail_acts.act("m3", MailAct::Archive, Some(ApprovalChoice::Once)).await.unwrap();

    let shown = report(&services).await;
    assert_eq!(row_ids(&shown), ["m3", "m2"]);
    assert_eq!(shown.rows[0].closed_as, Some(InboxRowClosed::Archived));
    services.mail_acts.act("m3", MailAct::Unarchive, Some(ApprovalChoice::Once)).await.unwrap();
    assert_eq!(report(&services).await.rows[0].closed_as, None);
}

#[tokio::test]
async fn keep_or_skip_never_overwrites_an_archived_row() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let services = services_with(&fakes, &[]).await;
    run(&services).await;
    services.mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Once)).await.unwrap();

    assert!(services.mail_inbox_runs.close("m1", InboxRowClosed::Kept).await.unwrap());

    assert_eq!(report(&services).await.rows[0].closed_as, Some(InboxRowClosed::Archived));
}

#[tokio::test]
async fn a_run_that_ends_with_no_mail_does_not_hide_the_previous_report() {
    let fakes = Fakes::new().with_gmail_mails(4);
    let services = services_with(&fakes, &[("mail_inbox_run.max_mails", "3")]).await;
    run(&services).await;
    services.mail_inbox_runs.close("m4", InboxRowClosed::Skipped).await.unwrap();
    fakes.gmail.as_ref().unwrap().delete("m1");

    run(&services).await;

    assert_eq!(fakes.store.runs().unwrap().len(), 2);
    let shown = report(&services).await;
    assert_eq!(shown.run.id, 1);
    assert_eq!(shown.run.summary.as_deref(), Some("Mail summary."));
    assert_eq!(row_ids(&shown), ["m4", "m3", "m2"]);
}

#[tokio::test]
async fn the_verdict_and_proposal_of_a_mail_in_an_open_row_outlive_the_sweep_until_the_row_closes() {
    let fakes = Fakes::new().with_gmail_mails(2);
    let services = services_with(&fakes, &[("mail_inbox_run.max_mails", "1")]).await;
    run(&services).await;
    services.mail_assist.verdict("m1").await.unwrap();
    services.mail_assist.propose("m1").await.unwrap();
    let later = "2030-01-01T00:00:00Z".parse().unwrap();

    // m2 is in the open row; m1 is in none.
    for kind in [MailAssistKind::Verdict, MailAssistKind::Triage] {
        assert_eq!(fakes.store.delete_older_than(kind, later).unwrap(), 1);
        assert!(fakes.store.find("m2", kind).unwrap().is_some());
        assert!(fakes.store.find("m1", kind).unwrap().is_none());
    }
    assert_eq!(fakes.store.delete_oldest_over(MailAssistKind::Verdict, 0).unwrap(), 0);

    services.mail_inbox_runs.close("m2", InboxRowClosed::Skipped).await.unwrap();
    assert_eq!(fakes.store.delete_older_than(MailAssistKind::Verdict, later).unwrap(), 1);
}

fn scheduled_services(fakes: &Fakes, hours: Vec<u32>, max_mails: u32) -> Services {
    let mut settings = Settings::default();
    settings.mail_inbox_run.enabled = true;
    settings.mail_inbox_run.hours = hours;
    settings.mail_inbox_run.max_mails = max_mails;
    settings.mail_assist.enabled = true;
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    Services::new(fakes.ports(), settings, tokens).expect("valid Connectors")
}

// The fake clock starts at 10:00 UTC, 13:00 in the default zone Europe/Athens.
#[tokio::test]
async fn several_set_hours_missed_start_one_run_and_the_next_wake_starts_none() {
    let fakes = Fakes::new().with_gmail_mails(6);
    let services = scheduled_services(&fakes, vec![1, 2, 3, 9], 2);

    services.mail_inbox_runs.wake().await;
    services.mail_inbox_runs.wake().await;

    let runs = fakes.store.runs().unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].origin, pa_domain::mail::InboxRunOrigin::Schedule);
    assert_eq!(report(&services).await.open, 2);
}

#[tokio::test]
async fn a_set_hour_still_to_come_today_is_covered_by_yesterdays_and_the_feature_off_starts_nothing() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let services = scheduled_services(&fakes, vec![23], 2);
    services.mail_inbox_runs.wake().await;
    // 23:00 yesterday has passed and no scheduled run started since.
    assert_eq!(fakes.store.runs().unwrap().len(), 1);

    let off = Fakes::new().with_gmail_mails(3);
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let services = Services::new(off.ports(), Settings::default(), tokens).unwrap();
    services.mail_inbox_runs.wake().await;
    assert!(off.store.runs().unwrap().is_empty());
}

#[tokio::test]
async fn a_scheduled_run_that_finds_nothing_to_take_leaves_no_row_and_is_not_tried_again_the_same_hour() {
    let fakes = Fakes::new().with_gmail_mails(2);
    let services = scheduled_services(&fakes, vec![9], 1);
    // A user run fills the report, so a scheduled run has nothing to take.
    run(&services).await;
    let searches = |fakes: &Fakes| gmail_calls(fakes, "search_messages");
    let before = searches(&fakes);

    services.mail_inbox_runs.wake().await;
    let after_first = searches(&fakes);
    services.mail_inbox_runs.wake().await;

    assert_eq!(fakes.store.runs().unwrap().len(), 1);
    assert!(after_first > before);
    assert_eq!(searches(&fakes), after_first);
}

#[tokio::test]
async fn a_wake_during_a_run_starts_nothing_and_queues_nothing() {
    let fakes = Fakes::new().with_gmail_mails(2);
    let services = scheduled_services(&fakes, vec![9], 20);
    let summary = fakes.model.hold_next_mail_summary();
    services.mail_inbox_runs.run_now().await.unwrap().expect("the run started");
    summary.started.notified().await;

    services.mail_inbox_runs.wake().await;

    summary.released.notify_one();
    wait(&services).await;
    assert_eq!(fakes.store.runs().unwrap().len(), 1);
}

/// 210 mails, 3 taken by a first run, and 3 new ones on top: the three taken mails (m198 to m200) are out of the
/// listing, still in the inbox.
async fn three_taken_outside_the_listing(fakes: &Fakes) -> Services {
    let services = services_with(fakes, &[("mail_inbox_run.max_mails", "3")]).await;
    run(&services).await;
    assert_eq!(row_ids(&report(&services).await), ["m200", "m199", "m198"]);
    fakes.gmail.as_ref().unwrap().arrive(3);
    services
}

#[tokio::test]
async fn an_open_row_whose_mail_cannot_be_read_does_not_refuse_the_run_and_counts_as_no_open_row() {
    let fakes = Fakes::new().with_gmail_mails(210);
    let services = three_taken_outside_the_listing(&fakes).await;
    fakes.gmail.as_ref().unwrap().delete("m200");

    // The run starts: only a failed inbox listing refuses one.
    run(&services).await;

    // m199 and m198 count as open, m200 does not: one more mail is taken, the oldest of the listing.
    assert_eq!(fakes.store.runs().unwrap().len(), 2);
    assert_eq!(taken_ids(&fakes).len(), 4);
    assert!(taken_ids(&fakes).contains(&"m197".to_string()));
}

#[tokio::test]
async fn a_run_closes_the_open_row_of_a_mail_that_left_the_inbox_elsewhere_as_gone() {
    let fakes = Fakes::new().with_gmail_mails(210);
    let services = three_taken_outside_the_listing(&fakes).await;
    fakes.gmail.as_ref().unwrap().call("archive_message", r#"{"message_id":"m200"}"#).await.unwrap();

    run(&services).await;

    let rows = fakes.store.mails().unwrap();
    let closed = |id: &str| rows.iter().find(|m| m.mail_id == id).unwrap().closed_as;
    assert_eq!((closed("m200"), closed("m199")), (Some(InboxRowClosed::Gone), None));
    // The mail stays taken, and its sweep exemption ended with the row.
    assert!(taken_ids(&fakes).contains(&"m200".to_string()));
    assert_eq!(report(&services).await.open, 3);
}

#[tokio::test]
async fn the_report_closes_the_open_row_of_a_mail_that_left_the_inbox_elsewhere_as_gone_and_leaves_it_out() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let services = services_with(&fakes, &[]).await;
    run(&services).await;
    fakes.gmail.as_ref().unwrap().call("archive_message", r#"{"message_id":"m2"}"#).await.unwrap();

    assert_eq!(row_ids(&report(&services).await), ["m3", "m1"]);

    let rows = fakes.store.mails().unwrap();
    assert_eq!(rows.iter().find(|m| m.mail_id == "m2").unwrap().closed_as, Some(InboxRowClosed::Gone));
    // Gone is not an act of the user: Keep and Skip can still not reopen it, and Undo does not touch it.
    let reads = gmail_calls(&fakes, "get_message");
    assert_eq!(row_ids(&report(&services).await), ["m3", "m1"]);
    assert_eq!(gmail_calls(&fakes, "get_message") - reads, 2, "the gone row is not read again");
}

#[tokio::test]
async fn a_report_read_while_a_run_goes_lists_its_rows_with_their_texts_from_memory_and_reads_no_mail() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let services = services_with(&fakes, &[("mail_inbox_run.max_mails", "2")]).await;
    run(&services).await;
    services.mail_inbox_runs.close("m3", InboxRowClosed::Skipped).await.unwrap();
    // A report on screen: its rows' sender and subject are held in memory for the run that follows.
    assert_eq!(row_ids(&report(&services).await), ["m3", "m2"]);
    let summary = fakes.model.hold_next_mail_summary();
    services.mail_inbox_runs.run_now().await.unwrap().expect("the run started");
    summary.started.notified().await;
    let reads = gmail_calls(&fakes, "get_message");

    let polled = report(&services).await;
    // Keep and Skip answer a report too: the rows stay on screen while the run goes.
    services.mail_inbox_runs.close("m2", InboxRowClosed::Kept).await.unwrap();
    let after_close = report(&services).await;

    assert_eq!(gmail_calls(&fakes, "get_message"), reads);
    assert!(polled.running);
    // The run has taken no mail yet, so the report still shows the previous run's rows.
    assert_eq!(row_ids(&polled), ["m3", "m2"]);
    let m2 = &polled.rows[1];
    assert_eq!((m2.from.as_str(), m2.subject.as_str()), ("Anna <anna@example.com>", "Viewing"));
    assert!(m2.found);
    assert_eq!(polled.open, 1);
    assert_eq!((row_ids(&after_close), after_close.open), (vec!["m3", "m2"], 0));
    summary.released.notify_one();
    wait(&services).await;
    assert_eq!(row_ids(&report(&services).await), ["m2", "m1"]);
}

#[tokio::test]
async fn a_row_with_no_text_in_memory_is_read_from_gmail_once_while_a_run_goes() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let first = services_with(&fakes, &[("mail_inbox_run.max_mails", "2")]).await;
    run(&first).await;
    // A restart: the new service has no texts in memory, and its first report is the one that reads them.
    let services = services_with(&fakes, &[("mail_inbox_run.max_mails", "3")]).await;
    let summary = fakes.model.hold_next_mail_summary();
    services.mail_inbox_runs.run_now().await.unwrap().expect("the run started");
    summary.started.notified().await;
    let reads = gmail_calls(&fakes, "get_message");

    let polled = report(&services).await;
    let after_first = gmail_calls(&fakes, "get_message");
    let again = report(&services).await;

    assert!(polled.running);
    assert_eq!(row_ids(&polled), ["m3", "m2"]);
    assert!(polled.rows.iter().all(|row| row.found && !row.subject.is_empty()));
    assert_eq!(after_first - reads, 2); // one read for each row missing from memory
    assert_eq!(gmail_calls(&fakes, "get_message"), after_first); // and none on the next poll
    assert_eq!(row_ids(&again), ["m3", "m2"]);
    summary.released.notify_one();
    wait(&services).await;
}

#[tokio::test]
async fn a_report_that_began_before_a_run_does_not_wipe_the_texts_the_run_took() {
    let fakes = Fakes::new().with_gmail_mails(3);
    run(&services_with(&fakes, &[("mail_inbox_run.max_mails", "1")]).await).await;
    let services = Arc::new(services_with(&fakes, &[("mail_inbox_run.max_mails", "3")]).await);
    // The first mail of the next batch is spam: it is taken without a model summary. The second waits at its summary.
    fakes.model.verdict(verdict(true, false));
    let slow = fakes.gmail.as_ref().unwrap().hold_next_get();
    let reading = tokio::spawn({
        let services = services.clone();
        async move { report(&services).await }
    });
    slow.started.notified().await;
    // The report is at its first mail read, and no run goes: a run starts now and takes its first mail.
    let summary = fakes.model.hold_next_mail_summary();
    services.mail_inbox_runs.run_now().await.unwrap().expect("the run started");
    summary.started.notified().await;
    slow.released.notify_one();
    reading.await.unwrap();
    let reads = gmail_calls(&fakes, "get_message");

    let polled = report(&services).await;

    assert!(polled.running);
    assert_eq!(polled.rows.len(), 2);
    assert!(polled.rows.iter().all(|row| row.found));
    assert_eq!(gmail_calls(&fakes, "get_message"), reads);
    summary.released.notify_one();
    wait(&services).await;
}

#[tokio::test]
async fn erase_everything_stops_a_run_that_goes_and_waits_for_it_before_it_erases() {
    use pa_application::port::inbound::{ERASE_EVERYTHING_CONFIRMATION, Erase as _};
    let fakes = Fakes::new().with_gmail_mails(3);
    let services = Arc::new(services_with(&fakes, &[]).await);
    let summary = fakes.model.hold_next_mail_summary();
    services.mail_inbox_runs.run_now().await.unwrap().expect("the run started");
    summary.started.notified().await;

    let erasing = tokio::spawn({
        let services = services.clone();
        async move { services.erase.erase_everything(ERASE_EVERYTHING_CONFIRMATION, false).await }
    });
    // The erase waits for the run, which is held at the model.
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;
    assert!(!erasing.is_finished());
    summary.released.notify_one();
    erasing.await.unwrap().unwrap();

    // The run took the mail in hand, saw the stop, and wrote nothing after the erase.
    assert!(!services.mail_inbox_runs.running());
    assert!(fakes.store.runs().unwrap().is_empty());
    assert!(fakes.store.mails().unwrap().is_empty());
    // A run can start again afterwards.
    run(&services).await;
    assert_eq!(fakes.store.runs().unwrap().len(), 1);
}

#[tokio::test]
async fn a_stop_during_the_last_mail_ends_the_run_as_stopped_without_the_batch_summary_call() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let services = Arc::new(services_with(&fakes, &[]).await);
    let summary = fakes.model.hold_next_mail_summary();
    services.mail_inbox_runs.run_now().await.unwrap().expect("the run started");
    summary.started.notified().await;
    let calls = fakes.model.mail_prompts.lock().unwrap().len();
    let holding = tokio::spawn({
        let services = services.clone();
        async move { services.mail_inbox_runs.hold().await }
    });
    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    summary.released.notify_one();
    let _hold = holding.await.unwrap();

    let runs = fakes.store.runs().unwrap();
    assert_eq!((runs[0].outcome, runs[0].summary.as_deref()), (Some(MailRunOutcome::Stopped), None));
    assert_eq!(fakes.store.mails().unwrap().len(), 1);
    assert_eq!(fakes.model.mail_prompts.lock().unwrap().len(), calls);
}

#[tokio::test]
async fn only_the_summaries_of_the_newest_thirty_runs_are_kept_and_every_mail_stays_taken() {
    let fakes = Fakes::new().with_gmail_mails(32);
    let services = services_with(&fakes, &[("mail_inbox_run.max_mails", "1")]).await;
    for n in 1..=31 {
        run(&services).await;
        let id = format!("m{}", 33 - n);
        services.mail_inbox_runs.close(&id, InboxRowClosed::Skipped).await.unwrap();
    }

    let runs = fakes.store.runs().unwrap();
    assert_eq!(runs.len(), 31);
    assert_eq!(runs[0].summary, None);
    assert!(runs[1..].iter().all(|r| r.summary.is_some()));
    assert_eq!(taken_ids(&fakes).len(), 31);
}

/// PER-184, ADR 0075: the label "Assistant" on each mail a run took, behind the user's standing Approval for it.
const LABEL: &str = "label_assistant";

fn grant(fakes: &Fakes, origin: ApprovalOrigin) -> StandingApproval {
    pa_application::port::outbound::ApprovalStore::grant(
        &*fakes.store,
        &StandingApproval {
            id: ApprovalId::mint(),
            connector: "gmail".into(),
            tool: LABEL.into(),
            session_id: None,
            origin,
            granted_at: Utc::now(),
        },
    )
    .unwrap()
}

#[tokio::test]
async fn without_the_standing_approval_the_run_labels_nothing_and_still_works() {
    let fakes = Fakes::new().with_gmail_mails(2);
    let services = services_with(&fakes, &[]).await;
    // A grant the model holds does not count: only the button's counts (ADR 0066).
    grant(&fakes, ApprovalOrigin::Model);

    run(&services).await;

    assert_eq!(gmail_calls(&fakes, LABEL), 0);
    assert!(DisclosureStore::all(&*fakes.store).unwrap().is_empty());
    assert_eq!(row_ids(&report(&services).await), ["m2", "m1"]);
}

#[tokio::test]
async fn with_the_standing_approval_each_taken_mail_gets_one_call_after_its_disclosure_and_the_row_is_stored()
{
    let fakes = Fakes::new().with_gmail_mails(2);
    let services = services_with(&fakes, &[]).await;
    let standing = grant(&fakes, ApprovalOrigin::Button);

    run(&services).await;

    assert_eq!(gmail_calls(&fakes, LABEL), 2);
    let sent: Vec<String> = fakes
        .gmail
        .as_ref()
        .unwrap()
        .calls()
        .into_iter()
        .filter(|(tool, _)| tool == LABEL)
        .map(|(_, arguments)| arguments)
        .collect();
    assert_eq!(sent, [r#"{"message_id":"m2"}"#, r#"{"message_id":"m1"}"#]);
    let disclosures = DisclosureStore::all(&*fakes.store).unwrap();
    assert_eq!(disclosures.len(), 2);
    for disclosure in &disclosures {
        assert_eq!((disclosure.connector.as_str(), disclosure.tool.as_str()), ("gmail", LABEL));
        assert_eq!((disclosure.session_id.as_ref(), disclosure.reply_id), (None, None));
        assert_eq!((disclosure.approval_id, disclosure.choice), (standing.id, ApprovalChoice::Always));
    }
    // Each Disclosure was stored before its call.
    assert_eq!(fakes.gmail.as_ref().unwrap().disclosures_at_call(), [1, 2]);
    assert_eq!(fakes.store.runs().unwrap()[0].outcome, Some(MailRunOutcome::Done));
    assert_eq!(row_ids(&report(&services).await), ["m2", "m1"]);
}

#[tokio::test]
async fn a_failed_or_refused_label_call_does_not_fail_the_run_and_a_later_run_does_not_label_again() {
    for refuse in [false, true] {
        let fakes = Fakes::new().with_gmail_mails(2);
        let gmail = fakes.gmail.as_ref().unwrap();
        if refuse {
            gmail.refuse(LABEL)
        } else {
            gmail.fail(LABEL)
        }
        let services = services_with(&fakes, &[]).await;
        grant(&fakes, ApprovalOrigin::Button);

        run(&services).await;

        assert_eq!(fakes.store.runs().unwrap()[0].outcome, Some(MailRunOutcome::Done), "refuse={refuse}");
        assert_eq!(row_ids(&report(&services).await), ["m2", "m1"]);
        assert_eq!(gmail_calls(&fakes, LABEL), 2);
        run(&services).await;
        assert_eq!(gmail_calls(&fakes, LABEL), 2, "a taken mail is not taken, nor labelled, again");
    }
}

#[tokio::test]
async fn the_label_setting_stores_and_revokes_a_button_grant_for_the_one_tool() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let services = services_with(&fakes, &[]).await;
    assert!(!services.mail_inbox_runs.labelling().unwrap());

    services.mail_inbox_runs.label_on().unwrap();
    services.mail_inbox_runs.label_on().unwrap();

    let standing = services.approvals.standing_always().await.unwrap();
    assert_eq!(standing.len(), 1);
    assert_eq!(
        (standing[0].connector.as_str(), standing[0].tool.as_str(), standing[0].origin),
        ("gmail", LABEL, ApprovalOrigin::Button)
    );
    assert!(services.mail_inbox_runs.labelling().unwrap());
    run(&services).await;
    assert_eq!(gmail_calls(&fakes, LABEL), 1);

    services.mail_inbox_runs.label_off().unwrap();

    assert!(!services.mail_inbox_runs.labelling().unwrap());
    assert!(services.approvals.standing_always().await.unwrap().is_empty());
}

/// ADR 0078: Report spam from the report moves the mail out of the inbox and closes its row as spam. The row stays with
/// its Undo, the mail is not taken again, and Keep and Skip do not overwrite it.
#[tokio::test]
async fn a_mail_reported_as_spam_keeps_its_row_with_undo_and_is_not_taken_again() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let services = services_with(&fakes, &[("mail_inbox_run.max_mails", "2")]).await;
    run(&services).await;
    assert_eq!(row_ids(&report(&services).await), ["m3", "m2"]);

    services.mail_acts.act("m3", MailAct::ReportSpam, Some(ApprovalChoice::Once)).await.unwrap();

    let shown = report(&services).await;
    assert_eq!(row_ids(&shown), ["m3", "m2"]);
    assert_eq!((shown.rows[0].closed_as, shown.open), (Some(InboxRowClosed::Spam), 1));
    // Reading the report again does not turn the row into Gone.
    assert_eq!(report(&services).await.rows[0].closed_as, Some(InboxRowClosed::Spam));
    services.mail_inbox_runs.close("m3", InboxRowClosed::Kept).await.unwrap();
    services.mail_inbox_runs.close("m3", InboxRowClosed::Skipped).await.unwrap();
    assert_eq!(report(&services).await.rows[0].closed_as, Some(InboxRowClosed::Spam));
    run(&services).await;
    assert_eq!(taken_ids(&fakes).len(), 3, "m3 is not taken again; m1 was the only mail left");
    assert_eq!(gmail_calls(&fakes, "report_spam"), 1);

    services.mail_acts.act("m3", MailAct::UnreportSpam, Some(ApprovalChoice::Once)).await.unwrap();

    let undone = report(&services).await;
    assert_eq!(undone.rows.iter().find(|r| r.mail_id == "m3").unwrap().closed_as, None);
}

#[tokio::test]
async fn a_report_spam_that_fails_or_is_denied_leaves_the_row_open() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let services = services_with(&fakes, &[]).await;
    run(&services).await;

    services.mail_acts.act("m1", MailAct::ReportSpam, Some(ApprovalChoice::Deny)).await.unwrap();
    fakes.gmail.as_ref().unwrap().fail("report_spam");
    services.mail_acts.act("m1", MailAct::ReportSpam, Some(ApprovalChoice::Once)).await.unwrap();

    let shown = report(&services).await;
    assert_eq!((shown.rows[0].closed_as, shown.open), (None, 1));
}

/// The in-memory store follows the SQLite one: Spam replaces an archived row, as Archived replaces a spam row.
#[tokio::test]
async fn a_row_closed_as_spam_replaces_an_archived_row_and_the_other_way_round() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let services = services_with(&fakes, &[]).await;
    run(&services).await;
    services.mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Once)).await.unwrap();

    services.mail_inbox_runs.close("m1", InboxRowClosed::Spam).await.unwrap();
    assert_eq!(report(&services).await.rows[0].closed_as, Some(InboxRowClosed::Spam));
    services.mail_inbox_runs.close("m1", InboxRowClosed::Archived).await.unwrap();
    assert_eq!(report(&services).await.rows[0].closed_as, Some(InboxRowClosed::Archived));
}

/// An applied row is not turned into a spam row (in the in-memory store as in the SQLite one), and a kept row that is
/// reported and then undone is open again (ADR 0078).
#[tokio::test]
async fn a_row_closed_as_applied_stays_applied_and_a_kept_one_reported_as_spam_opens_again_with_undo() {
    let fakes = Fakes::new().with_gmail_mails(2);
    let services = services_with(&fakes, &[]).await;
    run(&services).await;
    services.mail_inbox_runs.close("m1", InboxRowClosed::Applied).await.unwrap();
    services.mail_inbox_runs.close("m2", InboxRowClosed::Kept).await.unwrap();

    services.mail_inbox_runs.close("m1", InboxRowClosed::Spam).await.unwrap();
    services.mail_acts.act("m2", MailAct::ReportSpam, Some(ApprovalChoice::Once)).await.unwrap();

    let shown = report(&services).await;
    let closed = |id: &str| shown.rows.iter().find(|r| r.mail_id == id).unwrap().closed_as;
    assert_eq!((closed("m1"), closed("m2")), (Some(InboxRowClosed::Applied), Some(InboxRowClosed::Spam)));
    services.mail_acts.act("m2", MailAct::UnreportSpam, Some(ApprovalChoice::Once)).await.unwrap();
    let undone = report(&services).await;
    assert_eq!(undone.rows.iter().find(|r| r.mail_id == "m2").unwrap().closed_as, None);
}
