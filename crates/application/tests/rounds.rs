//! Rounds (ADR 0040): a background pass over what changed in the Vault, while the user is idle, which may leave
//! Suggestions and never acts.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Utc};
use pa_application::port::inbound::{
    RoundRun, Rounds as _, SendMessages, SendOutcome, Sessions as _, SuggestionAnswer,
};
use pa_application::port::outbound::{Clock, ModelError, RoundStore, SuggestionStore};
use pa_application::service::{Ports, Services};
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_domain::context::TokenCounter;
use pa_domain::model::{MessageId, SessionId, UserMessage};
use pa_domain::round::{
    ProposedSuggestion, RefKind, RoundOutcome, RoundReply, Skip, SuggestionStatus, VAULT_WATERMARK,
};
use pa_domain::vault::VaultChoice;

const VAULT: &str = "/home/me/vault";
const START: &str = "2026-11-15T09:00:00Z";

fn estimate(text: &str) -> usize {
    (text.encode_utf16().count() * 2).div_ceil(7)
}

/// A clock the test moves by minutes.
struct TestClock(Mutex<DateTime<Utc>>);

impl TestClock {
    fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(START.parse().unwrap())))
    }

    fn advance(&self, minutes: i64) {
        *self.0.lock().unwrap() += Duration::minutes(minutes);
    }
}

impl Clock for TestClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}

fn fakes() -> Fakes {
    let fakes = Fakes::new();
    fakes.vault.folder(VAULT);
    fakes.vault.put(
        "Projects/House.md",
        "Offer on the flat.\n- [ ] Call the notary 📅 2026-11-16\n- [x] Visit",
        "2026-11-15T08:00:00Z",
    );
    fakes.vault.put("Assistant/Research.md", "- [ ] Not the user's task", "2026-11-15T08:30:00Z");
    fakes.vault.put("Recipes/Soup.md", "Leek and potato.", "2026-01-02T09:00:00Z");
    fakes
}

fn on() -> Settings {
    let mut settings = Settings { vault: Some(VaultChoice::new(VAULT, None)), ..Settings::default() };
    settings.rounds.enabled = true;
    settings
}

struct Round {
    fakes: Fakes,
    clock: Arc<TestClock>,
    services: Arc<Services>,
}

impl Round {
    fn with(fakes: Fakes, settings: Settings) -> Self {
        let clock = TestClock::new();
        let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
        let ports = Ports { clock: clock.clone(), ..fakes.ports() };
        let services = Arc::new(Services::new(ports, settings, tokens).expect("valid Connectors"));
        Self { fakes, clock, services }
    }

    fn new() -> Self {
        Self::with(fakes(), on())
    }

    async fn wake(&self) {
        self.services.rounds.wake().await;
    }

    fn rounds(&self) -> Vec<pa_domain::round::Round> {
        self.fakes.store.latest(100).unwrap()
    }

    fn suggestions(&self) -> Vec<pa_domain::round::Suggestion> {
        SuggestionStore::all(&*self.fakes.store).unwrap()
    }

    fn model_calls(&self) -> usize {
        self.fakes.model.round_prompts.lock().unwrap().len()
    }

    async fn send(&self, session_id: Option<SessionId>, text: &str) -> SessionId {
        let message = UserMessage::new(MessageId::mint(), self.clock.now(), text);
        let outcome = self
            .services
            .sessions
            .send(SendMessages { session_id, client_group_ref: None, messages: vec![message] })
            .await
            .unwrap();
        let SendOutcome::Accepted { session_id, .. } = outcome else { panic!("not accepted") };
        session_id
    }
}

fn suggestion(kind: &str, refs: &[&str], title: &str) -> ProposedSuggestion {
    ProposedSuggestion {
        refs: refs.iter().map(|r| r.to_string()).collect(),
        rationale: "The offer is due Friday.".into(),
        kind: kind.into(),
        title: title.into(),
        body: "Ask whether Friday works.".into(),
    }
}

fn reply(suggestions: Vec<ProposedSuggestion>) -> Result<RoundReply, ModelError> {
    Ok(RoundReply { suggestions })
}

