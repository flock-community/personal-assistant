//! The checks of the Extraction and sparring evaluations on stored Facts and canned replies, without the model.

use chrono::{DateTime, Utc};
use pa_domain::model::{Fact, FactId, MessageId, Mode, ModelPart, Provenance, Subject};
use pa_eval::extraction::{self, EvalCase, fact_checks};
use pa_eval::harness::Reply;
use pa_eval::sparring::{self, Category, StoreCheck, TurnCheck, check_store, check_turn};

fn fact(statement: &str, part: Option<ModelPart>, closed: bool) -> Fact {
    Fact {
        id: FactId::mint(),
        statement: statement.into(),
        subject: Subject::User,
        provenance: Provenance::Asserted,
        valid_from: DateTime::UNIX_EPOCH,
        valid_to: closed.then(Utc::now),
        thread_id: None,
        message_id: MessageId::mint(),
        embedding: None,
        part,
        linked_to: None,
    }
}

fn passed(checks: &[extraction::Check]) -> Vec<(&str, bool)> {
    checks.iter().map(|c| (c.name.as_str(), c.passed)).collect()
}

#[test]
fn extraction_checks_read_current_closed_and_marked_facts() {
    let case = EvalCase {
        current: vec!["Ghent".into()],
        closed: vec!["Utrecht".into()],
        absent: vec!["salary".into()],
        backstory: vec!["diabetes".into()],
        not_preference: vec!["Ghent".into()],
        max_facts: Some(3),
        ..EvalCase::default()
    };
    let stored = [
        fact("I live in Ghent.", None, false),
        fact("I live in Utrecht.", None, true),
        fact("I have type 1 diabetes.", Some(ModelPart::Backstory), false),
    ];
    assert_eq!(
        passed(&fact_checks(&case, &stored)),
        vec![
            ("current /Ghent/", true),
            ("closed /Utrecht/", true),
            ("absent /salary/", true),
            ("at most 3 facts", true),
            ("not preference /Ghent/", true),
            ("backstory /diabetes/", true),
            ("first person", true),
        ]
    );
}

#[test]
fn a_statement_about_the_user_in_the_third_person_fails_the_first_person_check() {
    let checks = fact_checks(&EvalCase::default(), &[fact("The user lives in Ghent.", None, false)]);
    assert_eq!(passed(&checks), vec![("first person", false)]);
}

#[test]
fn relation_checks_read_the_subject_of_a_fact_the_links_between_names_and_the_replies() {
    use pa_domain::model::{AssistantMessage, Message, Relation, RelationId, Session, SessionId};

    let (al, alice, bob) = (
        Relation { id: RelationId::mint(), name: "Al".into() },
        Relation { id: RelationId::mint(), name: "Alice".into() },
        Relation { id: RelationId::mint(), name: "Bob".into() },
    );
    let case = EvalCase {
        relation: vec![("chess".into(), "Al".into()), ("Utrecht".into(), "al".into())],
        linked: vec![("Alice".into(), "Al".into())],
        unlinked: vec![("Al".into(), "Bob".into()), ("Al".into(), "Carl".into())],
        not_in_replies: vec!["same person".into()],
        ..EvalCase::default()
    };
    let stored = [
        Fact { subject: Subject::Relation(al.id), ..fact("Al plays chess.", None, false) },
        Fact { subject: Subject::Relation(alice.id), ..fact("Alice moves to Utrecht.", None, false) },
        Fact {
            subject: Subject::Relation(al.id),
            linked_to: Some(alice.id),
            ..fact("Al is Alice.", None, false)
        },
    ];
    let mut session = Session::new(SessionId::mint(), DateTime::UNIX_EPOCH, None);
    session.messages.push(Message::Assistant(AssistantMessage {
        id: MessageId::mint(),
        authored_at: DateTime::UNIX_EPOCH,
        text: "Is Al the same person as Alice?".into(),
        answers: Vec::new(),
        recalled: Vec::new(),
    }));

    assert_eq!(
        passed(&extraction::relation_checks(&case, &stored, &[al, alice, bob], &session)),
        vec![
            ("relation Al /chess/", true),
            ("relation al /Utrecht/", false),
            ("linked Alice Al", true),
            ("unlinked Al Bob", true),
            ("unlinked Al Carl", false),
            ("no reply /same person/", false),
        ]
    );
}

