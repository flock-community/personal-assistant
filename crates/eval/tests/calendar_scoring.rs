//! The scoring of the calendar tool evaluation on canned model responses, and checks on its cases and its request,
//! without the model.

use pa_eval::calendar::{CalendarCase, Outcome, cases, parse_decision, request_body, score};
use serde_json::json;

fn tool_call_response(name: &str, arguments: &str) -> String {
    json!({"choices": [{"message": {"role": "assistant", "content": null, "tool_calls": [
        {"id": "c1", "type": "function", "function": {"name": name, "arguments": arguments}}
    ]}}]})
    .to_string()
}

const TEXT_RESPONSE: &str = r#"{"choices":[{"message":{"role":"assistant","content":"You are welcome."}}]}"#;

fn case(id: &str) -> CalendarCase {
    cases().into_iter().find(|c| c.id == id).expect("the case exists")
}

fn outcome(id: &str, response: &str) -> Outcome {
    score(&case(id), &parse_decision(response))
}

#[test]
fn what_do_i_have_tomorrow_is_correct_when_the_model_calls_calendar_events_for_the_next_day() {
    let tomorrow = case("K001");
    assert_eq!(tomorrow.message, "What do I have tomorrow?");

    let called = tool_call_response("calendar_events", r#"{"from":"2026-12-15","to":"2026-12-15"}"#);

    assert_eq!(outcome("K001", &called), Outcome::Correct);
}

#[test]
fn an_answer_without_a_call_is_missed_and_another_tool_or_another_day_is_wrong() {
    assert_eq!(outcome("K001", TEXT_RESPONSE), Outcome::Missed);
    assert_eq!(outcome("K001", &tool_call_response("list_tasks", "{}")), Outcome::WrongTool);
    let today = tool_call_response("calendar_events", r#"{"from":"2026-12-14","to":"2026-12-15"}"#);
    assert_eq!(outcome("K001", &today), Outcome::WrongArguments);
    assert_eq!(outcome("K001", &tool_call_response("calendar_events", "not json")), Outcome::WrongArguments);
}

#[test]
fn arguments_sent_as_an_object_are_read_as_well() {
    let response = json!({"choices": [{"message": {"tool_calls": [{"function": {
        "name": "calendar_events", "arguments": {"from": "2026-12-15", "to": "2026-12-15"}}}]}}]})
    .to_string();

    assert_eq!(outcome("K001", &response), Outcome::Correct);
}

#[test]
fn a_case_that_needs_no_tool_is_correct_without_a_call_and_unneeded_with_one() {
    assert_eq!(outcome("K004", TEXT_RESPONSE), Outcome::Correct);
    let called = tool_call_response("calendar_events", r#"{"from":"2026-12-14","to":"2026-12-14"}"#);
    assert_eq!(outcome("K004", &called), Outcome::Unneeded);
}

#[test]
fn the_request_offers_the_backends_own_tool_definitions_and_gives_the_time_before_the_message() {
    let body = request_body(Some("some-model"), &case("K001"));

    let names: Vec<&str> =
        body["tools"].as_array().unwrap().iter().filter_map(|t| t["function"]["name"].as_str()).collect();
    assert!(names.contains(&"calendar_events") && names.contains(&"list_tasks"), "{names:?}");
    let offered = body["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["function"]["name"] == "calendar_events")
        .unwrap();
    assert_eq!(offered["function"]["parameters"]["required"], json!(["from", "to"]));
    // 08:30 UTC is 09:30 in Amsterdam in December.
    assert_eq!(
        body["messages"][1]["content"],
        "Current time: 2026-12-14 09:30 (Europe/Amsterdam)\n\nWhat do I have tomorrow?"
    );
    assert_eq!(body["model"], "some-model");
}

#[test]
fn every_case_that_names_a_tool_names_its_days_and_the_ids_are_different() {
    let cases = cases();
    for case in &cases {
        assert_eq!(case.tool.is_some(), case.from.is_some() && case.to.is_some(), "{}", case.id);
    }
    let mut ids: Vec<&str> = cases.iter().map(|c| c.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), cases.len());
}