#[tokio::test]
async fn rounds_are_off_by_default() {
    let round =
        Round::with(fakes(), Settings { vault: Some(VaultChoice::new(VAULT, None)), ..Settings::default() });

    round.wake().await;

    assert!(round.rounds().is_empty());
    assert_eq!(round.model_calls(), 0);
    assert!(!Settings::default().rounds.enabled);
}

#[tokio::test]
async fn a_round_reads_the_changed_notes_and_their_tasks_and_keeps_its_suggestions_with_their_refs() {
    let round = Round::new();
    round.fakes.model.round_reply(reply(vec![suggestion("next_step", &["V1", "T1"], "Call the notary")]));

    round.wake().await;

    let prompts = round.fakes.model.round_prompts.lock().unwrap().clone();
    assert_eq!(prompts.len(), 1);
    assert!(prompts[0].input.contains("V1 · 2026-11-15 Sun 10:00 · Projects/House.md"));
    assert!(
        prompts[0].input.contains("T1 · Projects/House.md · Call the notary 📅 2026-11-16 · due 2026-11-16")
    );
    assert!(!prompts[0].input.contains("Assistant/Research.md"), "the assistant's own folder is not read");
    assert!(!prompts[0].input.contains("Soup"), "a note older than the lookback is not read");
    assert!(prompts[0].input.contains("Today's focus: the user has not said yet."));
    let kept = round.suggestions();
    assert_eq!(kept.len(), 1);
    assert_eq!((kept[0].title.as_str(), kept[0].status), ("Call the notary", SuggestionStatus::Open));
    assert_eq!(
        kept[0].refs.iter().map(|r| (r.kind, r.path.as_str())).collect::<Vec<_>>(),
        [(RefKind::Note, "Projects/House.md"), (RefKind::Task, "Projects/House.md")]
    );
    let rounds = round.rounds();
    assert_eq!(
        (rounds[0].outcome, rounds[0].notes, rounds[0].tasks, rounds[0].suggestions),
        (RoundOutcome::Suggested, 1, 1, 1)
    );
    assert_eq!(rounds[0].model.as_deref(), Some("test-model"));
    assert_eq!(
        round.fakes.store.watermark(VAULT_WATERMARK).unwrap(),
        Some("2026-11-15T08:00:00Z".parse().unwrap())
    );
}

#[tokio::test]
async fn the_check_in_answer_is_the_focus_the_round_compares_with() {
    let round = Round::new();
    let opened = round.services.sessions.open(false).await.unwrap();
    let session = round.send(Some(opened.session.id.clone()), "Finish the offer").await;
    round.services.replies.idle(&session).await;
    round.clock.advance(10);

    round.wake().await;

    let prompts = round.fakes.model.round_prompts.lock().unwrap();
    assert!(prompts[0].input.contains("Today's focus, in the user's words: Finish the offer"));
}

#[tokio::test]
async fn a_suggestion_with_an_unknown_ref_or_the_kind_and_refs_of_an_open_one_is_dropped() {
    let round = Round::new();
    round.fakes.model.round_reply(reply(vec![suggestion("next_step", &["V1"], "First")]));
    round.wake().await;
    round.fakes.vault.put("Projects/House.md", "Offer sent?", "2026-11-15T09:30:00Z");
    round.clock.advance(61);
    round.fakes.model.round_reply(reply(vec![
        suggestion("next_step", &["V1"], "Same note, same kind"),
        suggestion("reply", &["M3"], "A mail it never read"),
    ]));

    round.wake().await;

    assert_eq!(round.suggestions().iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["First"]);
    assert_eq!(round.rounds()[0].outcome, RoundOutcome::Nothing);
}

#[tokio::test]
async fn without_a_change_since_the_watermark_no_model_call_is_made() {
    let round = Round::new();
    round.wake().await;
    round.clock.advance(61);

    round.wake().await;

    assert_eq!(round.model_calls(), 1);
    assert_eq!(round.rounds()[0].outcome, RoundOutcome::Unchanged);
}

