//! Mail assist (ADR 0038): the summary and the verdict of a mail, asked once and stored.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Utc};
use pa_application::port::inbound::{
    Approvals as _, HarnessSave, HarnessSettings as _, MailAssist as _, MailAssistError,
    MailAssistUnavailable, MailDraft, MailSearch, MailSummary, SendMessages, SendOutcome, SessionMail,
    Sessions, StoredAssist,
};
use pa_application::port::outbound::{Clock, MailAssistStore, ModelError};
use pa_application::service::{Ports, Services};
use pa_application::settings::Settings;
use pa_application::testing::{Answer, Fakes, StubConnector};
use pa_domain::connector::{ApprovalChoice, ToolExchange};
use pa_domain::context::TokenCounter;
use pa_domain::mail::{
    AuthResult, MailAssistEntry, MailAssistFailure, MailAssistKind, MailAssistOrigin, MailAssistRun,
    MailFailureCause, MailRunOutcome, VerdictReply,
};
use pa_domain::model::{MessageId, SessionId, UserMessage};

fn estimate(text: &str) -> usize {
    (text.encode_utf16().count() * 2).div_ceil(7)
}

fn services(fakes: &Fakes) -> Services {
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    Services::new(fakes.ports(), Settings::default(), tokens).expect("valid Connectors")
}

fn get_message_calls(fakes: &Fakes) -> usize {
    fakes.gmail.as_ref().unwrap().calls().iter().filter(|(tool, _)| tool == "get_message").count()
}

#[tokio::test]
async fn a_summary_is_written_once_and_then_served_from_the_store() {
    let fakes = Fakes::new().with_gmail();
    let services = services(&fakes);

    let first = services.mail_assist.summary("m1").await.unwrap();
    let second = services.mail_assist.summary("m1").await.unwrap();

    assert_eq!((first.as_deref(), second.as_deref()), (Some("Mail summary."), Some("Mail summary.")));
    assert_eq!(fakes.model.mail_prompts.lock().unwrap().len(), 1);
    assert_eq!(get_message_calls(&fakes), 1);
    let row = fakes.store.find("m1", MailAssistKind::Summary).unwrap().unwrap();
    assert_eq!((row.thread_id.as_str(), row.model.as_deref()), ("t-m1", Some("test-model")));
    assert_eq!(row.created_at, row.updated_at);
}

#[tokio::test]
async fn a_verdict_is_given_once_and_then_served_from_the_store_with_the_auth_result_of_the_google_header() {
    let fakes = Fakes::new().with_gmail();
    fakes.model.verdict(Ok(VerdictReply {
        spam_or_phishing: true,
        assistant_instructions: false,
        reason: "A bulk offer.".into(),
    }));
    let services = services(&fakes);

    let first = services.mail_assist.verdict("m1").await.unwrap().unwrap();
    let second = services.mail_assist.verdict("m1").await.unwrap().unwrap();

    assert_eq!(first, second);
    assert_eq!(
        (first.spam_or_phishing, first.assistant_instructions, first.auth, first.reason.as_str()),
        (true, false, AuthResult::Pass, "A bulk offer.")
    );
    assert_eq!(first.auth_domain.as_deref(), Some("example.com"));
    assert_eq!(fakes.model.mail_prompts.lock().unwrap().len(), 1);
    assert_eq!(get_message_calls(&fakes), 1);
    assert_eq!(fakes.store.count(MailAssistKind::Verdict).unwrap(), 1);
}

#[tokio::test]
async fn a_stored_verdict_that_does_not_parse_counts_as_a_miss() {
    let fakes = Fakes::new().with_gmail();
    let services = services(&fakes);
    services.mail_assist.verdict("m1").await.unwrap();
    let mut row = fakes.store.find("m1", MailAssistKind::Verdict).unwrap().unwrap();
    row.body = "not json".into();
    fakes.store.save(&row).unwrap();

    assert!(services.mail_assist.verdict("m1").await.unwrap().is_some());

    assert_eq!(fakes.model.mail_prompts.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn the_model_gets_the_mail_only_inside_the_markers() {
    let fakes = Fakes::new().with_gmail();
    let services = services(&fakes);

    services.mail_assist.summary("m1").await.unwrap();

    let prompts = fakes.model.mail_prompts.lock().unwrap();
    assert!(prompts[0].mail.starts_with("Result of gmail get_message."));
    let (before, inside) = prompts[0].mail.split_once("<connector-data>").unwrap();
    assert!(!before.contains("See you at 14:00"));
    assert!(inside.contains("See you at 14:00"));
    assert!(!prompts[0].instruction.contains("See you at 14:00"));
}

#[tokio::test]
async fn a_malformed_model_reply_is_unavailable_model_and_nothing_is_stored() {
    let fakes = Fakes::new().with_gmail();
    fakes.model.verdict(Err(ModelError::Failed("the model's verdict does not parse".into())));
    fakes.model.mail_summary(Err(ModelError::UnparseableExtraction));
    let services = services(&fakes);

    let verdict = services.mail_assist.verdict("m1").await;
    let summary = services.mail_assist.summary("m1").await;

    assert!(matches!(verdict, Err(MailAssistError::Unavailable(MailAssistUnavailable::Model))));
    assert!(matches!(summary, Err(MailAssistError::Unavailable(MailAssistUnavailable::Model))));
    assert!(fakes.store.all().unwrap().is_empty());
}

#[tokio::test]
async fn a_mail_the_window_cannot_hold_even_cut_is_no_room_and_makes_no_model_call() {
    let fakes = Fakes::new().with_gmail();
    let mut settings = Settings::default();
    settings.budget.window = settings.budget.reply + 10;
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let services = Services::new(fakes.ports(), settings, tokens).unwrap();

    let summary = services.mail_assist.summary("m1").await;
    let revision = services.mail_assist.draft_revision("m1", None, None).await;

    assert!(matches!(summary, Err(MailAssistError::Unavailable(MailAssistUnavailable::NoRoom))));
    assert!(matches!(revision, Err(MailAssistError::Unavailable(MailAssistUnavailable::NoRoom))));
    assert!(fakes.model.mail_prompts.lock().unwrap().is_empty());
    assert!(fakes.store.all().unwrap().is_empty());
}

#[tokio::test]
async fn the_stored_parts_are_read_without_a_mailbox_or_model_call_with_the_draft_kept_until_its_ttl() {
    let fakes = Fakes::new().with_gmail();
    let services = services(&fakes);
    assert_eq!(
        services.mail_assist.stored("m1").await.unwrap(),
        StoredAssist {
            summary: None,
            verdict: None,
            draft: None,
            proposal: None,
            summary_failure: None,
            verdict_failure: None
        }
    );
    services.mail_assist.summary("m1").await.unwrap();
    let verdict = services.mail_assist.verdict("m1").await.unwrap();
    services.mail_assist.save_draft("m1", "Dear Anna").await.unwrap();
    let (prompts, reads) = (fakes.model.mail_prompts.lock().unwrap().len(), get_message_calls(&fakes));

    let stored = services.mail_assist.stored("m1").await.unwrap();

    assert_eq!((stored.summary.as_deref(), stored.verdict), (Some("Mail summary."), verdict));
    let row = fakes.store.find("m1", MailAssistKind::Draft).unwrap().unwrap();
    assert_eq!(
        stored.draft,
        Some(MailDraft { body: "Dear Anna".into(), kept_until: row.updated_at + Duration::days(60) })
    );
    assert_eq!((fakes.model.mail_prompts.lock().unwrap().len(), get_message_calls(&fakes)), (prompts, reads));
}

#[tokio::test]
async fn a_revision_sends_the_draft_in_its_own_block_and_the_instruction_after_it_and_stores_nothing() {
    let fakes = Fakes::new().with_gmail();
    let services = services(&fakes);

    let revision =
        services.mail_assist.draft_revision("m1", Some("Yes, 14:00 works."), Some("Make it warmer")).await;

    assert_eq!(revision.unwrap().as_deref(), Some("Reply draft."));
    let prompts = fakes.model.mail_prompts.lock().unwrap();
    let (mail, rest) = prompts[0].mail.split_once("</connector-data>").unwrap();
    assert!(mail.contains("See you at 14:00"));
    assert!(rest.contains("<user-draft>\nYes, 14:00 works.\n</user-draft>"));
    assert!(rest.ends_with("Make it warmer"));
    assert!(fakes.store.all().unwrap().is_empty());
}

#[tokio::test]
async fn a_draft_takes_the_thread_of_a_stored_row_or_else_of_the_mailbox_and_an_unknown_mail_is_none() {
    let fakes = Fakes::new().with_gmail();
    let services = services(&fakes);
    let stored =
        MailAssistEntry { thread_id: "t-stored".into(), ..row("m9", MailAssistKind::Verdict, Utc::now()) };
    fakes.store.save(&stored).unwrap();

    services.mail_assist.save_draft("m9", "Dear Anna").await.unwrap().unwrap();
    services.mail_assist.save_draft("m2", "Dear Bob").await.unwrap().unwrap();

    let thread = |mail: &str| fakes.store.find(mail, MailAssistKind::Draft).unwrap().unwrap().thread_id;
    assert_eq!((thread("m9"), thread("m2")), ("t-stored".to_string(), "t-m2".to_string()));
    assert_eq!(get_message_calls(&fakes), 1);
    let without_gmail = Fakes::new();
    assert_eq!(self::services(&without_gmail).mail_assist.save_draft("m1", "x").await.unwrap(), None);
}

#[tokio::test]
async fn a_draft_on_a_mailbox_that_does_not_answer_is_unavailable_mailbox() {
    let gmail = StubConnector::with_tools("gmail", Vec::new());
    gmail.fail("get_message");
    let fakes = Fakes::new().with_connector(gmail);

    let result = services(&fakes).mail_assist.save_draft("m1", "Dear Anna").await;

    assert!(matches!(result, Err(MailAssistError::Unavailable(MailAssistUnavailable::Mailbox))));
}

#[tokio::test]
async fn deleting_a_draft_keeps_the_summary() {
    let fakes = Fakes::new().with_gmail();
    let services = services(&fakes);
    services.mail_assist.summary("m1").await.unwrap();
    services.mail_assist.save_draft("m1", "Dear Anna").await.unwrap();

    services.mail_assist.delete_draft("m1").await.unwrap();
    services.mail_assist.delete_draft("m1").await.unwrap();

    assert_eq!(fakes.store.find("m1", MailAssistKind::Draft).unwrap(), None);
    assert!(fakes.store.find("m1", MailAssistKind::Summary).unwrap().is_some());
}

#[tokio::test]
async fn a_mailbox_that_does_not_answer_is_unavailable_mailbox() {
    let gmail = StubConnector::with_tools("gmail", Vec::new());
    gmail.fail("get_message");
    let fakes = Fakes::new().with_connector(gmail);
    let services = services(&fakes);

    let result = services.mail_assist.summary("m1").await;

    assert!(matches!(result, Err(MailAssistError::Unavailable(MailAssistUnavailable::Mailbox))));
    assert!(fakes.store.all().unwrap().is_empty());
}

#[tokio::test]
async fn without_gmail_a_summary_is_none_and_no_model_call_is_made() {
    let fakes = Fakes::new();
    let services = services(&fakes);

    assert_eq!(services.mail_assist.summary("m1").await.unwrap(), None);
    assert!(services.mail_assist.verdict("m1").await.unwrap().is_none());

    assert!(fakes.model.mail_prompts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn deleting_a_mail_removes_its_summary_and_verdict() {
    let fakes = Fakes::new().with_gmail_mails(2);
    let services = services(&fakes);
    services.mail_assist.summary("m1").await.unwrap();
    services.mail_assist.verdict("m1").await.unwrap();
    services.mail_assist.summary("m2").await.unwrap();

    assert_eq!(services.mail_assist.delete_for_mail("m1").unwrap(), 2);

    assert_eq!(fakes.store.all().unwrap().len(), 1);
}

/// A clock the test moves by hours.
struct TestClock(Mutex<DateTime<Utc>>);

impl TestClock {
    fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new("2026-11-01T08:00:00Z".parse().unwrap())))
    }

    fn advance(&self, hours: i64) {
        *self.0.lock().unwrap() += Duration::hours(hours);
    }
}

impl Clock for TestClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}

