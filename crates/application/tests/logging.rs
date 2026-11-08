//! The port of CapCutLoggingTest: a count is logged when a cap cuts, never the Fact or line it drops.

mod support;

use chrono::{DateTime, Duration, Utc};
use pa_application::port::outbound::{FactStore, SessionRepository};
use pa_application::settings::Settings;
use pa_application::testing::Logs;
use pa_domain::model::{
    Fact, FactId, Message, MessageId, ModelPart, Provenance, Session, SessionId, Subject, UserMessage,
};
use support::App;

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

/// Runs one reply with `backstory_facts` short Backstory Facts and `history` earlier user turns, and returns the
/// lines logged during it and the Session's id.
async fn reply_with_logging(
    settings: Settings,
    backstory_facts: usize,
    history: &[String],
) -> (Logs, SessionId) {
    let app = App::with_settings(settings);
    let store = app.fakes.store.as_ref();
    for index in 0..backstory_facts {
        let fact = Fact {
            id: FactId::mint(),
            statement: format!("Backstory fact {index}."),
            subject: Subject::User,
            provenance: Provenance::Asserted,
            valid_from: at("2026-08-01T08:00:00Z") + Duration::days(index as i64),
            valid_to: None,
            thread_id: None,
            message_id: MessageId::mint(),
            embedding: None,
            part: Some(ModelPart::Backstory),
            linked_to: None,
        };
        FactStore::save(store, &fact).unwrap();
    }
    let id = store.open(&Session::new(SessionId::mint(), at("2026-09-20T08:00:00Z"), None)).unwrap();
    let earlier: Vec<Message> = history
        .iter()
        .enumerate()
        .map(|(index, text)| {
            let authored = at("2026-09-20T08:00:00Z") + Duration::seconds(index as i64);
            Message::User(UserMessage::new(MessageId::mint(), authored, text.as_str()))
        })
        .collect();
    store.append(&id, &earlier).unwrap();
    let batch = UserMessage::new(MessageId::mint(), at("2026-09-20T09:00:00Z"), "Hello");

    let (logs, _guard) = Logs::capture();
    app.send_messages(Some(&id), vec![batch]).await;

    (logs, id)
}

#[tokio::test]
async fn a_backstory_cap_cut_logs_how_many_facts_it_drops_and_no_others_and_never_a_fact() {
    let mut settings = Settings::default();
    settings.budget.backstory = 0;

    let (logged, id) = reply_with_logging(settings, 2, &[]).await;

    assert_eq!(
        logged.of("context cap cut"),
        [format!(
            "context cap cut session={id} preferences=0 backstory=2 thread=0 recalled=0 session_state=0"
        )]
    );
    assert!(
        logged.lines().iter().all(|line| !line.contains("Backstory fact") && !line.contains("Hello")),
        "{:?}",
        logged.lines()
    );
}

#[tokio::test]
async fn no_cap_cut_logs_nothing() {
    let (logged, _) = reply_with_logging(Settings::default(), 1, &[]).await;

    assert!(logged.of("context cap cut").is_empty(), "{:?}", logged.lines());
}

#[tokio::test]
async fn a_turn_window_drop_logs_how_many_turns_left_part_5() {
    // 16 history turns of 858 tokens each: the oldest 8 (a drop block) no longer fit part 5, so the newest 8 (the
    // minimum) stay.
    let history = vec!["word ".repeat(600); 16];

    let (logged, _) = reply_with_logging(Settings::default(), 0, &history).await;

    let contacting = logged.of("contacting model");
    assert_eq!(contacting.len(), 1, "{:?}", logged.lines());
    assert!(contacting[0].contains(" dropped_turns=8"), "{}", contacting[0]);
}

#[tokio::test]
async fn no_turn_window_drop_logs_dropped_turns_0() {
    let (logged, _) = reply_with_logging(Settings::default(), 0, &[]).await;

    let contacting = logged.of("contacting model");
    assert_eq!(contacting.len(), 1, "{:?}", logged.lines());
    assert!(contacting[0].contains(" dropped_turns=0"), "{}", contacting[0]);
}
