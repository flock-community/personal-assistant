//! The scoring, threshold choice and state rendering of the router evaluations, on canned numbers, without the
//! router.

use pa_eval::lookup::{LookupCase, LookupOutcome, LookupTally, LookupToolCall, LookupTurn, SEARCH_MESSAGES};
use pa_eval::router::{
    RouterAnswer, ThresholdSample, choose_threshold, lookup_tally, parse_router_answer, percentile,
    render_router_state, score_router, split_halves,
};

fn search() -> LookupCase {
    LookupCase {
        tool: Some(SEARCH_MESSAGES.into()),
        query_terms: vec!["Anouk".into()],
        ..LookupCase::new("t1", "search-en", "Find the mail from Anouk.", true)
    }
}

fn talk() -> LookupCase {
    LookupCase::new("t2", "smalltalk", "Tell me a joke.", false)
}

fn sample(id: &str, positive: bool, p_yes: f64) -> ThresholdSample {
    ThresholdSample { id: id.into(), positive, p_yes }
}

#[test]
fn a_lookup_case_needs_p_yes_at_or_above_the_threshold_and_a_miss_is_missed() {
    assert_eq!(score_router(&search(), 0.5, 0.5), LookupOutcome::Correct);
    assert_eq!(score_router(&search(), 0.49, 0.5), LookupOutcome::Missed);
}

#[test]
fn a_no_lookup_case_at_or_above_the_threshold_is_unneeded() {
    assert_eq!(score_router(&talk(), 0.5, 0.5), LookupOutcome::Unneeded);
    assert_eq!(score_router(&talk(), 0.1, 0.5), LookupOutcome::Correct);
}

#[test]
fn the_router_tally_never_has_wrong_tool_or_wrong_arguments_and_reuses_the_adr_0021_bar() {
    let cases: Vec<LookupCase> = (1..=10)
        .map(|i| LookupCase { id: format!("l{i}"), ..search() })
        .chain((1..=40).map(|i| LookupCase { id: format!("n{i}"), ..talk() }))
        .collect();
    let tallied = lookup_tally(&cases, |c| if c.needs_lookup { 0.9 } else { 0.1 }, 0.5);
    assert_eq!(tallied, LookupTally { lookup_cases: 10, no_lookup_cases: 40, ..LookupTally::default() });
    assert!(tallied.passes_bar());
    assert!(!lookup_tally(&cases, |_| 0.9, 0.5).passes_bar());
}

#[test]
fn the_split_is_deterministic_covers_every_item_once_and_keeps_the_class_mix_in_both_halves() {
    let items: Vec<ThresholdSample> =
        (1..=20).map(|i| sample(&format!("s{i:02}"), i % 2 == 0, 0.5)).collect();
    let reversed: Vec<ThresholdSample> = items.iter().rev().cloned().collect();
    let (a, b) = split_halves(&reversed, |s| s.id.clone(), |s| s.positive);
    let mut all: Vec<String> = a.iter().chain(&b).map(|s| s.id.clone()).collect();
    all.sort();
    assert_eq!(all, items.iter().map(|s| s.id.clone()).collect::<Vec<_>>());
    assert_eq!(a.iter().filter(|s| s.positive).count(), 5);
    assert_eq!(b.iter().filter(|s| s.positive).count(), 5);
    assert_eq!(split_halves(&items, |s| s.id.clone(), |s| s.positive), (a, b));
}

#[test]
fn choose_threshold_separates_the_classes_when_they_separate() {
    let samples =
        [sample("a", true, 0.9), sample("b", true, 0.2), sample("c", false, 0.1), sample("d", false, 0.05)];
    assert_eq!(choose_threshold(&samples), 0.2);
}

#[test]
fn choose_threshold_prefers_the_value_nearest_one_half_on_a_tie() {
    assert_eq!(choose_threshold(&[sample("a", true, 0.9), sample("b", false, 0.1)]), 0.5);
}

#[test]
fn percentile_takes_the_nearest_rank() {
    let values = [10.0, 20.0, 30.0, 40.0, 50.0];
    assert_eq!(percentile(&values, 0.5), 30.0);
    assert_eq!(percentile(&values, 0.95), 40.0);
}

#[test]
fn parses_the_router_answer() {
    assert_eq!(
        parse_router_answer(
            r#"{"p_yes":0.25,"forward_ms":12.5,"total_ms":13.0,"weights_bytes":100,"peak_mlx_bytes":200}"#
        ),
        RouterAnswer { p_yes: 0.25, forward_ms: 12.5, total_ms: 13.0, weights_bytes: 100, peak_bytes: 200 }
    );
}

#[test]
fn the_state_holds_recalled_facts_earlier_turns_with_tool_calls_and_the_message() {
    let turn = |role: &str, text: &str| LookupTurn {
        role: role.into(),
        text: text.into(),
        tool_calls: Vec::new(),
        tool_call_id: None,
    };
    let case = LookupCase {
        tool: Some(SEARCH_MESSAGES.into()),
        turns: vec![
            turn("user", "Find the mail from Anouk."),
            LookupTurn {
                tool_calls: vec![LookupToolCall {
                    id: "c1".into(),
                    name: SEARCH_MESSAGES.into(),
                    arguments: r#"{"query":"Anouk"}"#.into(),
                }],
                ..turn("assistant", "")
            },
            LookupTurn { tool_call_id: Some("c1".into()), ..turn("tool", "[m_1] Moving day") },
            turn("assistant", "Found one."),
        ],
        recalled: vec!["The user is moving in March.".into()],
        ..LookupCase::new("t3", "followup-search", "And the date?", true)
    };
    let state = render_router_state(&case);
    assert!(state.contains("- The user is moving in March."));
    assert!(state.contains("User: Find the mail from Anouk."));
    assert!(state.contains(r#"Assistant called search_messages with {"query":"Anouk"}"#));
    assert!(state.contains("Mailbox tool result: [m_1] Moving day"));
    assert!(state.contains("Assistant: Found one."));
    assert!(state.ends_with("Latest Message from the user: And the date?"));
    assert!(!render_router_state(&talk()).contains("Conversation so far"));
}