fn services_on(fakes: &Fakes, clock: &Arc<TestClock>) -> Services {
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let ports = Ports { clock: clock.clone(), ..fakes.ports() };
    Services::new(ports, Settings::default(), tokens).expect("valid Connectors")
}

async fn save_settings(services: &Services, pairs: &[(&str, &str)]) {
    let values: Vec<(String, String)> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    assert!(matches!(services.harness.save(&values).await.unwrap(), HarnessSave::Saved(_)));
}

fn row(mail: &str, kind: MailAssistKind, updated: DateTime<Utc>) -> MailAssistEntry {
    MailAssistEntry {
        mail_id: mail.into(),
        thread_id: format!("t-{mail}"),
        kind,
        body: format!("{kind:?} of {mail}", kind = kind.name()),
        model: None,
        origin: Some(MailAssistOrigin::User),
        created_at: updated,
        updated_at: updated,
    }
}

fn ids(fakes: &Fakes, kind: MailAssistKind) -> Vec<String> {
    let mut ids: Vec<String> =
        fakes.store.all().unwrap().into_iter().filter(|e| e.kind == kind).map(|e| e.mail_id).collect();
    ids.sort();
    ids
}

fn searches(fakes: &Fakes) -> usize {
    fakes.gmail.as_ref().unwrap().calls().iter().filter(|(tool, _)| tool == "search_messages").count()
}

async fn send(services: &Services, text: &str) -> pa_domain::model::SessionId {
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
    let SendOutcome::Accepted { session_id, .. } = outcome else { panic!("not accepted") };
    session_id
}

#[tokio::test]
async fn the_sweeper_deletes_rows_past_their_ttl_for_every_kind() {
    let fakes = Fakes::new().with_gmail_mails(0);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    let now = clock.now();
    for (kind, ttl_days) in
        [(MailAssistKind::Summary, 14), (MailAssistKind::Verdict, 30), (MailAssistKind::Draft, 60)]
    {
        fakes.store.save(&row("old", kind, now - Duration::days(ttl_days + 1))).unwrap();
        fakes.store.save(&row("fresh", kind, now - Duration::days(ttl_days - 1))).unwrap();
    }

    services.mail_assist.wake().await;

    for kind in [MailAssistKind::Summary, MailAssistKind::Verdict, MailAssistKind::Draft] {
        assert_eq!(ids(&fakes, kind), ["fresh"], "{}", kind.name());
    }
    assert_eq!(fakes.store.last_run("sweep").unwrap(), Some(now));
}

#[tokio::test]
async fn the_sweeper_deletes_the_oldest_summaries_and_verdicts_over_their_cap() {
    let fakes = Fakes::new().with_gmail_mails(0);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.summary.cap", "2"), ("mail_assist.verdict.cap", "1")]).await;
    let now = clock.now();
    for (mail, hours) in [("a", 3), ("b", 1), ("c", 2), ("d", 4)] {
        fakes.store.save(&row(mail, MailAssistKind::Summary, now - Duration::hours(hours))).unwrap();
    }
    for (mail, hours) in [("a", 5), ("b", 1)] {
        fakes.store.save(&row(mail, MailAssistKind::Verdict, now - Duration::hours(hours))).unwrap();
    }

    services.mail_assist.wake().await;

    assert_eq!(ids(&fakes, MailAssistKind::Summary), ["b", "c"]);
    assert_eq!(ids(&fakes, MailAssistKind::Verdict), ["b"]);
}

#[tokio::test]
async fn the_sweeper_never_deletes_a_draft_for_the_cap_also_after_the_cap_is_lowered() {
    let fakes = Fakes::new().with_gmail_mails(0);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    for mail in ["a", "b", "c"] {
        services.mail_assist.save_draft(mail, "Dear Anna").await.unwrap();
    }
    save_settings(&services, &[("mail_assist.draft.cap", "1")]).await;

    services.mail_assist.wake().await;
    clock.advance(7);
    services.mail_assist.wake().await;

    assert_eq!(ids(&fakes, MailAssistKind::Draft), ["a", "b", "c"]);
}

#[tokio::test]
async fn a_draft_past_its_ttl_is_deleted() {
    let fakes = Fakes::new().with_gmail_mails(0);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    services.mail_assist.save_draft("old", "Dear Anna").await.unwrap();
    clock.advance(24 * 61);

    services.mail_assist.wake().await;

    assert!(ids(&fakes, MailAssistKind::Draft).is_empty());
}

#[tokio::test]
async fn a_new_draft_at_the_cap_is_refused_and_an_existing_one_is_replaced() {
    let fakes = Fakes::new().with_gmail_mails(0);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.draft.cap", "1")]).await;

    services.mail_assist.save_draft("m1", "first").await.unwrap();
    let refused = services.mail_assist.save_draft("m2", "second").await;
    clock.advance(1);
    services.mail_assist.save_draft("m1", "edited").await.unwrap();

    assert!(matches!(refused, Err(MailAssistError::DraftsFull)));
    let draft = fakes.store.find("m1", MailAssistKind::Draft).unwrap().unwrap();
    assert_eq!((draft.body.as_str(), draft.model), ("edited", None));
    assert!(draft.updated_at > draft.created_at);
    assert_eq!(fakes.store.count(MailAssistKind::Draft).unwrap(), 1);
}

#[tokio::test]
async fn a_wake_inside_the_sweep_gate_does_nothing_also_after_a_restart() {
    let fakes = Fakes::new().with_gmail_mails(0);
    let clock = TestClock::new();
    services_on(&fakes, &clock).mail_assist.wake().await;
    let old = clock.now() - Duration::days(15);
    fakes.store.save(&row("old", MailAssistKind::Summary, old)).unwrap();
    clock.advance(5);

    let restarted = services_on(&fakes, &clock);
    restarted.mail_assist.wake().await;
    assert_eq!(ids(&fakes, MailAssistKind::Summary), ["old"]);

    clock.advance(2);
    restarted.mail_assist.wake().await;
    assert!(ids(&fakes, MailAssistKind::Summary).is_empty());
}