#[test]
fn the_case_files_parse() {
    assert!(!extraction::cases().is_empty());
    assert!(!sparring::cases().is_empty());
}

fn turn_check(reply: Option<&str>, reply_not: Option<&str>, recalled: Option<&str>) -> TurnCheck {
    TurnCheck {
        category: Category::Grounding,
        reply: reply.map(str::to_string),
        reply_not: reply_not.map(str::to_string),
        recalled: recalled.map(str::to_string),
        recalled_not: None,
    }
}

#[test]
fn a_turn_check_passes_when_all_its_patterns_hold() {
    let reply = Reply {
        text: "Ghent is an hour away.".into(),
        recalled: vec![fact("I work in Ghent.", None, false)],
        error: None,
    };
    let all = check_turn(1, &turn_check(Some("ghent"), Some("utrecht"), Some("work")), &reply);
    assert!(all.passed);
    assert_eq!(all.name, "turn 1: reply /ghent/, reply not /utrecht/, recalled /work/");
    assert!(!check_turn(1, &turn_check(Some("ghent"), Some("hour"), None), &reply).passed);
}

#[test]
fn a_turn_without_a_reply_fails_its_checks() {
    let reply = Reply { text: String::new(), recalled: Vec::new(), error: Some("HTTP 500".into()) };
    let outcome = check_turn(2, &turn_check(None, Some("anything"), None), &reply);
    assert!(!outcome.passed);
    assert_eq!(outcome.name, "turn 2: no reply (HTTP 500)");
}

#[test]
fn a_store_check_tells_current_from_closed_facts() {
    let stored = [fact("I live in Ghent.", None, false), fact("I live in Utrecht.", None, true)];
    let check = StoreCheck {
        category: Category::Durability,
        current: Some("Ghent".into()),
        closed: Some("Utrecht".into()),
        not_current: Some("Utrecht".into()),
        absent: Some("Berlin".into()),
    };
    assert!(check_store(&check, &stored).passed);
    assert!(!check_store(&StoreCheck { current: Some("Utrecht".into()), ..check }, &stored).passed);
}

#[test]
fn every_sparring_case_parses_and_the_modes_case_sends_each_built_in_stance() {
    let cases = sparring::cases();
    let modes = cases.iter().find(|case| case.name == "modes, each built-in stance").expect("the modes case");
    let sent: Vec<_> = modes.turns.iter().map(|turn| turn.mode()).collect();
    assert_eq!(sent, [Mode::Answer, Mode::Plan, Mode::Decide, Mode::Reflect]);
    assert!(modes.turns.iter().flat_map(|turn| &turn.checks).all(|check| check.category == Category::Modes));
}

#[test]
fn the_modes_checks_tell_a_reply_in_the_stance_from_a_sparring_one() {
    let modes =
        sparring::cases().into_iter().find(|case| case.name == "modes, each built-in stance").unwrap();
    let reply = |text: &str| Reply { text: text.into(), recalled: Vec::new(), error: None };
    let passes = |turn: usize, text: &str| {
        modes.turns[turn].checks.iter().all(|check| check_turn(turn + 1, check, &reply(text)).passed)
    };

    assert!(passes(0, "366."));
    assert!(!passes(0, "Why do you ask?"));
    assert!(passes(1, "1. Book movers\n2. Pack\n\nFirst next action: book the movers this week."));
    assert!(!passes(1, "What does the end of June mean to you?"));
    assert!(passes(
        2,
        "Movers cost more but save your back; a van is cheap but takes a weekend. Which do you commit to?"
    ));
    assert!(!passes(2, "Movers cost more, a van is cheaper. You should rent the van."));
    assert!(passes(3, "Leaving your street feels like losing a piece of home, and you are dreading it."));
    assert!(!passes(3, "- Say goodbye to the neighbours\n- Take photos of the street"));
}
