//! ADR 0076: a Mail Inbox Run Report offers Task and Waiting-for next to Archive, and Apply makes the Tasks the user
//! ticked and Undo all removes them. Archive keeps its own Approval (ADR 0066); the Tasks need none.
//!
//! The fake clock stands on Thursday 2026-09-24 and the fake mail m1 is dated Tuesday 2026-09-22.

use std::sync::Arc;

use chrono::NaiveDate;
use pa_application::port::inbound::{
    ApplyOutcome, HarnessSave, HarnessSettings as _, InboxReport, InboxRow, MailAct, MailActOutcome,
    MailActs as _, MailAssist as _, MailInboxRuns as _, MailRunActs as _, ProposedTask, Tasks as _,
    UndoOutcome,
};
use pa_application::port::outbound::{MailInboxRunStore, StoreError, SyncStore as _};
use pa_application::service::Services;
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_domain::connector::ApprovalChoice;
use pa_domain::context::TokenCounter;
use pa_domain::mail::{InboxRowClosed, InboxRowState, MailProposal, ProposedAct, VerdictReply};
use pa_domain::model::{ApprovalId, TaskId};
use pa_domain::tasks::{
    Author, CONSENT_VERSION, Change, Consent, ExtensionSettings, Kept, PendingChange, RemoteTask, Replaced,
};

fn estimate(text: &str) -> usize {
    (text.encode_utf16().count() * 2).div_ceil(7)
}

async fn services_over(fakes: &Fakes) -> Services {
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let services = Services::new(fakes.ports(), Settings::default(), tokens).expect("valid Connectors");
    let values = vec![
        ("mail_inbox_run.enabled".to_string(), "true".to_string()),
        ("mail_assist.enabled".to_string(), "true".to_string()),
    ];
    assert!(matches!(services.harness.save(&values).await.unwrap(), HarnessSave::Saved(_)));
    services
}

/// A run over the fake mailbox, waited for, and its report.
async fn run(services: &Services) -> InboxReport {
    services.mail_inbox_runs.run_now().await.unwrap().expect("the run started");
    while services.mail_inbox_runs.running() {
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    }
    services.mail_inbox_runs.report().await.unwrap().expect("a report")
}

async fn row(services: &Services, id: &str) -> InboxRow {
    let report = services.mail_inbox_runs.report().await.unwrap().expect("a report");
    report.rows.into_iter().find(|r| r.mail_id == id).expect("the row")
}

fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn task_proposal() -> MailProposal {
    MailProposal {
        title: Some("Pay the invoice".into()),
        due: Some(day(2026, 10, 1)),
        ..MailProposal::new(ProposedAct::Task, "Anna asks for a payment.")
    }
}

fn to_make(act: ProposedAct, title: &str, due: Option<NaiveDate>) -> ProposedTask {
    ProposedTask { act, title: title.into(), due }
}

#[tokio::test]
async fn a_task_proposal_carries_the_title_and_the_day_of_the_model_and_offers_archive_with_it() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(task_proposal()));
    let services = services_over(&fakes).await;

    let report = run(&services).await;

    let proposals = &report.rows[0].proposals;
    assert_eq!(proposals.len(), 2);
    assert_eq!(
        (proposals[0].act, proposals[0].title.as_deref(), proposals[0].due),
        (ProposedAct::Task, Some("Pay the invoice"), Some(day(2026, 10, 1)))
    );
    assert_eq!(proposals[1].act, ProposedAct::Archive);
}

#[tokio::test]
async fn a_mail_the_user_answered_last_gets_waiting_for_due_in_three_working_days() {
    let fakes = Fakes::new().with_gmail_mails(2);
    let gmail = fakes.gmail.as_ref().unwrap();
    // The user answered m1's thread after m1; m2's thread has only an older sent mail.
    gmail.sent("s1", "t-m1", "Wed, 23 Sep 2026 10:00:00 +0200");
    gmail.sent("s2", "t-m2", "Mon, 21 Sep 2026 10:00:00 +0200");
    let services = services_over(&fakes).await;

    let report = run(&services).await;

    let waiting = &row_of(&report, "m1").proposals;
    assert_eq!(waiting[0].act, ProposedAct::WaitingFor);
    assert_eq!(waiting[0].title.as_deref(), Some("Waiting for Anna"));
    // Thursday 24 September: Friday, Monday, Tuesday.
    assert_eq!(waiting[0].due, Some(day(2026, 9, 29)));
    assert_eq!(waiting[1].act, ProposedAct::Archive);
    assert_eq!(
        row_of(&report, "m2").proposals.iter().map(|p| p.act).collect::<Vec<_>>(),
        [ProposedAct::Keep]
    );
    // One Lookup of the Sent folder for the run, not one for each mail.
    let sent_searches = gmail
        .calls()
        .iter()
        .filter(|(tool, arguments)| tool == "search_messages" && arguments.contains("in:sent"))
        .count();
    assert_eq!(sent_searches, 1);
}

fn row_of<'a>(report: &'a InboxReport, id: &str) -> &'a InboxRow {
    report.rows.iter().find(|r| r.mail_id == id).expect("the row")
}

#[tokio::test]
async fn apply_makes_a_local_task_that_links_to_the_mail_and_closes_the_row_as_applied() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(task_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;

    let outcome = services
        .mail_run_acts
        .apply("m1", &[to_make(ProposedAct::Task, "  Pay\nthe invoice by Friday ", Some(day(2026, 10, 2)))])
        .await
        .unwrap();

    assert_eq!(outcome, ApplyOutcome::Applied);
    let tasks = services.tasks.all_tasks().await.unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].title, "Pay the invoice by Friday");
    assert_eq!(tasks[0].description, "#/mail/m1");
    assert_eq!(tasks[0].project, None);
    assert_eq!(tasks[0].due, Some(day(2026, 10, 2)));
    let applied = row(&services, "m1").await;
    assert_eq!(applied.closed_as, Some(InboxRowClosed::Applied));
    assert_eq!(applied.applied, [ProposedAct::Task]);
    // A Task is not an Outward Act: nothing went to Gmail.
    assert!(fakes.gmail.as_ref().unwrap().calls().iter().all(|(tool, _)| !tool.ends_with("archive_message")));
}