#[tokio::test]
async fn the_prefetch_handles_only_inbox_mails_without_a_summary_or_verdict_and_at_most_the_maximum() {
    let fakes = Fakes::new().with_gmail_mails(40);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.prefetch", "true"), ("mail_assist.prefetch_max_mails", "3")])
        .await;
    let now = clock.now();
    fakes.store.save(&row("m1", MailAssistKind::Summary, now)).unwrap();
    fakes.store.save(&MailAssistEntry {
        body: r#"{"spamOrPhishing":false,"assistantInstructions":false,"auth":"missing","authDomain":null,"reason":"ok"}"#
            .into(),
        ..row("m1", MailAssistKind::Verdict, now)
    })
    .unwrap();

    services.mail_assist.wake().await;

    assert_eq!(ids(&fakes, MailAssistKind::Summary), ["m1", "m2", "m3", "m4"]);
    assert_eq!(ids(&fakes, MailAssistKind::Verdict), ["m1", "m2", "m3", "m4"]);
    let read: Vec<String> = fakes
        .gmail
        .as_ref()
        .unwrap()
        .calls()
        .into_iter()
        .filter(|(tool, _)| tool == "get_message")
        .map(|(_, arguments)| arguments)
        .collect();
    assert_eq!(read.len(), 3);
    assert!(!read.iter().any(|a| a.contains("\"m1\"")));
    assert_eq!(fakes.store.last_run("prefetch").unwrap(), Some(now));
}

#[tokio::test]
async fn a_prefetch_inside_its_gate_does_nothing() {
    let fakes = Fakes::new().with_gmail_mails(40);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.prefetch", "true"), ("mail_assist.prefetch_max_mails", "1")])
        .await;
    services.mail_assist.wake().await;
    clock.advance(0);

    services.mail_assist.wake().await;

    assert_eq!(ids(&fakes, MailAssistKind::Summary), ["m1"]);
    clock.advance(2);
    services.mail_assist.wake().await;
    assert_eq!(ids(&fakes, MailAssistKind::Summary), ["m1", "m2"]);
}

#[tokio::test]
async fn the_prefetch_yields_to_a_turn_that_starts_mid_run_and_stores_nothing_from_the_cancelled_call() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let clock = TestClock::new();
    let services = Arc::new(services_on(&fakes, &clock));
    save_settings(&services, &[("mail_assist.prefetch", "true")]).await;
    let summary = fakes.model.hold_next_mail_summary();
    let wake = tokio::spawn({
        let services = services.clone();
        async move { services.mail_assist.wake().await }
    });
    summary.started.notified().await;
    let turn = fakes.model.hold_next_turn();

    let session = send(&services, "hi").await;
    turn.started.notified().await;
    wake.await.unwrap();

    assert!(fakes.store.all().unwrap().is_empty());
    assert_eq!(fakes.store.last_run("prefetch").unwrap(), None);
    turn.released.notify_one();
    services.replies.idle(&session).await;
    use pa_application::port::inbound::Sessions as _;
    let view = services.sessions.get(&session).await.unwrap().unwrap();
    assert_eq!(view.session.messages.len(), 2);
}

#[tokio::test]
async fn the_prefetch_does_not_start_while_a_turn_runs() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.prefetch", "true")]).await;
    let turn = fakes.model.hold_next_turn();
    let session = send(&services, "hi").await;
    turn.started.notified().await;

    services.mail_assist.wake().await;

    assert_eq!(searches(&fakes), 0);
    assert_eq!(fakes.store.last_run("prefetch").unwrap(), None);
    turn.released.notify_one();
    services.replies.idle(&session).await;
}

#[tokio::test]
async fn the_prefetch_is_skipped_while_the_model_server_has_no_memory() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.prefetch", "true")]).await;
    fakes.model.reply(Err(ModelError::OutOfMemory { model: None, model_gb: None, ceiling_gb: None }));
    let session = send(&services, "hi").await;
    services.replies.idle(&session).await;
    assert!(services.memory.refused());

    services.mail_assist.wake().await;

    assert_eq!(searches(&fakes), 0);
}

#[tokio::test]
async fn a_prefetch_the_model_server_refuses_for_memory_on_its_last_mail_does_not_count_as_run() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.prefetch", "true")]).await;
    fakes.model.mail_summary(Err(ModelError::OutOfMemory { model: None, model_gb: None, ceiling_gb: None }));

    services.mail_assist.wake().await;

    assert!(services.memory.refused());
    assert_eq!(fakes.store.last_run("prefetch").unwrap(), None);
}

#[tokio::test]
async fn the_prefetch_does_nothing_while_it_is_off_which_it_is_by_default_and_the_sweeper_still_runs() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    fakes.store.save(&row("old", MailAssistKind::Summary, clock.now() - Duration::days(15))).unwrap();

    services.mail_assist.wake().await;

    assert_eq!(searches(&fakes), 0);
    assert!(fakes.model.mail_prompts.lock().unwrap().is_empty());
    assert_eq!(fakes.store.last_run("prefetch").unwrap(), None);
    assert!(fakes.store.all().unwrap().is_empty());
    assert_eq!(fakes.store.last_run("sweep").unwrap(), Some(clock.now()));
}

#[tokio::test]
async fn a_prefetch_switched_on_by_a_saved_setting_runs_at_the_next_wake_and_off_again_stops_it() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.prefetch", "true"), ("mail_assist.prefetch_max_mails", "1")])
        .await;

    services.mail_assist.wake().await;
    assert_eq!(ids(&fakes, MailAssistKind::Summary), ["m1"]);

    save_settings(&services, &[("mail_assist.prefetch", "false")]).await;
    clock.advance(2);
    services.mail_assist.wake().await;
    assert_eq!(ids(&fakes, MailAssistKind::Summary), ["m1"]);
}

#[tokio::test]
async fn a_saved_setting_applies_at_the_next_wake() {
    let fakes = Fakes::new().with_gmail_mails(5);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.prefetch", "true"), ("mail_assist.prefetch_max_mails", "1")])
        .await;

    services.mail_assist.wake().await;

    assert_eq!(ids(&fakes, MailAssistKind::Summary), ["m1"]);
}

#[tokio::test]
async fn without_gmail_a_wake_does_nothing_and_fails_nothing() {
    let fakes = Fakes::new();
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);

    services.mail_assist.wake().await;

    assert!(fakes.store.all().unwrap().is_empty());
    assert_eq!(
        (fakes.store.last_run("sweep").unwrap(), fakes.store.last_run("prefetch").unwrap()),
        (None, None)
    );
}

/// What the user asked about a mail is stored for every account, so it also goes at its time without Gmail.
#[tokio::test]
async fn with_only_another_mail_account_the_sweeper_runs_and_the_drafts_are_listed() {
    let work = StubConnector::with_tools("mail-work", Vec::new());
    *work.result.lock().unwrap() = Some(r#"{"id":"mail-work_1-a","subject":"Hi"}"#.into());
    let fakes = Fakes::new().with_connector(work);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    fakes.store.save(&row("mail-work_1-a", MailAssistKind::Draft, clock.now())).unwrap();

    services.mail_assist.wake().await;

    assert_eq!(fakes.store.last_run("sweep").unwrap(), Some(clock.now()));
    let drafts = services.mail_assist.drafts(None).await.unwrap();
    assert_eq!(
        (drafts.messages[0].id.as_str(), drafts.messages[0].subject.as_str()),
        ("mail-work_1-a", "Hi")
    );
}

#[test]
fn the_wake_interval_is_never_less_than_a_minute_also_for_a_configured_zero() {
    let fakes = Fakes::new().with_gmail_mails(0);
    let clock = TestClock::new();
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let mut settings = Settings::default();
    settings.mail_assist.wake_minutes = 0;
    let services = Services::new(Ports { clock, ..fakes.ports() }, settings, tokens).unwrap();

    assert_eq!(services.mail_assist.wake_minutes(), 1);
}

#[tokio::test]
async fn the_audit_export_contains_the_mail_assist_rows() {
    let fakes = Fakes::new().with_gmail();
    let services = services(&fakes);
    services.mail_assist.summary("m1").await.unwrap();

    let pages = services.sessions.audit().await.unwrap();

    let page = pages.iter().find(|p| p.title == "Mail assist").expect("a Mail assist page");
    assert!(page.markdown.contains("m1 · thread t-m1 · summary · asked by the user · test-model"));
    assert!(page.markdown.contains("> Mail summary."));
}

#[tokio::test]
async fn a_prefetch_limit_of_zero_from_the_configuration_takes_no_mail() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let clock = TestClock::new();
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let mut settings = Settings::default();
    settings.mail_assist.prefetch = true;
    settings.mail_assist.prefetch_max_mails = 0;
    let services = Services::new(Ports { clock, ..fakes.ports() }, settings, tokens).unwrap();

    services.mail_assist.wake().await;

    assert!(fakes.model.mail_prompts.lock().unwrap().is_empty());
    assert!(fakes.store.all().unwrap().is_empty());
}