#[tokio::test]
async fn a_round_inside_its_interval_does_not_start() {
    let round = Round::new();
    round.wake().await;
    round.fakes.vault.put("Projects/House.md", "Changed", "2026-11-15T09:10:00Z");
    round.clock.advance(30);

    round.wake().await;

    assert_eq!(round.rounds().len(), 1);
    assert_eq!(round.model_calls(), 1);
}

#[tokio::test]
async fn no_round_starts_in_the_quiet_hours_while_the_user_was_active_or_with_too_many_open_suggestions() {
    let mut quiet = on();
    quiet.rounds.quiet_start = 10;
    quiet.rounds.quiet_end = 12;
    let round = Round::with(fakes(), quiet);
    round.wake().await;
    assert!(round.rounds().is_empty(), "09:00 UTC is 11:00 in Athens");

    let round = Round::new();
    let session = round.send(None, "hi").await;
    round.services.replies.idle(&session).await;
    round.clock.advance(2);
    round.wake().await;
    assert!(round.rounds().is_empty(), "the user wrote two minutes ago");
    round.clock.advance(5);
    round.wake().await;
    assert_eq!(round.rounds().len(), 1);

    let mut one = on();
    one.rounds.max_open = 1;
    let round = Round::with(fakes(), one);
    round.fakes.model.round_reply(reply(vec![suggestion("focus", &[], "Back to the offer")]));
    round.wake().await;
    round.fakes.vault.put("Projects/House.md", "Changed", "2026-11-15T09:10:00Z");
    round.clock.advance(61);
    round.wake().await;
    assert_eq!(round.rounds().len(), 1);
    assert_eq!(round.services.rounds.run().await.unwrap(), RoundRun::Skipped(Skip::Full));
}

#[tokio::test]
async fn no_round_starts_while_the_model_server_has_no_memory() {
    let round = Round::new();
    round.fakes.model.reply(Err(ModelError::OutOfMemory { model: None, model_gb: None, ceiling_gb: None }));
    let session = round.send(None, "hi").await;
    round.services.replies.idle(&session).await;
    assert!(round.services.memory.refused());
    round.clock.advance(10);

    round.wake().await;

    assert!(round.rounds().is_empty());
}

#[tokio::test]
async fn no_round_starts_while_a_turn_runs() {
    let round = Round::new();
    round.clock.advance(-10);
    let turn = round.fakes.model.hold_next_turn();
    let session = round.send(None, "hi").await;
    turn.started.notified().await;
    round.clock.advance(20);

    round.wake().await;
    let manual = round.services.rounds.run().await.unwrap();

    assert_eq!(manual, RoundRun::Skipped(Skip::Turn));
    assert!(round.rounds().is_empty());
    turn.released.notify_one();
    round.services.replies.idle(&session).await;
}

#[tokio::test]
async fn a_turn_that_starts_during_the_model_call_stops_the_round_and_nothing_is_kept() {
    let round = Round::new();
    round.clock.advance(-10);
    round.fakes.model.round_reply(reply(vec![suggestion("next_step", &["V1"], "Never kept")]));
    let call = round.fakes.model.hold_next_round();
    let running = tokio::spawn({
        let services = round.services.clone();
        async move { services.rounds.wake().await }
    });
    call.started.notified().await;
    let turn = round.fakes.model.hold_next_turn();

    let session = round.send(None, "hi").await;
    turn.started.notified().await;
    running.await.unwrap();

    assert!(round.suggestions().is_empty());
    assert_eq!(round.rounds()[0].outcome, RoundOutcome::Yielded);
    assert_eq!(round.fakes.store.watermark(VAULT_WATERMARK).unwrap(), None);
    turn.released.notify_one();
    round.services.replies.idle(&session).await;

    round.clock.advance(20);
    round.wake().await;
    assert_eq!(round.rounds()[0].outcome, RoundOutcome::Suggested, "a yielded round does not count");
}