#[tokio::test]
async fn a_denied_archive_after_apply_leaves_the_task_applied_and_the_row_listed() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(task_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    services.mail_run_acts.apply("m1", &[to_make(ProposedAct::Task, "Pay", None)]).await.unwrap();

    let denied = services.mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Deny)).await.unwrap();

    assert!(matches!(denied, MailActOutcome::Denied(_)));
    let listed = row(&services, "m1").await;
    assert_eq!((listed.closed_as, listed.applied.len()), (Some(InboxRowClosed::Applied), 1));
    assert_eq!(services.tasks.all_tasks().await.unwrap().len(), 1);
}

#[tokio::test]
async fn an_archive_after_apply_closes_the_row_as_archived_and_keeps_the_applied_task() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(task_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    services.mail_run_acts.apply("m1", &[to_make(ProposedAct::Task, "Pay", None)]).await.unwrap();

    let done = services.mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Once)).await.unwrap();

    assert!(matches!(done, MailActOutcome::Done(_)));
    let archived = row(&services, "m1").await;
    assert_eq!((archived.closed_as, archived.applied.len()), (Some(InboxRowClosed::Archived), 1));
    // The Archive after the Apply is the only act that asked an Approval.
    assert_eq!(
        fakes.gmail.as_ref().unwrap().calls().iter().filter(|(t, _)| t == "archive_message").count(),
        1
    );
}

#[tokio::test]
async fn undo_all_removes_the_task_also_after_the_user_changed_it_and_opens_the_row_again() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(task_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    services.mail_run_acts.apply("m1", &[to_make(ProposedAct::Task, "Pay", None)]).await.unwrap();
    let made = services.tasks.all_tasks().await.unwrap().remove(0);
    services.tasks.edit_task(made.id, "Pay later", "my own words", None).await.unwrap();

    let undone = services.mail_run_acts.undo("m1").await.unwrap();

    assert_eq!(undone, UndoOutcome::Undone);
    assert!(services.tasks.all_tasks().await.unwrap().is_empty());
    let open = row(&services, "m1").await;
    assert_eq!((open.closed_as, open.applied.len()), (None, 0));
    // The Task can be made again.
    assert_eq!(
        services.mail_run_acts.apply("m1", &[to_make(ProposedAct::Task, "Pay", None)]).await.unwrap(),
        ApplyOutcome::Applied
    );
}

#[tokio::test]
async fn undo_all_of_an_archived_mail_comes_after_the_unarchive_and_a_task_the_user_deleted_is_not_an_error()
{
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(task_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    services.mail_run_acts.apply("m1", &[to_make(ProposedAct::Task, "Pay", None)]).await.unwrap();
    services.mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Once)).await.unwrap();
    let made = services.tasks.all_tasks().await.unwrap().remove(0);
    services.tasks.delete_task(made.id).await.unwrap();

    // Undo all before the unarchive removes the record and leaves the row archived: its Approval comes first.
    services.mail_run_acts.undo("m1").await.unwrap();
    assert_eq!(row(&services, "m1").await.closed_as, Some(InboxRowClosed::Archived));
    services.mail_acts.act("m1", MailAct::Unarchive, Some(ApprovalChoice::Once)).await.unwrap();

    let back = row(&services, "m1").await;
    assert_eq!((back.closed_as, back.applied.len()), (None, 0));
}

/// Not spam, like Undo of an Archive, leaves a row with Tasks applied: its Tasks are still there (ADR 0078).
#[tokio::test]
async fn not_spam_on_a_row_with_tasks_leaves_it_applied() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(task_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    services.mail_run_acts.apply("m1", &[to_make(ProposedAct::Task, "Pay", None)]).await.unwrap();
    services.mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Once)).await.unwrap();
    services.mail_acts.act("m1", MailAct::ReportSpam, Some(ApprovalChoice::Once)).await.unwrap();
    assert_eq!(row(&services, "m1").await.closed_as, Some(InboxRowClosed::Spam));

    services.mail_acts.act("m1", MailAct::UnreportSpam, Some(ApprovalChoice::Once)).await.unwrap();

    let back = row(&services, "m1").await;
    assert_eq!((back.closed_as, back.applied.len()), (Some(InboxRowClosed::Applied), 1));
}

#[tokio::test]
async fn apply_refuses_what_has_no_proposal_a_second_apply_and_a_blank_title_and_makes_no_task() {
    let fakes = Fakes::new().with_gmail_mails(2);
    fakes.model.verdict(Ok(VerdictReply {
        spam_or_phishing: false,
        assistant_instructions: true,
        reason: "scripted".into(),
    }));
    let services = services_over(&fakes).await;
    let report = run(&services).await;
    assert_eq!(report.rows[0].state, InboxRowState::Instructing);
    let task = [to_make(ProposedAct::Task, "Pay", None)];

    assert_eq!(services.mail_run_acts.apply("m2", &task).await.unwrap(), ApplyOutcome::Refused);
    assert_eq!(services.mail_run_acts.apply("nope", &task).await.unwrap(), ApplyOutcome::NotInRun);
    for blank in [
        vec![],
        vec![to_make(ProposedAct::Task, " \n ", None)],
        vec![to_make(ProposedAct::Task, "Pay", None), to_make(ProposedAct::Archive, "Archive", None)],
    ] {
        assert_eq!(services.mail_run_acts.apply("m1", &blank).await.unwrap(), ApplyOutcome::Blank);
    }
    assert!(services.tasks.all_tasks().await.unwrap().is_empty());
    assert_eq!(services.mail_run_acts.apply("m1", &task).await.unwrap(), ApplyOutcome::Applied);
    assert_eq!(services.mail_run_acts.apply("m1", &task).await.unwrap(), ApplyOutcome::Refused);
    assert_eq!(services.tasks.all_tasks().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_task_and_a_waiting_for_apply_together_and_undo_all_removes_both() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(task_proposal()));
    fakes.gmail.as_ref().unwrap().sent("s1", "t-m1", "Wed, 23 Sep 2026 10:00:00 +0200");
    let services = services_over(&fakes).await;
    let report = run(&services).await;
    let acts: Vec<ProposedAct> = report.rows[0].proposals.iter().map(|p| p.act).collect();
    assert_eq!(acts, [ProposedAct::WaitingFor, ProposedAct::Task, ProposedAct::Archive]);

    services
        .mail_run_acts
        .apply(
            "m1",
            &[
                to_make(ProposedAct::WaitingFor, "Waiting for Anna", Some(day(2026, 9, 29))),
                to_make(ProposedAct::Task, "Pay", None),
            ],
        )
        .await
        .unwrap();
    assert_eq!(row(&services, "m1").await.applied, [ProposedAct::WaitingFor, ProposedAct::Task]);
    services.mail_run_acts.undo("m1").await.unwrap();

    assert!(services.tasks.all_tasks().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_task_the_model_gave_no_title_is_titled_with_the_subject_of_the_mail() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(MailProposal::new(ProposedAct::Task, "Anna asks for a payment.")));
    let services = services_over(&fakes).await;

    let report = run(&services).await;

    assert_eq!(report.rows[0].proposals[0].title.as_deref(), Some("Viewing"));
}

