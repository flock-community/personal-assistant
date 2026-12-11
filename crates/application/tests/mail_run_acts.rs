//! ADR 0076: a Mail Inbox Run Report offers Task and Waiting-for next to Archive, and Apply makes the Tasks the user
//! ticked and Undo all removes them. Archive keeps its own Approval (ADR 0066); the Tasks need none.
//!
//! The fake clock stands on Thursday 2026-09-24 and the fake mail m1 is dated Tuesday 2026-09-22.

use std::sync::Arc;

use chrono::NaiveDate;
use pa_application::port::inbound::{
    ApplyOutcome, HarnessSave, HarnessSettings as _, InboxReport, InboxRow, MailAct, MailActOutcome,
    MailActs as _, MailInboxRuns as _, MailRunActs as _, ProposedTask, Tasks as _, UndoOutcome,
};
use pa_application::port::outbound::{MailInboxRunStore, StoreError};
use pa_application::service::Services;
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_domain::connector::ApprovalChoice;
use pa_domain::context::TokenCounter;
use pa_domain::mail::{InboxRowClosed, InboxRowState, MailProposal, ProposedAct, VerdictReply};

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
}

#[tokio::test]
async fn a_partial_apply_removes_the_tasks_it_made_and_leaves_the_row_open() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let services = services_over(&fakes).await;
    run(&services).await;
    let acts = pa_application::service::MailRunActService::new(
        services.tasks.clone(),
        Arc::new(FailingSecondAct {
            inner: fakes.store.clone(),
            added: Default::default(),
            slow_acts: false,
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
        Arc::new(FailingSecondAct {
            inner: fakes.store.clone(),
            added: std::sync::atomic::AtomicUsize::new(100),
            slow_acts: true,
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
        Arc::new(FailingSecondAct {
            inner: fakes.store.clone(),
            added: std::sync::atomic::AtomicUsize::new(100),
            slow_acts: true,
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