async fn say(services: &Services, session: &SessionId, text: &str) {
    let message = UserMessage::new(MessageId::mint(), "2026-11-01T09:00:00Z".parse().unwrap(), text);
    let command = SendMessages {
        session_id: Some(session.clone()),
        client_group_ref: None,
        messages: vec![message],
        attached: Default::default(),
    };
    assert!(matches!(services.sessions.send(command).await.unwrap(), SendOutcome::Accepted { .. }));
    services.replies.idle(session).await;
}

/// The exchange of the mail attached to the Session.
fn attached(fakes: &Fakes, session: &SessionId) -> ToolExchange {
    use pa_application::port::outbound::SessionRepository as _;
    let mut exchanges: Vec<ToolExchange> = fakes
        .store
        .exchanges(session)
        .unwrap()
        .into_values()
        .flatten()
        .map(|e| e.exchange)
        .filter(|e| e.call.name.ends_with("_get_message"))
        .collect();
    assert_eq!(exchanges.len(), 1);
    exchanges.remove(0)
}

fn no_sessions(fakes: &Fakes) -> bool {
    pa_application::port::outbound::SessionRepository::all(&*fakes.store).unwrap().is_empty()
}

#[tokio::test]
async fn discuss_opens_a_session_with_the_draft_and_the_mail_on_its_opening_message_and_no_extraction() {
    let fakes = Fakes::new().with_gmail();
    let services = services(&fakes);
    services.mail_assist.save_draft("m1", "Yes, 14:00 works.").await.unwrap();

    let id = services.mail_assist.discuss("m1").await.unwrap().unwrap();

    let view = services.sessions.get(&id).await.unwrap().unwrap();
    assert_eq!(view.mail, Some(SessionMail { mail_id: Some("m1".into()) }));
    let texts: Vec<&str> = view.session.messages.iter().map(|m| m.text()).collect();
    assert_eq!(
        texts,
        [
            "I've attached a mail from your inbox. I can't send mail or save drafts in Gmail; to keep a reply I write, press Use as draft under it. What would you like to do with it?"
        ]
    );
    let exchange = attached(&fakes, &id);
    assert_eq!(
        (exchange.call.name.as_str(), exchange.call.arguments.as_str()),
        ("gmail_get_message", r#"{"id":"m1"}"#)
    );
    assert!(exchange.connector_content);
    let (draft, mail) = exchange.result.split_once("</user-draft>").unwrap();
    assert!(draft.contains("<user-draft>\nYes, 14:00 works.\n"));
    assert!(mail.split_once("<connector-data>").unwrap().1.contains("See you at 14:00"));
    assert!(
        pa_application::port::outbound::SessionRepository::pending_extractions(&*fakes.store)
            .unwrap()
            .is_empty()
    );
    assert!(services.sessions.list().await.unwrap().is_empty());
    assert!(fakes.model.mail_prompts.lock().unwrap().is_empty());

    say(&services, &id, "Draft a short reply").await;

    assert_eq!(services.sessions.list().await.unwrap().len(), 1);
    let context = fakes.model.last_turn().context;
    let first = context.messages[0].as_exchange().expect("the attached mail comes first");
    assert_eq!(first.exchange, exchange);
}

#[tokio::test]
async fn discuss_without_gmail_opens_nothing_and_a_mailbox_that_does_not_answer_is_unavailable() {
    let without_gmail = Fakes::new();
    assert_eq!(services(&without_gmail).mail_assist.discuss("m1").await.unwrap(), None);
    let gmail = StubConnector::with_tools("gmail", Vec::new());
    gmail.fail("get_message");
    let failing = Fakes::new().with_connector(gmail);

    let result = services(&failing).mail_assist.discuss("m1").await;

    assert!(matches!(result, Err(MailAssistError::Unavailable(MailAssistUnavailable::Mailbox))));
    assert!(no_sessions(&without_gmail) && no_sessions(&failing));
}

#[tokio::test]
async fn a_mail_session_the_user_never_wrote_in_can_be_closed() {
    let fakes = Fakes::new().with_gmail();
    let services = services(&fakes);
    let id = services.mail_assist.discuss("m1").await.unwrap().unwrap();

    let closed = services.sessions.close(&id).await.unwrap().unwrap();

    assert!(closed.session.closed_at.is_some());
    assert!(closed.mail.is_some());
}

#[tokio::test]
async fn removing_the_mail_blanks_it_keeps_the_replies_and_lets_the_model_change_tasks_without_asking() {
    let fakes = Fakes::new().with_gmail();
    let services = services(&fakes);
    let id = services.mail_assist.discuss("m1").await.unwrap().unwrap();
    fakes.model.answer(Answer::Call("create_task".into(), r#"{"title":"Call Anna"}"#.into()));
    fakes.model.answer(Answer::Text("Not added.".into()));
    say(&services, &id, "Add a task to call Anna").await;
    let asked = services.approvals.pending().await.unwrap().remove(0);
    assert_eq!(asked.tool, "create_task");
    services.approvals.answer(asked.id, ApprovalChoice::Deny, None, None).await.unwrap();
    services.replies.all_idle().await;
    assert!(fakes.model.last_told().starts_with("The user declined"));

    let view = services.sessions.remove_mail(&id).await.unwrap().unwrap();

    assert_eq!(view.mail, Some(SessionMail { mail_id: None }));
    assert_eq!(view.session.messages.len(), 3);
    let exchange = attached(&fakes, &id);
    assert_eq!((exchange.result.as_str(), exchange.call.arguments.as_str()), ("", "{}"));
    assert!(!exchange.connector_content);
    fakes.model.answer(Answer::Call("create_task".into(), r#"{"title":"Call Anna"}"#.into()));
    fakes.model.answer(Answer::Text("Added.".into()));
    say(&services, &id, "Add it now").await;
    assert!(fakes.model.last_told().starts_with("Added"));
}

#[tokio::test]
async fn removing_the_mail_from_a_session_without_one_is_none() {
    let fakes = Fakes::new().with_gmail();
    let services = services(&fakes);
    let plain = send(&services, "hi").await;
    services.replies.idle(&plain).await;

    assert_eq!(services.sessions.remove_mail(&plain).await.unwrap(), None);
    assert_eq!(services.sessions.remove_mail(&SessionId::mint()).await.unwrap(), None);
}

#[tokio::test]
async fn the_sweeper_blanks_the_mail_of_old_sessions_the_user_never_wrote_in_and_no_other() {
    let fakes = Fakes::new().with_gmail();
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    let unused = services.mail_assist.discuss("m1").await.unwrap().unwrap();
    let used = services.mail_assist.discuss("m1").await.unwrap().unwrap();
    say(&services, &used, "What does Anna want?").await;
    clock.advance(24 * 15);
    let fresh = services.mail_assist.discuss("m1").await.unwrap().unwrap();

    services.mail_assist.wake().await;

    for (id, mail_id) in [(&unused, None), (&used, Some("m1")), (&fresh, Some("m1"))] {
        let view = services.sessions.get(id).await.unwrap().unwrap();
        assert_eq!(view.mail.unwrap().mail_id.as_deref(), mail_id);
    }
    assert!(!attached(&fakes, &unused).connector_content);
}

#[tokio::test]
async fn switched_off_it_writes_nothing_new_serves_what_is_kept_and_skips_the_prefetch() {
    let fakes = Fakes::new().with_gmail_mails(5);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    fakes.store.save(&row("m1", MailAssistKind::Summary, clock.now())).unwrap();
    save_settings(&services, &[("mail_assist.prefetch", "true"), ("mail_assist.enabled", "false")]).await;

    let kept = services.mail_assist.summary("m1").await.unwrap();
    let refused = services.mail_assist.summary("m2").await;
    let draft = services.mail_assist.draft_revision("m2", None, None).await;
    services.mail_assist.wake().await;

    assert!(kept.is_some());
    assert!(matches!(refused, Err(MailAssistError::Unavailable(MailAssistUnavailable::Off))));
    assert!(matches!(draft, Err(MailAssistError::Unavailable(MailAssistUnavailable::Off))));
    assert_eq!(ids(&fakes, MailAssistKind::Summary), ["m1"]);
    assert!(fakes.model.mail_prompts.lock().unwrap().is_empty());
}

/// ADR 0069: Mail assist off "summarises, checks and drafts nothing new, and the prefetch does not run", live. A
/// prefetch that runs when the user switches it off stops at the next mail, as it does for a turn.
#[tokio::test]
async fn switched_off_while_a_prefetch_runs_the_prefetch_stops_and_summarises_no_further_mail() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let clock = TestClock::new();
    let services = Arc::new(services_on(&fakes, &clock));
    save_settings(&services, &[("mail_assist.prefetch", "true")]).await;
    let summary = fakes.model.hold_next_mail_summary();
    let wake = tokio::spawn({
        let services = services.clone();
        async move { services.mail_assist.wake().await }
    });
    summary.started.notified().await;

    save_settings(&services, &[("mail_assist.enabled", "false")]).await;
    summary.released.notify_one();
    wake.await.unwrap();

    let summarised = ids(&fakes, MailAssistKind::Summary);
    assert!(
        !summarised.iter().any(|id| id == "m2" || id == "m3"),
        "summarised after the switch went off: {summarised:?}"
    );
    let [run] = runs(&fakes, "prefetch").try_into().unwrap();
    assert_eq!((run.outcome, run.handled, run.skipped), (MailRunOutcome::Stopped, 1, 0));
}

fn runs(fakes: &Fakes, task: &str) -> Vec<MailAssistRun> {
    fakes.store.run_log().unwrap().into_iter().filter(|r| r.task == task).collect()
}

#[tokio::test]
async fn a_sweep_logs_one_done_run_with_the_rows_it_deleted_and_the_sessions_it_blanked() {
    let fakes = Fakes::new().with_gmail();
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    services.mail_assist.discuss("m1").await.unwrap().unwrap();
    clock.advance(24 * 15);
    let now = clock.now();
    fakes.store.save(&row("old", MailAssistKind::Summary, now - Duration::days(15))).unwrap();
    fakes.store.save(&row("old", MailAssistKind::Verdict, now - Duration::days(31))).unwrap();

    services.mail_assist.wake().await;

    assert_eq!(
        runs(&fakes, "sweep"),
        [MailAssistRun {
            task: "sweep".into(),
            started_at: now,
            ended_at: now,
            outcome: MailRunOutcome::Done,
            handled: 0,
            skipped: 0,
            deleted: 2,
            blanked: 1,
        }]
    );
    assert!(runs(&fakes, "prefetch").is_empty(), "the prefetch is off");
}

#[tokio::test]
async fn a_wake_inside_both_gates_logs_no_run() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.prefetch", "true")]).await;
    services.mail_assist.wake().await;

    services.mail_assist.wake().await;

    assert_eq!((runs(&fakes, "sweep").len(), runs(&fakes, "prefetch").len()), (1, 1));
}

#[tokio::test]
async fn a_prefetch_that_reaches_its_end_logs_a_done_run_with_the_mails_handled_and_skipped() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.prefetch", "true")]).await;
    fakes.gmail.as_ref().unwrap().fail("get_message");

    services.mail_assist.wake().await;

    let [run] = runs(&fakes, "prefetch").try_into().unwrap();
    assert_eq!(
        (run.outcome, run.handled, run.skipped, run.started_at, run.ended_at),
        (MailRunOutcome::Done, 0, 3, clock.now(), clock.now())
    );
}

#[tokio::test]
async fn a_model_server_that_is_off_ends_the_prefetch_run_after_one_counted_try_and_moves_the_gate() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let clock = TestClock::new();
    let services = prefetching(&fakes, &clock, "3").await;
    for _ in 0..3 {
        fakes.model.mail_summary(Err(ModelError::Failed("down".into())));
        fakes.model.verdict(Err(ModelError::Failed("down".into())));
    }

    services.mail_assist.wake().await;
    services.mail_assist.wake().await;

    assert_eq!(failure(&fakes, "m1", MailAssistKind::Summary).unwrap().tries, 1);
    assert_eq!(fakes.store.failures().unwrap().len(), 1, "one try on one mail");
    let [run] = runs(&fakes, "prefetch").try_into().unwrap();
    assert_eq!((run.outcome, run.handled, run.skipped), (MailRunOutcome::Failed, 0, 1));
    assert_eq!(fakes.store.last_run("prefetch").unwrap(), Some(clock.now()));
}

#[tokio::test]
async fn a_prefetch_stopped_by_a_turn_logs_a_stopped_run_and_does_not_move_the_gate() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let clock = TestClock::new();
    let services = Arc::new(services_on(&fakes, &clock));
    save_settings(&services, &[("mail_assist.prefetch", "true")]).await;
    let summary = fakes.model.hold_next_mail_summary();
    let wake = tokio::spawn({
        let services = services.clone();
        async move { services.mail_assist.wake().await }
    });
    summary.started.notified().await;
    let turn = fakes.model.hold_next_turn();
    let session = send(&services, "hi").await;
    turn.started.notified().await;
    wake.await.unwrap();

    let [run] = runs(&fakes, "prefetch").try_into().unwrap();
    assert_eq!((run.outcome, run.handled, run.skipped), (MailRunOutcome::Stopped, 0, 0));
    assert_eq!(fakes.store.last_run("prefetch").unwrap(), None);
    turn.released.notify_one();
    services.replies.idle(&session).await;
}