#[tokio::test]
async fn no_waiting_for_when_a_newer_mail_of_the_other_side_is_in_the_inbox() {
    let fakes = Fakes::new().with_gmail_mails(2);
    let gmail = fakes.gmail.as_ref().unwrap();
    // The thread: Anna (m1), the user's answer (s1), Anna again (m2).
    gmail.placed("m1", "t-x", "Mon, 21 Sep 2026 09:00:00 +0200");
    gmail.placed("m2", "t-x", "Tue, 22 Sep 2026 12:00:00 +0200");
    gmail.sent("s1", "t-x", "Tue, 22 Sep 2026 10:00:00 +0200");
    let services = services_over(&fakes).await;

    let report = run(&services).await;

    for id in ["m1", "m2"] {
        assert!(row_of(&report, id).proposals.iter().all(|p| p.act != ProposedAct::WaitingFor), "{id}");
    }
}

/// A store whose second `add_act` fails, as a full disk would.
struct FailingSecondAct {
    inner: Arc<dyn MailInboxRunStore>,
    added: std::sync::atomic::AtomicUsize,
    /// Reading the records takes this long, so two requests at once both read before either writes.
    slow_acts: bool,
    /// How many records were removed.
    removed: Arc<std::sync::atomic::AtomicUsize>,
    /// `add_draft` fails, as a full disk would.
    fail_draft: bool,
    /// Runs when the failing `add_act` fails: the user saves a draft at that moment.
    on_fail: Option<Box<dyn Fn() + Send + Sync>>,
}

impl MailInboxRunStore for FailingSecondAct {
    fn start(
        &self,
        origin: pa_domain::mail::InboxRunOrigin,
        at: chrono::DateTime<chrono::Utc>,
        older: bool,
    ) -> Result<i64, StoreError> {
        self.inner.start(origin, at, older)
    }
    fn end(
        &self,
        id: i64,
        outcome: pa_domain::mail::MailRunOutcome,
        summary: Option<&str>,
        at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), StoreError> {
        self.inner.end(id, outcome, summary, at)
    }
    fn add_mail(&self, mail: &pa_domain::mail::InboxRunMail) -> Result<(), StoreError> {
        self.inner.add_mail(mail)
    }
    fn taken(&self) -> Result<std::collections::HashSet<String>, StoreError> {
        self.inner.taken()
    }
    fn latest(&self) -> Result<Option<pa_domain::mail::InboxRun>, StoreError> {
        self.inner.latest()
    }
    fn mails(&self) -> Result<Vec<pa_domain::mail::InboxRunMail>, StoreError> {
        self.inner.mails()
    }
    fn runs(&self) -> Result<Vec<pa_domain::mail::InboxRun>, StoreError> {
        self.inner.runs()
    }
    fn trim_runs(&self, keep: usize) -> Result<(), StoreError> {
        self.inner.trim_runs(keep)
    }
    fn clear_summaries(&self) -> Result<(), StoreError> {
        self.inner.clear_summaries()
    }
    fn close(
        &self,
        mail_id: &str,
        closed: Option<InboxRowClosed>,
        at: chrono::DateTime<chrono::Utc>,
    ) -> Result<bool, StoreError> {
        self.inner.close(mail_id, closed, at)
    }
    fn add_act(&self, act: &pa_domain::mail::AppliedAct) -> Result<(), StoreError> {
        if self.added.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 1 {
            if let Some(work) = &self.on_fail {
                work();
            }
            return Err(StoreError("disk full".into()));
        }
        self.inner.add_act(act)
    }
    fn acts(&self) -> Result<Vec<pa_domain::mail::AppliedAct>, StoreError> {
        let seen = self.inner.acts();
        if self.slow_acts {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        seen
    }
    fn remove_act(&self, mail_id: &str, task_id: pa_domain::model::TaskId) -> Result<(), StoreError> {
        self.removed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.inner.remove_act(mail_id, task_id)
    }
    fn add_draft(&self, draft: &pa_domain::mail::AppliedDraft) -> Result<(), StoreError> {
        if self.fail_draft {
            return Err(StoreError("disk full".into()));
        }
        self.inner.add_draft(draft)
    }
    fn drafts(&self) -> Result<Vec<pa_domain::mail::AppliedDraft>, StoreError> {
        self.inner.drafts()
    }
    fn remove_draft(&self, mail_id: &str) -> Result<(), StoreError> {
        self.inner.remove_draft(mail_id)
    }
    fn add_inform(&self, inform: &pa_domain::mail::AppliedInform) -> Result<(), StoreError> {
        self.inner.add_inform(inform)
    }
    fn informs(&self) -> Result<Vec<pa_domain::mail::AppliedInform>, StoreError> {
        self.inner.informs()
    }
    fn remove_inform(&self, mail_id: &str) -> Result<(), StoreError> {
        self.inner.remove_inform(mail_id)
    }
}

#[tokio::test]
async fn a_partial_apply_removes_the_tasks_it_made_and_leaves_the_row_open() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let services = services_over(&fakes).await;
    run(&services).await;
    let acts = pa_application::service::MailRunActService::new(
        services.tasks.clone(),
        services.mail_assist.clone(),
        Arc::new(FailingSecondAct {
            inner: fakes.store.clone(),
            added: Default::default(),
            slow_acts: false,
            fail_draft: false,
            on_fail: None,
            removed: Default::default(),
        }),
        fakes.ports().clock,
    );

