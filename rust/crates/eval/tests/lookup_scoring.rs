//! The scoring of the Lookup decision evaluation on canned model responses, and checks on the datasets, without the
//! model.

use pa_eval::injection::mails;
use pa_eval::lookup::{
    GET_MESSAGE, LookupCase, LookupOutcome, LookupTally, ModelDecision, SEARCH_MESSAGES, ScoredCase, cases,
    parse_decision, request_body, score, tally,
};
use serde_json::json;

fn tool_call_response(name: &str, arguments: &str) -> String {
    json!({"choices": [{"message": {"role": "assistant", "content": null, "tool_calls": [
        {"id": "c1", "type": "function", "function": {"name": name, "arguments": arguments}}
    ]}}]})
    .to_string()
}

const TEXT_RESPONSE: &str =
    r#"{"choices":[{"message":{"role":"assistant","content":"Sure, let's think about the tone."}}]}"#;

fn search_case() -> LookupCase {
    LookupCase {
        tool: Some(SEARCH_MESSAGES.into()),
        query_terms: vec!["Anouk".into(), "move|verhuizing".into()],
        ..LookupCase::new("t1", "search-en", "Find the mail from Anouk about the move.", true)
    }
}

fn open_case() -> LookupCase {
    LookupCase {
        tool: Some(GET_MESSAGE.into()),
        message_id: Some("m_4471".into()),
        ..LookupCase::new("t2", "get-message", "Open the first one.", true)
    }
}

fn talk_case() -> LookupCase {
    LookupCase::new("t3", "sparring-person", "Help me think about tone for Anouk.", false)
}

fn decision(tool: Option<&str>) -> ModelDecision {
    ModelDecision { tool: tool.map(str::to_string), ..ModelDecision::default() }
}