#[tokio::test]
async fn a_prefetch_stopped_by_a_memory_refusal_logs_a_refused_run() {
    let fakes = Fakes::new().with_gmail_mails(2);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.prefetch", "true")]).await;
    fakes.model.mail_summary(Err(ModelError::OutOfMemory { model: None, model_gb: None, ceiling_gb: None }));

    services.mail_assist.wake().await;

    let [run] = runs(&fakes, "prefetch").try_into().unwrap();
    assert_eq!((run.outcome, run.handled, run.skipped), (MailRunOutcome::Refused, 0, 1));
    assert_eq!(fakes.store.last_run("prefetch").unwrap(), None);
}

#[tokio::test]
async fn a_prefetch_that_cannot_list_the_inbox_logs_a_mailbox_error_run() {
    let gmail = StubConnector::with_tools("gmail", Vec::new());
    gmail.fail("search_messages");
    let fakes = Fakes::new().with_connector(gmail);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.prefetch", "true")]).await;

    services.mail_assist.wake().await;

    let [run] = runs(&fakes, "prefetch").try_into().unwrap();
    assert_eq!(run.outcome, MailRunOutcome::MailboxError);
    assert_eq!(fakes.store.last_run("prefetch").unwrap(), None);
}

fn done_run(at: DateTime<Utc>) -> MailAssistRun {
    MailAssistRun {
        task: "prefetch".into(),
        started_at: at,
        ended_at: at,
        outcome: MailRunOutcome::Done,
        handled: 0,
        skipped: 0,
        deleted: 0,
        blanked: 0,
    }
}

#[tokio::test]
async fn the_log_keeps_the_newest_500_runs_also_when_prefetches_fail_between_two_sweeps() {
    let gmail = StubConnector::with_tools("gmail", Vec::new());
    gmail.fail("search_messages");
    let fakes = Fakes::new().with_connector(gmail);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.prefetch", "true")]).await;
    fakes.store.record_run("sweep", clock.now()).unwrap();
    let start = clock.now() - Duration::days(30);
    for i in 0..500 {
        fakes.store.log_run(&done_run(start + Duration::minutes(i))).unwrap();
    }

    for _ in 0..3 {
        clock.advance(1);
        services.mail_assist.wake().await;
        let log = fakes.store.run_log().unwrap();
        assert_eq!(log.len(), 500);
        assert_eq!(log.last().unwrap().outcome, MailRunOutcome::MailboxError);
    }
    let log = fakes.store.run_log().unwrap();
    assert_eq!(log[0].started_at, start + Duration::minutes(3));
    assert!(runs(&fakes, "sweep").is_empty(), "no sweep was due");
}

#[tokio::test]
async fn a_sweep_that_fails_logs_a_failed_run_with_the_rows_it_did_delete_and_does_not_move_the_gate() {
    let fakes = Fakes::new().with_gmail_mails(0);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    let now = clock.now();
    fakes.store.save(&row("old", MailAssistKind::Summary, now - Duration::days(15))).unwrap();
    fakes.store.save(&row("old", MailAssistKind::Verdict, now - Duration::days(31))).unwrap();
    fakes.store.fail_record_run();

    services.mail_assist.wake().await;

    let [run] = runs(&fakes, "sweep").try_into().unwrap();
    assert_eq!((run.outcome, run.deleted, run.blanked), (MailRunOutcome::Failed, 2, 0));
    assert!(fakes.store.all().unwrap().is_empty(), "the two rows were removed");
    assert_eq!(fakes.store.last_run("sweep").unwrap(), None);
}

/// A clock that moves on a minute each time it is read.
struct TickingClock(Mutex<DateTime<Utc>>);

impl Clock for TickingClock {
    fn now(&self) -> DateTime<Utc> {
        let mut now = self.0.lock().unwrap();
        *now += Duration::minutes(1);
        *now
    }
}