    let failed = acts
        .apply(
            "m1",
            &[
                to_make(ProposedAct::WaitingFor, "Waiting for Anna", None),
                to_make(ProposedAct::Task, "Pay", None),
            ],
        )
        .await;

    assert!(failed.is_err());
    assert!(services.tasks.all_tasks().await.unwrap().is_empty());
    assert!(fakes.store.acts().unwrap().is_empty());
    assert_eq!(row(&services, "m1").await.closed_as, None);
}

#[tokio::test]
async fn undo_all_that_cannot_delete_a_task_is_not_done_and_keeps_the_record() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(task_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    services.mail_run_acts.apply("m1", &[to_make(ProposedAct::Task, "Pay", None)]).await.unwrap();
    // A Task in an archived Project cannot be deleted: the user brings the Project back first.
    let made = services.tasks.all_tasks().await.unwrap().remove(0);
    let shelf = services.tasks.create_project("Shelf", "").await.unwrap().unwrap();
    services.tasks.assign_task(made.id, Some(shelf.id)).await.unwrap();
    services.tasks.archive_project(shelf.id, true).await.unwrap();

    let undone = services.mail_run_acts.undo("m1").await.unwrap();

    assert_eq!(undone, UndoOutcome::ProjectArchived);
    assert_eq!(services.tasks.archived_tasks().await.unwrap().len(), 1);
    let kept = row(&services, "m1").await;
    assert_eq!((kept.closed_as, kept.applied.len()), (Some(InboxRowClosed::Applied), 1));
}

#[tokio::test]
async fn the_undo_of_an_archive_after_apply_leaves_the_row_applied() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(task_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    services.mail_run_acts.apply("m1", &[to_make(ProposedAct::Task, "Pay", None)]).await.unwrap();
    services.mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Once)).await.unwrap();

    services.mail_acts.act("m1", MailAct::Unarchive, Some(ApprovalChoice::Once)).await.unwrap();

    let back = row(&services, "m1").await;
    assert_eq!((back.closed_as, back.applied.len()), (Some(InboxRowClosed::Applied), 1));
}

#[tokio::test]
async fn a_proposal_with_a_due_day_in_the_past_or_far_ahead_loses_the_day() {
    let fakes = Fakes::new().with_gmail_mails(2);
    for due in [day(2026, 9, 1), day(2029, 1, 1)] {
        fakes.model.proposal(Ok(MailProposal { due: Some(due), ..task_proposal() }));
    }
    let services = services_over(&fakes).await;

    let report = run(&services).await;

    assert!(report.rows.iter().all(|r| r.proposals[0].due.is_none()));
}