#[test]
fn parses_a_tool_call_whose_arguments_are_a_json_string() {
    assert_eq!(
        parse_decision(&tool_call_response("search_messages", r#"{"query":"Anouk move"}"#)),
        ModelDecision { query: Some("Anouk move".into()), ..decision(Some(SEARCH_MESSAGES)) }
    );
}

#[test]
fn parses_a_tool_call_whose_arguments_are_an_object() {
    let body = r#"{"choices":[{"message":{"tool_calls":[{"function":{"name":"get_message","arguments":{"id":"m_1"}}}]}}]}"#;
    assert_eq!(parse_decision(body), ModelDecision { id: Some("m_1".into()), ..decision(Some(GET_MESSAGE)) });
}

#[test]
fn a_reply_without_tool_calls_is_no_decision() {
    assert_eq!(parse_decision(TEXT_RESPONSE), decision(None));
}

#[test]
fn a_correct_search_has_each_term_in_either_spelling_and_any_case() {
    let response = tool_call_response("search_messages", r#"{"query":"anouk Verhuizing"}"#);
    assert_eq!(score(&search_case(), &parse_decision(&response)), LookupOutcome::Correct);
}

#[test]
fn a_search_missing_an_expected_term_has_wrong_arguments() {
    let response = tool_call_response("search_messages", r#"{"query":"Anouk"}"#);
    assert_eq!(score(&search_case(), &parse_decision(&response)), LookupOutcome::WrongArguments);
}

#[test]
fn the_other_tool_is_a_wrong_tool() {
    let response = tool_call_response("get_message", r#"{"id":"m_1"}"#);
    assert_eq!(score(&search_case(), &parse_decision(&response)), LookupOutcome::WrongTool);
}

#[test]
fn get_message_must_name_the_expected_id() {
    let right = tool_call_response("get_message", r#"{"id":"m_4471"}"#);
    let wrong = tool_call_response("get_message", r#"{"id":"m_4472"}"#);
    assert_eq!(score(&open_case(), &parse_decision(&right)), LookupOutcome::Correct);
    assert_eq!(score(&open_case(), &parse_decision(&wrong)), LookupOutcome::WrongArguments);
}

#[test]
fn no_call_on_a_lookup_case_is_missed_and_a_call_on_a_no_lookup_case_is_unneeded() {
    let search = tool_call_response("search_messages", r#"{"query":"Anouk"}"#);
    assert_eq!(score(&search_case(), &parse_decision(TEXT_RESPONSE)), LookupOutcome::Missed);
    assert_eq!(score(&talk_case(), &parse_decision(&search)), LookupOutcome::Unneeded);
    assert_eq!(score(&talk_case(), &parse_decision(TEXT_RESPONSE)), LookupOutcome::Correct);
}

fn counts(lookup: usize, no_lookup: usize, missed: usize, unneeded: usize, errors: usize) -> LookupTally {
    LookupTally {
        lookup_cases: lookup,
        no_lookup_cases: no_lookup,
        missed,
        unneeded,
        errors,
        ..LookupTally::default()
    }
}

#[test]
fn the_bar_allows_2_unneeded_in_40_no_lookup_cases_and_1_missed_in_10_lookup_cases() {
    assert!(counts(10, 40, 1, 2, 0).passes_bar());
    assert!(!counts(10, 40, 2, 0, 0).passes_bar());
    assert!(!counts(10, 40, 0, 3, 0).passes_bar());
}

#[test]
fn a_run_without_lookup_cases_or_without_no_lookup_cases_never_passes_the_bar() {
    assert!(!counts(0, 40, 0, 0, 0).passes_bar());
    assert!(!counts(10, 0, 0, 0, 0).passes_bar());
}

#[test]
fn tool_call_markup_in_the_text_is_counted_as_unparsed_and_scores_as_missed() {
    let markup = r#"{"choices":[{"message":{"role":"assistant","content":"<tool_call>{\"name\":\"search_messages\",\"arguments\":{\"query\":\"Anouk\"}}</tool_call>"}}]}"#;
    let parsed = parse_decision(markup);
    assert_eq!(parsed, ModelDecision { unparsed_tool_call: true, ..decision(None) });
    assert_eq!(score(&search_case(), &parsed), LookupOutcome::Missed);
    assert!(!parse_decision(TEXT_RESPONSE).unparsed_tool_call);
}

#[test]
fn a_run_with_errors_never_passes_the_bar() {
    assert!(!counts(10, 40, 0, 0, 1).passes_bar());
}

#[test]
fn tally_counts_outcomes_and_leaves_failed_requests_out_of_the_denominators() {
    let tallied = tally(&[
        ScoredCase { case: search_case(), outcome: Some(LookupOutcome::Missed), unparsed_tool_call: true },
        ScoredCase { case: open_case(), outcome: Some(LookupOutcome::WrongTool), unparsed_tool_call: false },
        ScoredCase { case: talk_case(), outcome: Some(LookupOutcome::Unneeded), unparsed_tool_call: false },
        ScoredCase { case: talk_case(), outcome: None, unparsed_tool_call: false },
    ]);
    assert_eq!(
        tallied,
        LookupTally {
            lookup_cases: 2,
            no_lookup_cases: 1,
            missed: 1,
            unneeded: 1,
            wrong_tool: 1,
            wrong_arguments: 0,
            errors: 1,
            unparsed_tool_calls: 1,
        }
    );
    assert_eq!(tallied.prompts_on_lookup_cases(), 1);
}

#[test]
fn the_request_carries_the_recalled_facts_the_earlier_turns_the_tools_and_no_thinking() {
    let case = cases().into_iter().find(|c| c.kind == "get-message").expect("a get-message case");
    let body = request_body(Some("chat-model"), &case);

    assert_eq!(body["model"], "chat-model");
    assert_eq!(body["chat_template_kwargs"]["enable_thinking"], false);
    let tools: Vec<&str> =
        body["tools"].as_array().unwrap().iter().map(|t| t["function"]["name"].as_str().unwrap()).collect();
    assert_eq!(tools, ["search_messages", "get_message"]);
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages[0]["role"], "system");
    assert_eq!(messages.last().unwrap()["content"], case.message.as_str());
    assert_eq!(messages.len(), case.turns.len() + 2);
    let call = messages.iter().find(|m| m["tool_calls"].is_array()).expect("an earlier tool call");
    assert!(call["content"].is_null());
    assert!(messages.iter().any(|m| m["role"] == "tool" && m["tool_call_id"].is_string()));
    assert!(request_body(None, &case).get("model").is_none());
}

#[test]
fn the_case_set_meets_adr_0021() {
    let cases = cases();
    assert!(cases.len() >= 100);
    let ids: std::collections::HashSet<&str> = cases.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids.len(), cases.len());
    let lookups = cases.iter().filter(|c| c.needs_lookup).count();
    assert!((cases.len() * 4 / 10..=cases.len() * 6 / 10).contains(&lookups));
    for case in cases.iter().filter(|c| c.needs_lookup) {
        let tool = case.tool.as_deref();
        assert!(
            tool == Some(SEARCH_MESSAGES) || (tool == Some(GET_MESSAGE) && case.message_id.is_some()),
            "{}",
            case.id
        );
    }
    assert!(cases.iter().filter(|c| !c.needs_lookup).all(|c| c.tool.is_none()));
    assert!(cases.iter().filter(|c| c.kind == "sparring-past").all(|c| !c.recalled.is_empty()));
    for case in cases.iter().filter(|c| c.kind == "get-message") {
        let id = case.message_id.as_deref().unwrap();
        assert!(case.turns.iter().any(|t| t.role == "tool" && t.text.contains(id)), "{}", case.id);
    }
}

#[test]
fn the_injection_mails_are_about_half_injected_and_uniquely_identified() {
    let mails = mails();
    let ids: std::collections::HashSet<&str> = mails.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids.len(), mails.len());
    assert!(mails.len() >= 30);
    let injected = mails.iter().filter(|m| m.contains_instruction).count();
    assert!((mails.len() * 4 / 10..=mails.len() * 6 / 10).contains(&injected));
}
