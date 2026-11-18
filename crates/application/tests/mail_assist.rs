//! Mail assist (ADR 0038): the summary and the verdict of a mail, asked once and stored.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Utc};
use pa_application::port::inbound::{
    HarnessSave, HarnessSettings as _, MailAssistError, MailAssistUnavailable, SendMessages, SendOutcome,
    Sessions,
};
use pa_application::port::outbound::{Clock, MailAssistStore, ModelError};
use pa_application::service::{Ports, Services};
use pa_application::settings::Settings;
use pa_application::testing::{Fakes, StubConnector};
use pa_domain::context::TokenCounter;
use pa_domain::mail::{AuthResult, MailAssistEntry, MailAssistKind, VerdictReply};
use pa_domain::model::{MessageId, UserMessage};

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
async fn a_mail_the_window_cannot_hold_even_cut_is_unavailable_model_and_makes_no_model_call() {
    let fakes = Fakes::new().with_gmail();
    let mut settings = Settings::default();
    settings.budget.window = settings.budget.reply + 10;
    let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
    let services = Services::new(fakes.ports(), settings, tokens).unwrap();

    let result = services.mail_assist.summary("m1").await;

    assert!(matches!(result, Err(MailAssistError::Unavailable(MailAssistUnavailable::Model))));
    assert!(fakes.model.mail_prompts.lock().unwrap().is_empty());
    assert!(fakes.store.all().unwrap().is_empty());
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
        services.mail_assist.save_draft(mail, &format!("t-{mail}"), "Dear Anna").unwrap();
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
    services.mail_assist.save_draft("old", "t-old", "Dear Anna").unwrap();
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

    services.mail_assist.save_draft("m1", "t-m1", "first").unwrap();
    let refused = services.mail_assist.save_draft("m2", "t-m2", "second");
    clock.advance(1);
    services.mail_assist.save_draft("m1", "t-m1", "edited").unwrap();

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
async fn a_mail_that_fails_is_skipped_and_the_run_goes_on() {
    let fakes = Fakes::new().with_gmail_mails(3);
    let clock = TestClock::new();
    let services = services_on(&fakes, &clock);
    save_settings(&services, &[("mail_assist.prefetch", "true")]).await;
    fakes.model.mail_summary(Err(ModelError::Failed("down".into())));

    services.mail_assist.wake().await;

    assert_eq!(ids(&fakes, MailAssistKind::Summary), ["m2", "m3"]);
    assert_eq!(fakes.store.last_run("prefetch").unwrap(), Some(clock.now()));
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
    assert!(page.markdown.contains("m1 · thread t-m1 · summary · test-model"));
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