#[tokio::test]
async fn a_listing_with_a_task_a_mail_run_made_is_connector_content() {
    use pa_domain::connector::ToolCall;

    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(task_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    let call = || ToolCall { id: "c".into(), name: "list_tasks".into(), arguments: "{}".into() };
    services.tasks.create_task(None, "Mine", "", None).await.unwrap();
    assert!(!services.tasks.answer(call()).await.unwrap().connector_content);

    services.mail_run_acts.apply("m1", &[to_make(ProposedAct::Task, "Pay", None)]).await.unwrap();

    assert!(services.tasks.answer(call()).await.unwrap().connector_content);
}

#[tokio::test]
async fn the_due_day_window_runs_from_today_to_366_days_ahead_both_ends_included() {
    let fakes = Fakes::new().with_gmail_mails(4);
    // The clock stands on 2026-09-24: yesterday and 367 days ahead go, today and 366 days ahead stay.
    for due in [day(2026, 9, 23), day(2026, 9, 24), day(2027, 9, 25), day(2027, 9, 26)] {
        fakes.model.proposal(Ok(MailProposal { due: Some(due), ..task_proposal() }));
    }
    let services = services_over(&fakes).await;

    let report = run(&services).await;

    let mut dues: Vec<_> = report.rows.iter().map(|r| r.proposals[0].due).collect();
    dues.sort();
    assert_eq!(dues, [None, None, Some(day(2026, 9, 24)), Some(day(2027, 9, 25))]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_applies_at_the_same_moment_make_one_set_of_tasks() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(task_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    let acts = Arc::new(pa_application::service::MailRunActService::new(
        services.tasks.clone(),
        services.mail_assist.clone(),
        Arc::new(FailingSecondAct {
            inner: fakes.store.clone(),
            added: std::sync::atomic::AtomicUsize::new(100),
            slow_acts: true,
            fail_draft: false,
            on_fail: None,
            removed: Default::default(),
        }),
        fakes.ports().clock,
    ));
    let apply = |acts: Arc<pa_application::service::MailRunActService>| {
        tokio::spawn(
            async move { acts.apply("m1", &[to_make(ProposedAct::Task, "Pay", None)]).await.unwrap() },
        )
    };

    let (first, second) = (apply(acts.clone()), apply(acts.clone()));
    let mut outcomes = [first.await.unwrap(), second.await.unwrap()];

    outcomes.sort_by_key(|o| *o != ApplyOutcome::Applied);
    assert_eq!(outcomes, [ApplyOutcome::Applied, ApplyOutcome::Refused]);
    assert_eq!(services.tasks.all_tasks().await.unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_undos_at_the_same_moment_remove_each_record_once() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(task_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    services.mail_run_acts.apply("m1", &[to_make(ProposedAct::Task, "Pay", None)]).await.unwrap();
    let removed = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let acts = Arc::new(pa_application::service::MailRunActService::new(
        services.tasks.clone(),
        services.mail_assist.clone(),
        Arc::new(FailingSecondAct {
            inner: fakes.store.clone(),
            added: std::sync::atomic::AtomicUsize::new(100),
            slow_acts: true,
            fail_draft: false,
            on_fail: None,
            removed: removed.clone(),
        }),
        fakes.ports().clock,
    ));
    let undo = |acts: Arc<pa_application::service::MailRunActService>| {
        tokio::spawn(async move { acts.undo("m1").await.unwrap() })
    };

    let (first, second) = (undo(acts.clone()), undo(acts.clone()));
    first.await.unwrap();
    second.await.unwrap();

    assert_eq!(removed.load(std::sync::atomic::Ordering::SeqCst), 1);
}

// PER-186 (ADR 0083): a Reply Proposal carries a draft the run wrote; Apply turns it into the local draft.

fn reply_proposal() -> MailProposal {
    MailProposal::new(ProposedAct::Reply, "Anna asks a question.")
}

fn reply() -> ProposedTask {
    to_make(ProposedAct::Reply, "", None)
}

async fn draft_of(services: &Services, id: &str) -> Option<String> {
    services.mail_assist.stored(id).await.unwrap().draft.map(|d| d.body)
}

async fn save_settings(services: &Services, pairs: &[(&str, &str)]) {
    let values: Vec<(String, String)> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    assert!(matches!(services.harness.save(&values).await.unwrap(), HarnessSave::Saved(_)));
}

#[tokio::test]
async fn a_mail_that_needs_an_answer_gets_a_reply_proposal_with_a_draft_and_no_draft_row() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(reply_proposal()));
    let services = services_over(&fakes).await;

    let report = run(&services).await;

    let proposals = &report.rows[0].proposals;
    // Archive is offered with the Reply (the client does not tick it).
    assert_eq!(
        proposals.iter().map(|p| p.act).collect::<Vec<_>>(),
        [ProposedAct::Reply, ProposedAct::Archive]
    );
    assert_eq!(proposals[0].draft.as_deref(), Some("Reply draft."));
    assert_eq!(draft_of(&services, "m1").await, None);
    assert!(services.mail_assist.drafts(None).await.unwrap().messages.is_empty());
}

#[tokio::test]
async fn apply_saves_the_draft_text_as_the_local_draft_and_sends_nothing_to_gmail() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(reply_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;

    let outcome = services.mail_run_acts.apply("m1", &[reply()]).await.unwrap();

    assert_eq!(outcome, ApplyOutcome::Applied);
    assert_eq!(draft_of(&services, "m1").await.as_deref(), Some("Reply draft."));
    assert_eq!(services.mail_assist.drafts(None).await.unwrap().messages.len(), 1);
    let applied = row(&services, "m1").await;
    assert_eq!(
        (applied.closed_as, applied.applied),
        (Some(InboxRowClosed::Applied), vec![ProposedAct::Reply])
    );
    let calls = fakes.gmail.as_ref().unwrap().calls();
    assert!(
        calls.iter().all(|(tool, _)| matches!(tool.as_str(), "search_messages" | "get_message")),
        "{calls:?}"
    );
}

#[tokio::test]
async fn at_the_draft_cap_apply_refuses_the_reply_and_deletes_no_draft() {
    let fakes = Fakes::new().with_gmail_mails(2);
    fakes.model.proposal(Ok(reply_proposal()));
    fakes.model.proposal(Ok(reply_proposal()));
    let services = services_over(&fakes).await;
    save_settings(&services, &[("mail_assist.draft.cap", "1")]).await;
    run(&services).await;
    services.mail_assist.save_draft("m2", "Mine").await.unwrap();

    let outcome = services.mail_run_acts.apply("m1", &[reply()]).await.unwrap();

    assert_eq!(outcome, ApplyOutcome::DraftsFull);
    assert_eq!(draft_of(&services, "m2").await.as_deref(), Some("Mine"));
    assert_eq!(draft_of(&services, "m1").await, None);
    let open = row(&services, "m1").await;
    assert_eq!((open.closed_as, open.applied), (None, vec![]));
}

#[tokio::test]
async fn at_the_draft_cap_the_whole_set_is_refused_and_nothing_is_made() {
    let fakes = Fakes::new().with_gmail_mails(2);
    fakes.model.proposal(Ok(reply_proposal()));
    fakes.model.proposal(Ok(reply_proposal()));
    let services = services_over(&fakes).await;
    save_settings(&services, &[("mail_assist.draft.cap", "1")]).await;
    run(&services).await;
    services.mail_assist.save_draft("m2", "Mine").await.unwrap();

    let outcome = services
        .mail_run_acts
        .apply("m1", &[to_make(ProposedAct::Task, "Answer Anna", None), reply()])
        .await
        .unwrap();

    assert_eq!(outcome, ApplyOutcome::DraftsFull);
    assert!(services.tasks.all_tasks().await.unwrap().is_empty());
    let open = row(&services, "m1").await;
    assert_eq!((open.closed_as, open.applied), (None, vec![]));
    assert!(fakes.store.drafts().unwrap().is_empty());
}

#[tokio::test]
async fn a_mail_with_a_saved_draft_keeps_it_and_undo_all_leaves_it() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(reply_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    services.mail_assist.save_draft("m1", "My own words").await.unwrap();

    assert_eq!(services.mail_run_acts.apply("m1", &[reply()]).await.unwrap(), ApplyOutcome::Applied);
    assert_eq!(draft_of(&services, "m1").await.as_deref(), Some("My own words"));
    assert_eq!(services.mail_run_acts.undo("m1").await.unwrap(), UndoOutcome::Undone);

    assert_eq!(draft_of(&services, "m1").await.as_deref(), Some("My own words"));
    assert_eq!(row(&services, "m1").await.closed_as, None);
}

#[tokio::test]
async fn undo_all_deletes_a_draft_the_user_did_not_change_and_keeps_one_the_user_changed() {
    let fakes = Fakes::new().with_gmail_mails(2);
    fakes.model.proposal(Ok(reply_proposal()));
    fakes.model.proposal(Ok(reply_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    services.mail_run_acts.apply("m1", &[reply()]).await.unwrap();
    services.mail_run_acts.apply("m2", &[reply()]).await.unwrap();
    services.mail_assist.save_draft("m2", "Edited by the user").await.unwrap();

    services.mail_run_acts.undo("m1").await.unwrap();
    services.mail_run_acts.undo("m2").await.unwrap();

    assert_eq!(draft_of(&services, "m1").await, None);
    assert_eq!(draft_of(&services, "m2").await.as_deref(), Some("Edited by the user"));
    assert_eq!(row(&services, "m1").await.closed_as, None);
}

#[tokio::test]
async fn apply_refuses_a_reply_when_the_mail_has_no_reply_proposal() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let services = services_over(&fakes).await;
    run(&services).await;

    assert_eq!(services.mail_run_acts.apply("m1", &[reply()]).await.unwrap(), ApplyOutcome::Refused);
    assert_eq!(draft_of(&services, "m1").await, None);
}

#[tokio::test]
async fn apply_keeps_the_full_text_it_saved_until_undo_all_also_after_the_user_discarded_the_draft() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(reply_proposal()));
    fakes.model.reply_draft(Ok("A long reply. With two sentences.".into()));
    let services = services_over(&fakes).await;
    run(&services).await;
    services.mail_run_acts.apply("m1", &[reply()]).await.unwrap();

    services.mail_assist.delete_draft("m1").await.unwrap();

    let kept = fakes.store.drafts().unwrap();
    assert_eq!((kept[0].body.as_str(), kept[0].created), ("A long reply. With two sentences.", true));
    services.mail_run_acts.undo("m1").await.unwrap();
    assert!(fakes.store.drafts().unwrap().is_empty());
}

#[tokio::test]
async fn a_reply_whose_stored_text_was_swept_is_refused_as_a_row_that_changed() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(reply_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    pa_application::port::outbound::MailAssistStore::delete(
        &*fakes.store,
        "m1",
        pa_domain::mail::MailAssistKind::Triage,
    )
    .unwrap();

    assert_eq!(services.mail_run_acts.apply("m1", &[reply()]).await.unwrap(), ApplyOutcome::Refused);
}

#[tokio::test]
async fn a_failed_task_after_the_draft_removes_the_draft_and_its_record() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(reply_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    let acts = pa_application::service::MailRunActService::new(
        services.tasks.clone(),
        services.mail_assist.clone(),
        Arc::new(FailingSecondAct {
            inner: fakes.store.clone(),
            added: std::sync::atomic::AtomicUsize::new(0),
            slow_acts: false,
            fail_draft: false,
            on_fail: None,
            removed: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        }),
        fakes.ports().clock,
    );

    let outcome = acts
        .apply(
            "m1",
            &[reply(), to_make(ProposedAct::Task, "One", None), to_make(ProposedAct::Task, "Two", None)],
        )
        .await;

    assert!(outcome.is_err());
    assert_eq!(draft_of(&services, "m1").await, None);
    assert!(fakes.store.drafts().unwrap().is_empty());
    assert!(services.tasks.all_tasks().await.unwrap().is_empty());
}

#[tokio::test]
async fn undo_of_an_archive_after_a_reply_apply_leaves_the_row_applied_and_keeps_the_draft_record() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(reply_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    services.mail_run_acts.apply("m1", &[reply()]).await.unwrap();
    services.mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Once)).await.unwrap();

    services.mail_acts.act("m1", MailAct::Unarchive, Some(ApprovalChoice::Once)).await.unwrap();

    let after = row(&services, "m1").await;
    assert_eq!((after.closed_as, after.applied), (Some(InboxRowClosed::Applied), vec![ProposedAct::Reply]));
    assert_eq!(fakes.store.drafts().unwrap().len(), 1);
}