#[tokio::test]
async fn one_wake_logs_the_sweep_and_then_the_prefetch_and_the_export_lists_them_in_that_order() {
    let fakes = Fakes::new().with_gmail_mails(2);
    let clock = Arc::new(TickingClock(Mutex::new("2026-11-01T08:00:00Z".parse().unwrap())));
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let mut settings = Settings::default();
    settings.mail_assist.prefetch = true;
    let services = Services::new(Ports { clock, ..fakes.ports() }, settings, tokens).unwrap();

    services.mail_assist.wake().await;

    let log = fakes.store.run_log().unwrap();
    assert_eq!(log.iter().map(|r| r.task.as_str()).collect::<Vec<_>>(), ["sweep", "prefetch"]);
    assert!(log[1].started_at >= log[0].ended_at, "the prefetch starts after the sweep ended");
    let pages = services.sessions.audit().await.unwrap();
    let page = &pages.iter().find(|p| p.title == "Mail assist").unwrap().markdown;
    let sweep = page.find("- sweep · ").expect("the sweep is listed");
    let prefetch = page.find("- prefetch · ").expect("the prefetch is listed");
    assert!(sweep < prefetch, "{page}");
    assert!(page.contains(" · done · deleted 0 · blanked 0\n"), "{page}");
    assert!(page.contains(" · done · handled 2 · skipped 0\n"), "{page}");
}

#[tokio::test]
async fn a_row_the_prefetch_wrote_has_the_prefetch_origin_and_a_row_the_user_asked_for_the_user_origin() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.prefetch", "true")]).await;
    services.mail_assist.wake().await;
    services.mail_assist.summary("m9").await.unwrap();
    services.mail_assist.verdict("m9").await.unwrap();
    services.mail_assist.save_draft("m9", "Dear Anna").await.unwrap();

    let origin = |mail: &str, kind| fakes.store.find(mail, kind).unwrap().unwrap().origin;
    assert_eq!(origin("m1", MailAssistKind::Summary), Some(MailAssistOrigin::Prefetch));
    assert_eq!(origin("m1", MailAssistKind::Verdict), Some(MailAssistOrigin::Prefetch));
    assert_eq!(origin("m9", MailAssistKind::Summary), Some(MailAssistOrigin::User));
    assert_eq!(origin("m9", MailAssistKind::Verdict), Some(MailAssistOrigin::User));
    assert_eq!(origin("m9", MailAssistKind::Draft), Some(MailAssistOrigin::User));
}

#[tokio::test]
async fn the_audit_export_lists_the_runs_on_the_mail_assist_page() {
    let fakes = Fakes::new().with_gmail_mails(0);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    services.mail_assist.wake().await;

    let pages = services.sessions.audit().await.unwrap();

    let page = pages.iter().find(|p| p.title == "Mail assist").expect("a Mail assist page");
    assert!(
        page.markdown.contains(
            "- sweep · started 2026-11-01 08:00 · ended 2026-11-01 08:00 · done · deleted 0 · blanked 0\n"
        ),
        "{}",
        page.markdown
    );
}

/// ADR 0066: the one-action proposal is asked on demand, once, outside any Session, with no tools on offer, and is
/// stored as a `triage` row.
#[tokio::test]
async fn a_proposal_is_asked_once_outside_any_session_and_stored_as_triage() {
    use pa_domain::mail::{MailProposal, ProposedAct};
    let fakes = Fakes::new().with_gmail();
    let proposal = MailProposal::new(ProposedAct::Archive, "A receipt; nothing to do.");
    fakes.model.proposal(Ok(proposal.clone()));
    let services = services(&fakes);

    let first = services.mail_assist.propose("m1").await.unwrap();
    let second = services.mail_assist.propose("m1").await.unwrap();

    assert_eq!((first.as_ref(), second.as_ref()), (Some(&proposal), Some(&proposal)));
    let prompts = fakes.model.mail_prompts.lock().unwrap().clone();
    assert_eq!(prompts.len(), 2, "the unchecked mail is checked first, then the proposal is asked");
    assert_eq!(fakes.store.count(MailAssistKind::Verdict).unwrap(), 1);
    assert!(prompts[1].mail.contains("<connector-data>") && prompts[1].mail.contains("See you at 14:00"));
    assert!(fakes.model.turns.lock().unwrap().is_empty(), "no Session turn, so no tools are offered");
    assert!(no_sessions(&fakes));
    assert_eq!(get_message_calls(&fakes), 1);
    let row = fakes.store.find("m1", MailAssistKind::Triage).unwrap().unwrap();
    assert_eq!((row.origin, row.model.as_deref()), (Some(MailAssistOrigin::User), Some("test-model")));
    assert_eq!(services.mail_assist.stored("m1").await.unwrap().proposal, Some(proposal));
    assert!(fakes.gmail.as_ref().unwrap().calls().iter().all(|(tool, _)| tool == "get_message"));
}

/// Decision #31: the proposal follows the rule of the Run. A mail the verdict flags for spam or phishing or for
/// assistant instructions gets no proposal; an unchecked mail is checked first, and the rule applies to that verdict.
#[tokio::test]
async fn a_proposal_is_refused_for_a_flagged_mail_and_an_unchecked_mail_is_checked_first() {
    for (name, spam, instructions) in [("phishing", true, false), ("instructions", false, true)] {
        let stored = Fakes::new().with_gmail();
        stored.model.verdict(Ok(VerdictReply {
            spam_or_phishing: spam,
            assistant_instructions: instructions,
            reason: "x".into(),
        }));
        let checked = services(&stored);
        checked.mail_assist.verdict("m1").await.unwrap();
        assert!(matches!(checked.mail_assist.propose("m1").await, Err(MailAssistError::Flagged)), "{name}");
        assert_eq!(stored.model.mail_prompts.lock().unwrap().len(), 1, "{name}: only the verdict was asked");
        assert_eq!(stored.store.count(MailAssistKind::Triage).unwrap(), 0, "{name}");

        let unchecked = Fakes::new().with_gmail();
        unchecked.model.verdict(Ok(VerdictReply {
            spam_or_phishing: spam,
            assistant_instructions: instructions,
            reason: "x".into(),
        }));
        let fresh = services(&unchecked);
        assert!(matches!(fresh.mail_assist.propose("m1").await, Err(MailAssistError::Flagged)), "{name}");
        assert_eq!(unchecked.model.mail_prompts.lock().unwrap().len(), 1, "{name}: the verdict, no proposal");
        assert_eq!(unchecked.store.count(MailAssistKind::Verdict).unwrap(), 1, "{name}");
        assert_eq!(unchecked.store.count(MailAssistKind::Triage).unwrap(), 0, "{name}");
    }
}

/// Decision #31 for a stored proposal: it is served, here and with the stored parts, only beside a stored verdict that
/// does not flag the mail. A verdict that is missing or expired is asked first; one that flags hides the proposal.
#[tokio::test]
async fn a_stored_proposal_is_served_only_beside_a_verdict_that_does_not_flag_the_mail() {
    let prompts = |fakes: &Fakes| fakes.model.mail_prompts.lock().unwrap().len();

    let fakes = Fakes::new().with_gmail();
    let assist = services(&fakes);
    let proposal = assist.mail_assist.propose("m1").await.unwrap();
    fakes.store.delete("m1", MailAssistKind::Verdict).unwrap();
    assert_eq!(assist.mail_assist.stored("m1").await.unwrap().proposal, None, "no verdict, no proposal");
    assert_eq!(assist.mail_assist.propose("m1").await.unwrap(), proposal);
    assert_eq!(prompts(&fakes), 3, "verdict, proposal, and the verdict again; no second proposal");
    assert_eq!(assist.mail_assist.stored("m1").await.unwrap().proposal, proposal);

    let fakes = Fakes::new().with_gmail();
    let assist = services(&fakes);
    assist.mail_assist.propose("m1").await.unwrap();
    fakes.store.delete("m1", MailAssistKind::Verdict).unwrap();
    fakes.model.verdict(Ok(VerdictReply {
        spam_or_phishing: true,
        assistant_instructions: false,
        reason: "x".into(),
    }));
    assert!(matches!(assist.mail_assist.propose("m1").await, Err(MailAssistError::Flagged)));
    assert_eq!(assist.mail_assist.stored("m1").await.unwrap().proposal, None, "a flagging verdict hides it");
}

#[tokio::test]
async fn a_proposal_is_refused_while_mail_assist_is_off_and_an_unparseable_one_is_not_stored() {
    let fakes = Fakes::new().with_gmail();
    let off = services(&fakes);
    save_settings(&off, &[("mail_assist.enabled", "false")]).await;
    assert!(matches!(
        off.mail_assist.propose("m1").await,
        Err(MailAssistError::Unavailable(MailAssistUnavailable::Off))
    ));

    let fakes = Fakes::new().with_gmail();
    fakes.model.proposal(Err(ModelError::Failed("does not parse".into())));
    let on = services(&fakes);
    assert!(matches!(
        on.mail_assist.propose("m1").await,
        Err(MailAssistError::Unavailable(MailAssistUnavailable::Model))
    ));
    assert_eq!(fakes.store.count(MailAssistKind::Triage).unwrap(), 0);
}

