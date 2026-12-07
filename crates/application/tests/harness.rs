mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use pa_application::harness::Harness;
use pa_application::port::inbound::{
    HarnessSave, HarnessSettings, HarnessView, SendMessages, SendOutcome, Sessions,
};
use pa_application::port::outbound::HarnessStore;
use pa_application::service::{HarnessStart, Services};
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_domain::model::{MessageId, UserMessage};
use support::estimate;

fn values(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn services(fakes: &Fakes, start: HarnessStart) -> Services {
    Services::with_harness(fakes.ports(), start, Arc::new(estimate)).unwrap()
}

fn saved(outcome: HarnessSave) -> HarnessView {
    match outcome {
        HarnessSave::Saved(view) => *view,
        HarnessSave::Invalid(invalid) => panic!("refused: {invalid}"),
    }
}

#[tokio::test]
async fn a_saved_place_reaches_the_next_reply_and_only_the_difference_from_the_configuration_is_stored() {
    let fakes = Fakes::new();
    let services = services(&fakes, HarnessStart::of(Harness::over(Settings::default())));

    let view = saved(
        services
            .harness
            .save(&values(&[("place.location", "Utrecht"), ("context.window", "16000")]))
            .await
            .unwrap(),
    );

    assert_eq!(view.overridden, vec!["place.location"]);
    assert_eq!(fakes.store.overrides().unwrap(), values(&[("place.location", "Utrecht")]));
    let message = UserMessage::new(MessageId::mint(), "2026-09-24T10:00:00Z".parse().unwrap(), "hi");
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
    services.replies.idle(&session_id).await;
    assert!(fakes.model.last_context().system.contains("Utrecht"));
}

#[tokio::test]
async fn a_budget_that_leaves_no_room_for_the_current_message_is_refused_and_nothing_is_saved() {
    let fakes = Fakes::new();
    let services = services(&fakes, HarnessStart::of(Harness::over(Settings::default())));

    let outcome = services
        .harness
        .save(&values(&[("place.location", "Utrecht"), ("context.window", "4000")]))
        .await
        .unwrap();

    let HarnessSave::Invalid(invalid) = outcome else { panic!("saved") };
    assert_eq!(invalid.key, "context.window");
    assert!(fakes.store.overrides().unwrap().is_empty());
    assert_eq!(services.harness.view().await.saved.settings.place.location, "Mykonos");
}

#[tokio::test]
async fn a_value_out_of_its_range_an_unknown_key_and_a_bad_zone_are_refused_by_key() {
    let fakes = Fakes::new();
    let services = services(&fakes, HarnessStart::of(Harness::over(Settings::default())));
    for (key, value) in [
        ("context.recall.max_distance", "3"),
        ("calendar.days", "-1"),
        ("context.reply", "17000"),
        ("server.port", "80"),
        ("place.zone", "Mars/Olympus"),
        ("context.parts.recalled", "yes"),
        ("mail_assist.summary.cap", "0"),
        ("mail_assist.draft.ttl_days", "366"),
        ("mail_assist.wake_minutes", "1441"),
        ("mail_assist.sweep_every_hours", "169"),
        ("mail_assist.prefetch_max_mails", "201"),
        ("mail_assist.prefetch_max_mails", "0"),
        ("mail_assist.prefetch", "maybe"),
        ("rounds.interval_minutes", "14"),
        ("rounds.quiet_start", "24"),
        ("rounds.sources.mail", "maybe"),
        ("rounds.max_round_seconds", "9"),
        ("rounds.enabled", "maybe"),
        ("mail_inbox_run.hours", ""),
        ("mail_inbox_run.hours", "8, 8"),
        ("mail_inbox_run.hours", "24"),
        ("mail_inbox_run.hours", "morning"),
    ] {
        let outcome = services.harness.save(&values(&[(key, value)])).await.unwrap();
        let HarnessSave::Invalid(invalid) = outcome else { panic!("{key} saved") };
        assert_eq!(invalid.key, key);
    }
}

#[tokio::test]
async fn the_run_hours_are_text_of_different_hours_saved_as_an_override_and_live() {
    let fakes = Fakes::new();
    let services = services(&fakes, HarnessStart::of(Harness::over(Settings::default())));
    assert_eq!(services.harness.view().await.saved.get("mail_inbox_run.hours").as_deref(), Some("8"));

    let view = saved(services.harness.save(&values(&[("mail_inbox_run.hours", "8, 13,17")])).await.unwrap());

    assert_eq!(view.saved.settings.mail_inbox_run.hours, vec![8, 13, 17]);
    assert_eq!(view.saved.get("mail_inbox_run.hours").as_deref(), Some("8, 13, 17"));
    assert_eq!(fakes.store.overrides().unwrap(), values(&[("mail_inbox_run.hours", "8, 13, 17")]));
}

#[tokio::test]
async fn the_mail_assist_settings_are_saved_as_overrides_and_reach_the_live_settings() {
    let fakes = Fakes::new();
    let services = services(&fakes, HarnessStart::of(Harness::over(Settings::default())));

    let view = saved(
        services
            .harness
            .save(&values(&[("mail_assist.summary.cap", "10"), ("mail_assist.prefetch", "true")]))
            .await
            .unwrap(),
    );

    assert_eq!(
        fakes.store.overrides().unwrap(),
        values(&[("mail_assist.summary.cap", "10"), ("mail_assist.prefetch", "true")])
    );
    let mail_assist = view.saved.settings.mail_assist;
    assert_eq!((mail_assist.summary.cap, mail_assist.summary.ttl_days, mail_assist.prefetch), (10, 14, true));
}

#[tokio::test]
async fn the_round_settings_are_off_by_default_and_a_saved_value_reaches_the_live_settings() {
    let fakes = Fakes::new();
    let services = services(&fakes, HarnessStart::of(Harness::over(Settings::default())));
    let rounds = services.harness.view().await.saved.settings.rounds;
    assert!(!rounds.enabled && !rounds.sources.mail);

    let view = saved(
        services
            .harness
            .save(&values(&[
                ("rounds.enabled", "true"),
                ("rounds.sources.note_tasks", "false"),
                ("rounds.sources.mail", "true"),
            ]))
            .await
            .unwrap(),
    );

    let sources = view.saved.settings.rounds.sources;
    assert!(view.saved.settings.rounds.enabled);
    assert_eq!(
        (sources.vault, sources.note_tasks, sources.calendar, sources.mail),
        (true, false, true, true)
    );
}

#[tokio::test]
async fn a_value_that_applies_at_a_restart_is_saved_and_pending_while_the_live_ones_apply_and_thinking_is_told()
 {
    let fakes = Fakes::new();
    let services = services(&fakes, HarnessStart::of(Harness::over(Settings::default())));
    let thinking = Arc::new(AtomicBool::new(false));
    let told = thinking.clone();
    services.harness.on_thinking_changed(Arc::new(move |on| told.store(on, Ordering::SeqCst)));

    let view = saved(
        services
            .harness
            .save(&values(&[
                ("connectors.web_search.enabled", "true"),
                ("place.zone", "Europe/Amsterdam"),
                ("inference.enable_thinking", "true"),
            ]))
            .await
            .unwrap(),
    );

    assert_eq!(view.restart_pending, vec!["place.zone", "connectors.web_search.enabled"]);
    assert!(thinking.load(Ordering::SeqCst));
    assert!(view.saved.connectors.web_search);
}

#[tokio::test]
async fn a_reset_removes_every_override() {
    let fakes = Fakes::new();
    let services = services(&fakes, HarnessStart::of(Harness::over(Settings::default())));
    saved(services.harness.save(&values(&[("calendar.days", "3")])).await.unwrap());

    let view = services.harness.reset().await.unwrap();

    assert!(view.overridden.is_empty());
    assert!(fakes.store.overrides().unwrap().is_empty());
    assert_eq!(view.saved.settings.calendar_days, 7);
}

#[tokio::test]
async fn stored_overrides_lie_over_the_defaults_and_one_this_version_does_not_know_is_left_out() {
    let defaults = Harness::over(Settings::default());

    let harness = Harness::with_overrides(
        &defaults,
        &values(&[("context.window", "32000"), ("server.host", "0.0.0.0"), ("calendar.days", "999")]),
    );

    assert_eq!(harness.settings.budget.window, 32_000);
    assert_eq!(harness.settings.calendar_days, 7);
    assert_eq!(harness.differing(&defaults), vec!["context.window"]);
}