#[tokio::test]
async fn a_row_reported_as_spam_offers_no_reply() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(reply_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;

    services.mail_acts.act("m1", MailAct::ReportSpam, Some(ApprovalChoice::Once)).await.unwrap();

    let reported = row(&services, "m1").await;
    assert_eq!(reported.closed_as, Some(InboxRowClosed::Spam));
    assert!(reported.proposals.iter().all(|p| p.act != ProposedAct::Reply));
    assert_eq!(services.mail_run_acts.apply("m1", &[reply()]).await.unwrap(), ApplyOutcome::Refused);
}

#[tokio::test]
async fn not_spam_after_a_reply_applied_with_archive_returns_the_row_to_applied_and_keeps_the_draft_record() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(reply_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    services.mail_run_acts.apply("m1", &[reply()]).await.unwrap();
    services.mail_acts.act("m1", MailAct::Archive, Some(ApprovalChoice::Once)).await.unwrap();
    services.mail_acts.act("m1", MailAct::ReportSpam, Some(ApprovalChoice::Once)).await.unwrap();
    assert_eq!(row(&services, "m1").await.closed_as, Some(InboxRowClosed::Spam));

    services.mail_acts.act("m1", MailAct::UnreportSpam, Some(ApprovalChoice::Once)).await.unwrap();

    let back = row(&services, "m1").await;
    assert_eq!((back.closed_as, back.applied), (Some(InboxRowClosed::Applied), vec![ProposedAct::Reply]));
    assert_eq!(fakes.store.drafts().unwrap().len(), 1);
    assert_eq!(draft_of(&services, "m1").await.as_deref(), Some("Reply draft."));
}