/// A proposal is kept under the summary's cap and TTL, and the prefetch never writes one.
#[tokio::test]
async fn the_sweeper_keeps_proposals_under_the_summary_cap_and_ttl_and_the_prefetch_writes_none() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.summary.cap", "2"), ("mail_assist.prefetch", "true")]).await;
    let now = clock.now();
    fakes.store.save(&row("old", MailAssistKind::Triage, now - Duration::days(15))).unwrap();
    for (mail, hours) in [("a", 3), ("b", 1), ("c", 2)] {
        fakes.store.save(&row(mail, MailAssistKind::Triage, now - Duration::hours(hours))).unwrap();
    }

    services.mail_assist.wake().await;

    assert_eq!(ids(&fakes, MailAssistKind::Triage), ["b", "c"]);
    assert_eq!(ids(&fakes, MailAssistKind::Summary), ["m1", "m2", "m3"], "the prefetch ran");
}

// PER-151: a mail that keeps failing stops taking a prefetch slot, and the user sees why.

fn failure(fakes: &Fakes, mail: &str, kind: MailAssistKind) -> Option<MailAssistFailure> {
    fakes.store.failure(mail, kind).unwrap()
}

async fn prefetching(fakes: &Fakes, clock: &Arc<TestClock>, max_mails: &str) -> Services {
    let services = services_on(fakes, clock);
    save_settings(
        &services,
        &[("mail_assist.prefetch", "true"), ("mail_assist.prefetch_max_mails", max_mails)],
    )
    .await;
    services
}

#[tokio::test]
async fn a_mail_whose_summary_failed_three_runs_takes_no_slot_in_the_fourth_and_the_run_handles_the_next_mail()
 {
    let fakes = Fakes::new().with_gmail_mails(2);
    let clock = TestClock::new();
    let services = prefetching(&fakes, &clock, "1").await;
    services.mail_assist.verdict("m1").await.unwrap();
    for _ in 0..3 {
        fakes.model.mail_summary(Err(ModelError::Failed("down".into())));
        services.mail_assist.wake().await;
        clock.advance(2);
    }
    let counted = failure(&fakes, "m1", MailAssistKind::Summary).unwrap();
    assert_eq!((counted.tries, counted.cause), (3, MailFailureCause::Model));
    assert!(ids(&fakes, MailAssistKind::Summary).is_empty());

    services.mail_assist.wake().await;

    assert_eq!(ids(&fakes, MailAssistKind::Summary), ["m2"]);
    assert_eq!(ids(&fakes, MailAssistKind::Verdict), ["m1", "m2"]);
}

#[tokio::test]
async fn a_prefetch_stopped_by_a_turn_counts_no_try() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let clock = TestClock::new();
    let services = Arc::new(prefetching(&fakes, &clock, "1").await);
    let summary = fakes.model.hold_next_mail_summary();
    let wake = tokio::spawn({
        let services = services.clone();
        async move { services.mail_assist.wake().await }
    });
    summary.started.notified().await;
    let turn = fakes.model.hold_next_turn();
    let session = send(&services, "hi").await;
    turn.started.notified().await;
    wake.await.unwrap();

    assert_eq!(failure(&fakes, "m1", MailAssistKind::Summary), None);
    assert_eq!(failure(&fakes, "m1", MailAssistKind::Verdict), None);
    turn.released.notify_one();
    services.replies.idle(&session).await;
}

#[tokio::test]
async fn a_memory_refusal_counts_no_try() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let clock = TestClock::new();
    let services = prefetching(&fakes, &clock, "1").await;
    fakes.model.mail_summary(Err(ModelError::OutOfMemory { model: None, model_gb: None, ceiling_gb: None }));

    services.mail_assist.wake().await;

    assert!(services.memory.refused());
    assert_eq!(failure(&fakes, "m1", MailAssistKind::Summary), None);
}

#[tokio::test]
async fn a_mailbox_failure_is_kept_to_be_shown_but_counts_no_try_so_the_mail_is_still_picked() {
    let fakes = Fakes::new().with_gmail_mails(2);
    let clock = TestClock::new();
    let services = prefetching(&fakes, &clock, "1").await;
    fakes.gmail.as_ref().unwrap().fail("get_message");
    for _ in 0..4 {
        services.mail_assist.wake().await;
        clock.advance(2);
    }

    for kind in [MailAssistKind::Summary, MailAssistKind::Verdict] {
        let shown = failure(&fakes, "m1", kind).unwrap();
        assert_eq!((shown.tries, shown.cause), (0, MailFailureCause::Mailbox), "{}", kind.name());
    }
    assert_eq!(failure(&fakes, "m2", MailAssistKind::Summary), None);
    fakes.gmail.as_ref().unwrap().fail("no tool");

    services.mail_assist.wake().await;

    assert_eq!(ids(&fakes, MailAssistKind::Summary), ["m1"], "m1 is still picked");
}

#[tokio::test]
async fn a_success_clears_the_count() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let clock = TestClock::new();
    let services = prefetching(&fakes, &clock, "1").await;
    fakes.model.mail_summary(Err(ModelError::Failed("down".into())));
    services.mail_assist.wake().await;
    assert_eq!(failure(&fakes, "m1", MailAssistKind::Summary).unwrap().tries, 1);
    clock.advance(2);

    services.mail_assist.wake().await;

    assert_eq!(failure(&fakes, "m1", MailAssistKind::Summary), None);
    assert_eq!(ids(&fakes, MailAssistKind::Summary), ["m1"]);
}

#[tokio::test]
async fn a_summary_the_user_asks_for_still_tries_after_three_failures_and_its_success_clears_the_count() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let clock = TestClock::new();
    let services = prefetching(&fakes, &clock, "1").await;
    for _ in 0..3 {
        fakes.model.mail_summary(Err(ModelError::Failed("down".into())));
        services.mail_assist.wake().await;
        clock.advance(2);
    }

    let summary = services.mail_assist.summary("m1").await.unwrap();

    assert_eq!(summary.as_deref(), Some("Mail summary."));
    assert_eq!(failure(&fakes, "m1", MailAssistKind::Summary), None);
}

#[tokio::test]
async fn a_mail_too_long_for_the_model_counts_a_try_of_the_summary_and_of_the_verdict() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let mut settings = Settings::default();
    settings.budget.window = settings.budget.reply + 10;
    settings.mail_assist.prefetch = true;
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let services = Services::new(fakes.ports(), settings, tokens).unwrap();

    services.mail_assist.wake().await;

    for kind in [MailAssistKind::Summary, MailAssistKind::Verdict] {
        let counted = failure(&fakes, "m1", kind).unwrap();
        assert_eq!((counted.tries, counted.cause), (1, MailFailureCause::NoRoom), "{}", kind.name());
    }
}

#[tokio::test]
async fn the_stored_parts_carry_the_last_failure_of_the_summary_and_the_verdict() {
    let fakes = Fakes::new().with_gmail();
    let services = services(&fakes);
    fakes.model.mail_summary(Err(ModelError::Failed("down".into())));
    let _ = services.mail_assist.summary("m1").await;

    let stored = services.mail_assist.stored("m1").await.unwrap();

    let shown = stored.summary_failure.unwrap();
    assert_eq!(shown.cause, MailFailureCause::Model);
    assert_eq!(stored.verdict_failure, None);
}

#[tokio::test]
async fn a_failed_read_the_user_starts_is_shown_but_counts_no_try_so_the_prefetch_still_picks_the_mail() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let clock = TestClock::new();
    let services = prefetching(&fakes, &clock, "1").await;
    for _ in 0..3 {
        fakes.model.mail_summary(Err(ModelError::Failed("down".into())));
        fakes.model.verdict(Err(ModelError::Failed("down".into())));
        assert!(services.mail_assist.summary("m1").await.is_err());
        assert!(services.mail_assist.verdict("m1").await.is_err());
    }
    for kind in [MailAssistKind::Summary, MailAssistKind::Verdict] {
        let shown = failure(&fakes, "m1", kind).unwrap();
        assert_eq!((shown.tries, shown.cause), (0, MailFailureCause::Model), "{}", kind.name());
    }

    services.mail_assist.wake().await;

    assert_eq!(ids(&fakes, MailAssistKind::Summary), ["m1"]);
    assert_eq!(ids(&fakes, MailAssistKind::Verdict), ["m1"]);
}

#[tokio::test]
async fn the_sweeper_deletes_failures_past_the_ttl_of_their_kind_so_the_prefetch_tries_the_mail_again() {
    let fakes = Fakes::new().with_gmail_mails(0);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    let now = clock.now();
    for (kind, ttl_days) in [(MailAssistKind::Summary, 14), (MailAssistKind::Verdict, 30)] {
        for (mail, age) in [("old", ttl_days + 1), ("fresh", ttl_days - 1)] {
            fakes
                .store
                .note_failure(mail, kind, MailFailureCause::Model, true, now - Duration::days(age))
                .unwrap();
        }
    }

    services.mail_assist.wake().await;

    for kind in [MailAssistKind::Summary, MailAssistKind::Verdict] {
        assert_eq!(failure(&fakes, "old", kind), None, "{}", kind.name());
        assert!(failure(&fakes, "fresh", kind).is_some(), "{}", kind.name());
    }
}