#[tokio::test]
async fn a_round_that_runs_out_of_time_keeps_nothing_and_counts() {
    let mut settings = on();
    settings.rounds.max_round_seconds = 1;
    let round = Round::with(fakes(), settings);
    let _held = round.fakes.model.hold_next_round();

    round.wake().await;

    assert_eq!(round.rounds()[0].outcome, RoundOutcome::Expired);
    assert!(round.suggestions().is_empty());
    assert_eq!(round.fakes.store.watermark(VAULT_WATERMARK).unwrap(), None);
    round.clock.advance(30);
    round.wake().await;
    assert_eq!(round.rounds().len(), 1);
}

#[tokio::test]
async fn a_failed_model_call_keeps_nothing() {
    let round = Round::new();
    round.fakes.model.round_reply(Err(ModelError::Failed("the round reply does not parse".into())));

    round.wake().await;

    assert_eq!(round.rounds()[0].outcome, RoundOutcome::Failed);
    assert!(round.suggestions().is_empty());
}

#[tokio::test]
async fn a_round_the_user_starts_runs_while_rounds_are_off_in_the_quiet_hours_and_inside_the_interval() {
    let mut settings = Settings { vault: Some(VaultChoice::new(VAULT, None)), ..Settings::default() };
    settings.rounds.quiet_start = 10;
    settings.rounds.quiet_end = 12;
    let round = Round::with(fakes(), settings);

    let first = round.services.rounds.run().await.unwrap();
    let second = round.services.rounds.run().await.unwrap();

    assert!(matches!(first, RoundRun::Ran(r) if r.outcome == RoundOutcome::Nothing));
    assert!(matches!(second, RoundRun::Ran(r) if r.outcome == RoundOutcome::Unchanged));
}

#[tokio::test]
async fn without_a_vault_no_round_starts() {
    let round = Round::with(fakes(), Settings { rounds: on().rounds, ..Settings::default() });

    assert_eq!(round.services.rounds.run().await.unwrap(), RoundRun::Skipped(Skip::NoSource));
}

#[tokio::test]
async fn a_round_never_touches_the_mailbox() {
    let round = Round::with(fakes().with_gmail(), on());

    round.wake().await;

    assert_eq!(round.model_calls(), 1);
    assert!(round.fakes.gmail.as_ref().unwrap().calls().is_empty());
}

#[tokio::test]
async fn the_user_answers_a_suggestion_and_a_snoozed_one_comes_back_after_its_time() {
    let round = Round::new();
    round.fakes.model.round_reply(reply(vec![
        suggestion("next_step", &["V1"], "Call the notary"),
        suggestion("focus", &[], "Back to the offer"),
    ]));
    round.wake().await;
    let open = round.services.rounds.suggestions(false).await.unwrap();
    assert_eq!(open.len(), 2);

    let dismissed = round
        .services
        .rounds
        .answer(open[0].id, SuggestionAnswer::Dismiss { feedback: Some(" Done already ".into()) })
        .await
        .unwrap()
        .unwrap();
    round
        .services
        .rounds
        .answer(open[1].id, SuggestionAnswer::Snooze { hours: 2, feedback: None })
        .await
        .unwrap();

    assert_eq!(
        (dismissed.status, dismissed.feedback.as_deref()),
        (SuggestionStatus::Dismissed, Some("Done already"))
    );
    assert!(round.services.rounds.suggestions(false).await.unwrap().is_empty());
    assert_eq!(round.services.rounds.status().await.unwrap().open, 0);
    round.clock.advance(121);
    assert_eq!(round.services.rounds.suggestions(false).await.unwrap().len(), 1);
    assert_eq!(round.services.rounds.suggestions(true).await.unwrap().len(), 2);
    assert!(
        round
            .services
            .rounds
            .answer(pa_domain::model::SuggestionId::mint(), SuggestionAnswer::Accept { feedback: None })
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn the_status_tells_when_the_next_round_is_due() {
    let round = Round::new();
    round.wake().await;

    let status = round.services.rounds.status().await.unwrap();

    assert!(status.enabled && !status.quiet);
    assert_eq!(status.last.unwrap().outcome, RoundOutcome::Nothing);
    assert_eq!(status.next_due_at, Some(round.clock.now() + Duration::minutes(60)));
}