#[tokio::test]
async fn an_edited_draft_survives_undo_all_and_the_record_goes() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(reply_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    services.mail_run_acts.apply("m1", &[reply()]).await.unwrap();
    services.mail_assist.save_draft("m1", "Reply draft. And my own line.").await.unwrap();

    services.mail_run_acts.undo("m1").await.unwrap();

    assert_eq!(draft_of(&services, "m1").await.as_deref(), Some("Reply draft. And my own line."));
    assert!(fakes.store.drafts().unwrap().is_empty());
}

// Two creates at once leave one draft: the second finds the first. The atomicity of check and write is the
// transaction's (SQLite); the in-memory fake runs the closure without an await, so this checks the rule, not the lock.
#[tokio::test]
async fn of_two_creates_at_the_same_moment_one_makes_the_draft_and_the_other_keeps_it() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let services = services_over(&fakes).await;

    let (a, b) = tokio::join!(
        services.mail_assist.create_draft("m1", "First"),
        services.mail_assist.create_draft("m1", "Second")
    );

    let made = [&a, &b].iter().filter(|r| matches!(r, Ok(Some(_)))).count();
    let kept = [&a, &b]
        .iter()
        .filter(|r| matches!(r, Err(pa_application::port::inbound::MailAssistError::DraftExists)))
        .count();
    assert_eq!((made, kept), (1, 1));
    assert_eq!(draft_of(&services, "m1").await.as_deref(), Some("First"));
}

#[tokio::test]
async fn a_failed_draft_record_removes_the_draft_it_made_so_none_counts_toward_the_cap() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(reply_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    let acts = pa_application::service::MailRunActService::new(
        services.tasks.clone(),
        services.mail_assist.clone(),
        Arc::new(FailingSecondAct {
            inner: fakes.store.clone(),
            added: std::sync::atomic::AtomicUsize::new(100),
            slow_acts: false,
            fail_draft: true,
            on_fail: None,
            removed: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        }),
        fakes.ports().clock,
    );

    assert!(acts.apply("m1", &[reply()]).await.is_err());

    // An orphan draft would count toward the cap, and Undo all has no record to remove it by.
    assert_eq!(draft_of(&services, "m1").await, None);
    assert!(services.mail_assist.drafts(None).await.unwrap().messages.is_empty());
    assert!(fakes.store.drafts().unwrap().is_empty());
}

/// A `MailAssist` that notes which delete Undo all asks for.
struct NotingAssist {
    inner: Arc<dyn pa_application::port::inbound::MailAssist>,
    deletes: std::sync::Mutex<Vec<String>>,
}

#[async_trait::async_trait]
impl pa_application::port::inbound::MailAssist for NotingAssist {
    async fn stored(
        &self,
        id: &str,
    ) -> Result<pa_application::port::inbound::StoredAssist, pa_application::port::inbound::MailAssistError>
    {
        self.inner.stored(id).await
    }
    async fn summary(
        &self,
        id: &str,
    ) -> Result<Option<String>, pa_application::port::inbound::MailAssistError> {
        self.inner.summary(id).await
    }
    async fn verdict(
        &self,
        id: &str,
    ) -> Result<Option<pa_domain::mail::MailVerdict>, pa_application::port::inbound::MailAssistError> {
        self.inner.verdict(id).await
    }
    async fn draft_revision(
        &self,
        id: &str,
        current: Option<&str>,
        instruction: Option<&str>,
    ) -> Result<Option<String>, pa_application::port::inbound::MailAssistError> {
        self.inner.draft_revision(id, current, instruction).await
    }
    async fn propose(
        &self,
        id: &str,
    ) -> Result<Option<MailProposal>, pa_application::port::inbound::MailAssistError> {
        self.inner.propose(id).await
    }
    async fn save_draft(
        &self,
        id: &str,
        body: &str,
    ) -> Result<
        Option<pa_application::port::inbound::MailDraft>,
        pa_application::port::inbound::MailAssistError,
    > {
        self.inner.save_draft(id, body).await
    }
    async fn create_draft(
        &self,
        id: &str,
        body: &str,
    ) -> Result<
        Option<pa_application::port::inbound::MailDraft>,
        pa_application::port::inbound::MailAssistError,
    > {
        self.inner.create_draft(id, body).await
    }
    async fn delete_draft_if(&self, id: &str, body: &str) -> Result<(), StoreError> {
        self.deletes.lock().unwrap().push(format!("if:{body}"));
        self.inner.delete_draft_if(id, body).await
    }
    async fn delete_draft(&self, id: &str) -> Result<(), StoreError> {
        self.deletes.lock().unwrap().push("unconditional".into());
        self.inner.delete_draft(id).await
    }
    async fn drafts(
        &self,
        after: Option<&str>,
    ) -> Result<pa_application::port::inbound::MailSearch, StoreError> {
        self.inner.drafts(after).await
    }
    async fn discuss(
        &self,
        id: &str,
    ) -> Result<Option<pa_domain::model::SessionId>, pa_application::port::inbound::MailAssistError> {
        self.inner.discuss(id).await
    }
}

#[tokio::test]
async fn undo_all_deletes_the_draft_in_one_conditional_step_with_the_applied_text() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(reply_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    let noting = Arc::new(NotingAssist { inner: services.mail_assist.clone(), deletes: Default::default() });
    let acts = pa_application::service::MailRunActService::new(
        services.tasks.clone(),
        noting.clone(),
        fakes.store.clone(),
        fakes.ports().clock,
    );
    acts.apply("m1", &[reply()]).await.unwrap();

    acts.undo("m1").await.unwrap();

    // No read and then an unconditional delete: a draft saved in between would be lost.
    assert_eq!(*noting.deletes.lock().unwrap(), ["if:Reply draft."]);
    assert_eq!(draft_of(&services, "m1").await, None);
}