#[tokio::test]
async fn deleting_a_mail_removes_its_failures() {
    let fakes = Fakes::new().with_gmail();
    let services = services(&fakes);
    fakes
        .store
        .note_failure("m1", MailAssistKind::Summary, MailFailureCause::Model, true, Utc::now())
        .unwrap();

    services.mail_assist.delete_for_mail("m1").unwrap();

    assert_eq!(failure(&fakes, "m1", MailAssistKind::Summary), None);
}

#[tokio::test]
async fn the_audit_export_lists_the_failure_counts_on_the_mail_assist_page() {
    let fakes = Fakes::new().with_gmail_mails(1);
    let clock = TestClock::new();
    let services = prefetching(&fakes, &clock, "1").await;
    fakes.model.mail_summary(Err(ModelError::Failed("down".into())));
    services.mail_assist.wake().await;

    let pages = services.sessions.audit().await.unwrap();

    let page = pages.iter().find(|p| p.title == "Mail assist").expect("a Mail assist page");
    assert!(
        page.markdown.contains("## Failures\n\n- m1 · summary · tries: 1 · model · last "),
        "{}",
        page.markdown
    );
}

#[tokio::test]
async fn the_drafts_are_listed_newest_update_first_25_a_page_with_the_headers_of_their_mail() {
    let fakes = Fakes::new().with_gmail_mails(0);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    for n in 1..=27 {
        services.mail_assist.save_draft(&format!("m{n}"), &format!("Reply {n}")).await.unwrap();
        clock.advance(1);
    }
    services.mail_assist.save_draft("m1", "Dear Anna,\n\n  see you").await.unwrap();
    services.mail_assist.summary("m30").await.unwrap();

    let first = services.mail_assist.drafts(None).await.unwrap();
    let second = services.mail_assist.drafts(first.next.as_deref()).await.unwrap();

    let ids = |page: &MailSearch| page.messages.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
    let mut expected: Vec<String> = vec!["m1".into()];
    expected.extend((4..=27).rev().map(|n| format!("m{n}")));
    assert_eq!(ids(&first), expected);
    assert_eq!(
        (ids(&second), second.next, second.capped),
        (vec!["m3".to_string(), "m2".to_string()], None, false)
    );
    assert_eq!(
        first.messages[0],
        MailSummary {
            id: "m1".into(),
            thread_id: "t-m1".into(),
            from: "Anna <anna@example.com>".into(),
            subject: "Viewing".into(),
            date: "Tue, 22 Sep 2026 09:00:00 +0200".into(),
            snippet: "Dear Anna, see you".into(),
        }
    );
}

#[tokio::test]
async fn a_draft_whose_mail_gmail_does_not_return_is_listed_so_the_user_can_still_discard_it() {
    let fakes = Fakes::new().with_gmail_mails(0);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    services.mail_assist.save_draft("m1", "First").await.unwrap();
    clock.advance(1);
    services.mail_assist.save_draft("m2", "Second").await.unwrap();
    fakes.gmail.as_ref().unwrap().delete("m2");

    let page = services.mail_assist.drafts(None).await.unwrap();

    assert_eq!(
        page.messages,
        vec![
            MailSummary {
                id: "m2".into(),
                thread_id: String::new(),
                from: String::new(),
                subject: "Gmail did not return this mail".into(),
                date: String::new(),
                snippet: "Second".into(),
            },
            MailSummary {
                id: "m1".into(),
                thread_id: "t-m1".into(),
                from: "Anna <anna@example.com>".into(),
                subject: "Viewing".into(),
                date: "Tue, 22 Sep 2026 09:00:00 +0200".into(),
                snippet: "First".into(),
            },
        ]
    );
}

#[tokio::test]
async fn an_after_that_is_not_a_number_lists_the_first_page_and_no_drafts_is_an_empty_page() {
    let fakes = Fakes::new().with_gmail_mails(0);
    let services = services(&fakes);

    assert_eq!(
        services.mail_assist.drafts(Some("nope")).await.unwrap(),
        MailSearch { messages: Vec::new(), next: None, capped: false }
    );
}

/// Gmail next to the mail account `mail-work`, which answers every call with one mail.
fn with_work() -> (Fakes, Arc<StubConnector>) {
    let mut fakes = Fakes::new().with_gmail();
    let work = Arc::new(StubConnector::with_tools("mail-work", Vec::new()));
    *work.result.lock().unwrap() =
        Some(r#"{"id":"mail-work_1-a","thread_id":"t","subject":"Planning","body":"Before Friday?"}"#.into());
    fakes.connectors.push(work.clone());
    (fakes, work)
}

/// The Lookup is stored under the Connector of the account, and all that looks for the attached mail still finds it.
#[tokio::test]
async fn discuss_on_a_mail_of_another_account_names_that_account_and_the_mail_can_be_removed() {
    let (fakes, _) = with_work();
    let services = services(&fakes);

    let id = services.mail_assist.discuss("mail-work_1-a").await.unwrap().unwrap();

    let view = services.sessions.get(&id).await.unwrap().unwrap();
    assert_eq!(view.mail, Some(SessionMail { mail_id: Some("mail-work_1-a".into()) }));
    let opening = view.session.messages[0].text();
    assert!(opening.contains("your mail account work") && !opening.contains("Gmail"), "{opening}");
    let exchange = attached(&fakes, &id);
    assert_eq!(exchange.call.name, "mail-work_get_message");
    assert!(exchange.result.starts_with("Result of mail-work get_message."), "{}", exchange.result);
    assert!(exchange.connector_content);
    assert!(fakes.gmail.as_ref().unwrap().calls().is_empty());

    let removed = services.sessions.remove_mail(&id).await.unwrap().unwrap();

    assert_eq!(removed.mail, Some(SessionMail { mail_id: None }));
    assert_eq!(attached(&fakes, &id).result, "");
}

#[tokio::test]
async fn a_draft_whose_mail_another_account_does_not_return_names_that_account() {
    let (fakes, work) = with_work();
    let services = services(&fakes);
    services.mail_assist.save_draft("mail-work_1-a", "First").await.unwrap();
    work.fail("get_message");

    let page = services.mail_assist.drafts(None).await.unwrap();

    assert_eq!(page.messages[0].subject, "The mail account work did not return this mail");
}

/// The account is removed while the model writes: what was deleted with it does not come back.
#[tokio::test]
async fn nothing_is_kept_for_a_mail_whose_account_is_removed_while_the_model_answers() {
    let (fakes, work) = with_work();
    *work.off_after.lock().unwrap() = Some("get_message".into());
    services(&fakes).mail_assist.summary("mail-work_1-a").await.unwrap();

    let (failing, work) = with_work();
    *work.off_after.lock().unwrap() = Some("get_message".into());
    failing.model.verdict(Err(ModelError::Failed("down".into())));
    assert!(services(&failing).mail_assist.verdict("mail-work_1-a").await.is_err());

    for fakes in [fakes, failing] {
        assert!(fakes.store.all().unwrap().is_empty());
        assert!(fakes.store.failures().unwrap().is_empty());
    }
}

/// Each read of an account that does not answer can take half a minute.
#[tokio::test]
async fn the_drafts_ask_an_account_that_does_not_answer_once_and_gmail_for_each_mail() {
    let (fakes, work) = with_work();
    let services = services(&fakes);
    for mail in ["mail-work_1-a", "mail-work_1-b", "mail-work_1-c", "m1", "m2"] {
        services.mail_assist.save_draft(mail, "First").await.unwrap();
    }
    let before = (work.calls().len(), get_message_calls(&fakes));
    work.fail("get_message");
    fakes.gmail.as_ref().unwrap().fail("get_message");

    let page = services.mail_assist.drafts(None).await.unwrap();

    assert_eq!((work.calls().len() - before.0, get_message_calls(&fakes) - before.1), (1, 2));
    let of_work =
        page.messages.iter().filter(|mail| mail.subject.contains("mail account work did not return"));
    assert_eq!((page.messages.len(), of_work.count()), (5, 3));

    // A mail that is gone is an answer.
    *work.failing.lock().unwrap() = None;
    *work.error.lock().unwrap() = Some(pa_application::port::outbound::MAIL_NOT_FOUND.into());
    let before = work.calls().len();
    services.mail_assist.drafts(None).await.unwrap();
    assert_eq!(work.calls().len() - before, 3);
}

#[tokio::test]
async fn the_model_is_told_which_account_a_mail_came_from() {
    let (fakes, _) = with_work();
    let services = services(&fakes);
    services.mail_assist.summary("mail-work_1-a").await.unwrap();
    services.mail_assist.summary("m1").await.unwrap();
    let prompts = fakes.model.mail_prompts.lock().unwrap();
    assert!(prompts[0].mail.starts_with("Result of mail-work get_message."), "{}", prompts[0].mail);
    assert!(prompts[1].mail.starts_with("Result of gmail get_message."), "{}", prompts[1].mail);
}
