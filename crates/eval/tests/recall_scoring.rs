//! The reading and scoring of the Recall evaluation on assembled Contexts, without the model.

use chrono::DateTime;
use pa_domain::context::Context;
use pa_domain::model::{Message, MessageId, UserMessage};
use std::collections::HashMap;
use std::sync::Arc;

use pa_application::settings::Settings;
use pa_application::testing::ScriptedModel;
use pa_eval::recall::{
    RecallCase, RecallKind, Search, SeededFact, cases, judge, run_case, scores, shown_and_recalled,
};

fn case(kind: RecallKind, expected: &[&str], outranks: &[&str], cut_by_cap: bool) -> RecallCase {
    RecallCase {
        name: "case".into(),
        kind,
        facts: Vec::new(),
        history: Vec::new(),
        answered: None,
        batch: vec!["question".into()],
        expected: expected.iter().map(|k| k.to_string()).collect(),
        outranks: outranks.iter().map(|k| k.to_string()).collect(),
        cut_by_cap,
    }
}

fn keys(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| k.to_string()).collect()
}

#[test]
fn reads_part_2_from_the_system_text_and_part_4_from_the_first_current_message() {
    let context = Context {
        system: "framing\n\nWhat the user has told you about their life, one per line (date · provenance · statement). Let it shape your replies; do not recite it:\n2025-01-01 · asserted · I live in Utrecht.\n2025-02-01 · asserted · I have a dog.\n\nmore".into(),
        messages: vec![Message::User(UserMessage::new(
            MessageId::mint(),
            DateTime::UNIX_EPOCH,
            "It is Monday.\n\nFacts the user stated earlier, one per line (date · provenance · statement):\n2026-01-01 · asserted · Mila plays piano · with Marloes.\n\nWhat was her name?",
        ))],
        media: Default::default(),
    };
    let (shown, recalled) = shown_and_recalled(&context);
    assert_eq!(shown, keys(&["I live in Utrecht.", "I have a dog."]));
    assert_eq!(recalled, keys(&["Mila plays piano · with Marloes."]));
}

#[test]
fn a_context_without_either_part_has_empty_lists() {
    let context = Context { system: "framing".into(), messages: Vec::new(), media: Default::default() };
    assert_eq!(shown_and_recalled(&context), (Vec::new(), Vec::new()));
}

#[test]
fn a_single_fact_case_passes_when_every_expected_fact_ranks_above_the_ones_it_outranks() {
    let single = case(RecallKind::Single, &["a"], &["b"], false);
    let passed = judge(&single, Vec::new(), keys(&["x", "a", "b"]));
    assert!(passed.hit);
    assert_eq!(passed.ranks, vec![("a".to_string(), Some(2))]);
    assert_eq!(passed.unexpected_above, 1);
    assert!(!judge(&single, Vec::new(), keys(&["b", "a"])).hit);
    let missed = judge(&single, Vec::new(), keys(&["x", "y"]));
    assert!(!missed.hit);
    assert_eq!(missed.unexpected_above, 2);
}

#[test]
fn a_temporal_case_passes_on_reaching_part_4_alone() {
    assert!(judge(&case(RecallKind::Temporal, &["a"], &["b"], false), Vec::new(), keys(&["b", "a"])).hit);
}

#[test]
fn an_abstention_case_allows_at_most_three_unexpected_facts() {
    let abstention = case(RecallKind::Abstention, &[], &[], false);
    assert!(judge(&abstention, Vec::new(), keys(&["x", "y", "z"])).hit);
    assert!(!judge(&abstention, Vec::new(), keys(&["w", "x", "y", "z"])).hit);
}

#[test]
fn a_backstory_fact_must_be_shown_and_not_recalled_unless_the_cap_cut_it() {
    let shown = case(RecallKind::Backstory, &["a"], &[], false);
    assert!(judge(&shown, keys(&["a"]), Vec::new()).hit);
    assert!(!judge(&shown, keys(&["a"]), keys(&["a"])).hit);
    let cut = case(RecallKind::Backstory, &["a"], &[], true);
    assert!(judge(&cut, Vec::new(), keys(&["a"])).hit);
    assert!(!judge(&cut, keys(&["a"]), keys(&["a"])).hit);
}

#[test]
fn scores_give_passed_cases_and_the_mean_and_max_unexpected_per_kind_then_in_total() {
    let single = case(RecallKind::Single, &["a"], &[], false);
    let outcomes =
        [judge(&single, Vec::new(), keys(&["a"])), judge(&single, Vec::new(), keys(&["x", "y", "z"]))];
    let scored = scores(&outcomes);
    assert_eq!(scored.len(), RecallKind::ALL.len() + 1);
    assert_eq!(scored[0], "1/2 (1.5, max 3)");
    assert_eq!(scored[1], "-");
    assert_eq!(scored.last().unwrap(), "1/2 (1.5, max 3)");
}

fn seeded(key: &str, statement: &str, backstory: bool) -> SeededFact {
    SeededFact {
        key: key.into(),
        statement: statement.into(),
        days_ago: 40,
        thread: Some("Family".into()),
        preference: false,
        backstory,
        superseded_days_ago: None,
        about: None,
        linked_to: None,
    }
}

#[tokio::test]
async fn a_case_runs_through_the_real_recall_and_context_assembly_and_stops_before_the_reply() {
    let model = Arc::new(ScriptedModel::default());
    let background = [seeded("home", "I live in Utrecht with my partner Anouk.", true)];
    let piano = RecallCase {
        facts: vec![seeded(
            "piano",
            "My daughter Mila started piano lessons with a teacher called Marloes.",
            false,
        )],
        batch: vec!["Mila has her piano lesson tomorrow, what was her teacher's name again?".into()],
        ..case(RecallKind::Single, &["piano"], &[], false)
    };

    let outcome = run_case(
        model.clone(),
        Search::Keyword,
        &Settings::default(),
        &mut HashMap::new(),
        &background,
        &piano,
    )
    .await
    .unwrap();

    assert_eq!(outcome.shown, keys(&["home"]));
    assert_eq!(outcome.recalled, keys(&["piano"]));
    assert!(outcome.hit);
    assert!(model.contexts.lock().unwrap().is_empty(), "the reply never reached the model");
}

#[test]
fn the_case_file_parses_and_no_case_repeats_a_statement() {
    let all = cases();
    assert!(!all.cases.is_empty());
    for case in &all.cases {
        let mut statements: Vec<&str> =
            all.background.iter().chain(&case.facts).map(|f| f.statement.as_str()).collect();
        let count = statements.len();
        statements.sort_unstable();
        statements.dedup();
        assert_eq!(statements.len(), count, "{}", case.name);
    }
}