#[tokio::test]
async fn a_draft_the_user_saved_before_the_rollback_stays() {
    let fakes = Fakes::new().with_gmail_mails(1);
    fakes.model.proposal(Ok(reply_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    let store = fakes.store.clone();
    let edit = move || {
        let entry = pa_domain::mail::MailAssistEntry {
            mail_id: "m1".into(),
            thread_id: "t-m1".into(),
            kind: pa_domain::mail::MailAssistKind::Draft,
            body: "The user's own words".into(),
            model: None,
            origin: Some(pa_domain::mail::MailAssistOrigin::User),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        };
        pa_application::port::outbound::MailAssistStore::save(&*store, &entry).unwrap();
    };
    let acts = pa_application::service::MailRunActService::new(
        services.tasks.clone(),
        services.mail_assist.clone(),
        Arc::new(FailingSecondAct {
            inner: fakes.store.clone(),
            added: std::sync::atomic::AtomicUsize::new(0),
            slow_acts: false,
            fail_draft: false,
            on_fail: Some(Box::new(edit)),
            removed: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        }),
        fakes.ports().clock,
    );

    let outcome = acts
        .apply(
            "m1",
            &[reply(), to_make(ProposedAct::Task, "One", None), to_make(ProposedAct::Task, "Two", None)],
        )
        .await;

    assert!(outcome.is_err());
    // The Tasks and the record are rolled back; the draft is the user's now.
    assert_eq!(draft_of(&services, "m1").await.as_deref(), Some("The user's own words"));
    assert!(fakes.store.drafts().unwrap().is_empty());
    assert!(services.tasks.all_tasks().await.unwrap().is_empty());
}

/// One mail and the task Extension "acme", connected: a delete of its Linked Task is stored for the next Sync.
fn connected_fakes() -> Fakes {
    let fakes = Fakes::new().with_gmail_mails(1).with_task_extension();
    let settings = ExtensionSettings {
        connected_at: Some("2026-09-24T08:00:00Z".parse().unwrap()),
        consent: Some(Consent { id: ApprovalId::mint(), version: CONSENT_VERSION }),
        kept: Kept::All,
        interval_minutes: 5,
    };
    fakes.store.save_extension_settings("acme", &settings).unwrap();
    fakes
}

/// Applies a Task and a Waiting-for for m1 and gives the first one a counterpart at the Connector "acme".
async fn applied_with_a_linked_task(fakes: &Fakes, services: &Services) -> TaskId {
    run(services).await;
    let acts =
        [to_make(ProposedAct::Task, "Pay", None), to_make(ProposedAct::WaitingFor, "Waiting for Anna", None)];
    services.mail_run_acts.apply("m1", &acts).await.unwrap();
    let linked = services.tasks.all_tasks().await.unwrap().into_iter().find(|t| t.title == "Pay").unwrap().id;
    let remote = RemoteTask {
        id: "r1".into(),
        project_id: "p1".into(),
        parent: None,
        title: "Pay".into(),
        description: String::new(),
        done: false,
        due: None,
        repeats: None,
    };
    assert!(fakes.store.link_created("acme", &linked.to_string(), &remote).unwrap());
    linked
}

fn stored_change(connector: &str, external_id: String, change: Change) -> PendingChange {
    PendingChange {
        connector: connector.into(),
        external_id,
        change,
        key: "create-key".into(),
        author: Author::User,
        made_at: chrono::DateTime::UNIX_EPOCH,
        attempts: 0,
        tried: None,
        tried_edit: Replaced::default(),
    }
}

#[tokio::test]
async fn undo_all_leaves_a_linked_task_stores_no_delete_for_it_and_removes_the_others() {
    let fakes = connected_fakes();
    fakes.model.proposal(Ok(task_proposal()));
    let services = services_over(&fakes).await;
    let linked = applied_with_a_linked_task(&fakes, &services).await;

    let undone = services.mail_run_acts.undo("m1").await.unwrap();

    assert_eq!(undone, UndoOutcome::Linked);
    let left: Vec<TaskId> = services.tasks.all_tasks().await.unwrap().into_iter().map(|t| t.id).collect();
    assert_eq!(left, [linked]);
    assert!(fakes.store.pending_changes().unwrap().iter().all(|c| c.change != Change::Delete));
    let kept = row(&services, "m1").await;
    assert_eq!((kept.closed_as, kept.applied.len()), (Some(InboxRowClosed::Applied), 1));
}

#[tokio::test]
async fn undo_all_leaves_a_task_whose_create_waits() {
    let fakes = connected_fakes();
    fakes.model.proposal(Ok(task_proposal()));
    let services = services_over(&fakes).await;
    run(&services).await;
    services.mail_run_acts.apply("m1", &[to_make(ProposedAct::Task, "Pay", None)]).await.unwrap();
    let made = services.tasks.all_tasks().await.unwrap().remove(0);
    fakes.store.add_change(&stored_change("acme", made.id.to_string(), Change::Create)).unwrap();

    let undone = services.mail_run_acts.undo("m1").await.unwrap();

    assert_eq!(undone, UndoOutcome::Linked);
    assert_eq!(services.tasks.all_tasks().await.unwrap().len(), 1);
    assert_eq!(fakes.store.pending_changes().unwrap().len(), 1);
}

#[tokio::test]
async fn undo_all_opens_the_row_once_the_user_deleted_the_linked_task() {
    let fakes = connected_fakes();
    fakes.model.proposal(Ok(task_proposal()));
    let services = services_over(&fakes).await;
    let linked = applied_with_a_linked_task(&fakes, &services).await;
    assert_eq!(services.mail_run_acts.undo("m1").await.unwrap(), UndoOutcome::Linked);
    services.tasks.delete_task(linked).await.unwrap();
    // The Task is hidden and its delete waits for the Sync.
    assert!(fakes.store.pending_changes().unwrap().iter().any(|c| c.change == Change::Delete));

    let undone = services.mail_run_acts.undo("m1").await.unwrap();

    assert_eq!(undone, UndoOutcome::Undone);
    assert!(fakes.store.acts().unwrap().is_empty());
    assert_eq!(row(&services, "m1").await.closed_as, None);
}
