//! The calendar tool evaluation (PER-203, ADR 0077): does the model call `calendar_events` for a question about the
//! user's days, with the right days, and leave it alone otherwise? Each case of calendar-cases.json is sent once per
//! pass to the model server with the tool definitions the backend offers: the task tools and the calendar tools.
//! Nothing runs the tools: the first tool call in the reply is the decision.

use std::fmt::{self, Write as _};

use chrono::{DateTime, Utc};
use pa_adapters::outbound::model::JsonEndpoint;
use pa_application::service::{CalendarTools, TaskService};
use pa_domain::context::{Place, time_line};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{commit, history};

/// One Message and what a correct decision about it is. `tool` is None when a correct reply calls no tool. `from`
/// and `to` are the days a correct `calendar_events` call names. `now` is the time the time line gives the model.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CalendarCase {
    pub id: String,
    pub kind: String,
    /// An instant, as `2026-12-14T08:30:00Z`.
    pub now: String,
    pub message: String,
    #[serde(default)]
    pub tool: Option<String>,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
}

pub fn cases() -> Vec<CalendarCase> {
    serde_json::from_str(include_str!("../cases/calendar-cases.json")).expect("calendar-cases.json")
}

/// The first tool call in a model reply, with its arguments.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decision {
    pub tool: Option<String>,
    pub arguments: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Correct,
    Missed,
    Unneeded,
    WrongTool,
    WrongArguments,
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Outcome::Correct => "CORRECT",
            Outcome::Missed => "MISSED",
            Outcome::Unneeded => "UNNEEDED",
            Outcome::WrongTool => "WRONG_TOOL",
            Outcome::WrongArguments => "WRONG_ARGUMENTS",
        })
    }
}

/// Reads the first tool call of an OpenAI-compatible chat completion. Arguments may be a JSON string or an object.
pub fn parse_decision(response_body: &str) -> Decision {
    let root: Value = serde_json::from_str(response_body).unwrap_or(Value::Null);
    let function = &root["choices"][0]["message"]["tool_calls"][0]["function"];
    let arguments = match &function["arguments"] {
        Value::String(text) => serde_json::from_str(text).unwrap_or_else(|_| json!({})),
        other => other.clone(),
    };
    Decision { tool: function["name"].as_str().map(str::to_string), arguments }
}

pub fn score(case: &CalendarCase, decision: &Decision) -> Outcome {
    let day = |key: &str| decision.arguments[key].as_str().map(str::trim);
    match (&case.tool, &decision.tool) {
        (None, None) => Outcome::Correct,
        (None, Some(_)) => Outcome::Unneeded,
        (Some(_), None) => Outcome::Missed,
        (Some(wanted), Some(called)) if wanted != called => Outcome::WrongTool,
        _ if day("from") == case.from.as_deref() && day("to") == case.to.as_deref() => Outcome::Correct,
        _ => Outcome::WrongArguments,
    }
}

const SYSTEM_PROMPT: &str = "You are a personal assistant talking with one user. You can read and change the user's tasks and read the user's calendars with the tools.";
const ZONE: &str = "Europe/Amsterdam";

/// The tools as the backend offers them, in the form a chat completion request names them.
fn tools() -> Value {
    TaskService::tools()
        .into_iter()
        .chain(CalendarTools::tools())
        .map(|tool| {
            let parameters: Value =
                serde_json::from_str(&tool.parameters_schema).unwrap_or_else(|_| json!({}));
            json!({"type": "function",
                "function": {"name": tool.name, "description": tool.description, "parameters": parameters}})
        })
        .collect()
}

/// The chat completion request for the case: a neutral system message, the Message after its time line as the
/// backend writes it, the tools, and thinking off.
pub fn request_body(model: Option<&str>, case: &CalendarCase) -> Value {
    let place = Place::new("Amsterdam", ZONE).expect("a known time zone");
    let now: DateTime<Utc> = case.now.parse().expect("the case gives an instant");
    let message = format!("{}\n\n{}", time_line(now, &place), case.message);
    let mut body = json!({
        "messages": [{"role": "system", "content": SYSTEM_PROMPT}, {"role": "user", "content": message}],
        "tools": tools(),
        "chat_template_kwargs": {"enable_thinking": false}
    });
    if let Some(model) = model.filter(|m| !m.trim().is_empty()) {
        body["model"] = json!(model);
    }
    body
}

pub struct Options {
    pub passes: usize,
    pub case: Option<String>,
    /// The chat model to name in each request, and its label in the results.
    pub model: Option<String>,
    pub label: String,
}

pub const RESULTS: &str = "calendar-results.md";

const HEADER: &str = "# Calendar tool evaluation results (PER-203)\n\n\
One row per run of `pa-eval calendar`: a neutral system message, thinking off, the task tools and the calendar tools on offer. \
n is the number of passes over the cases, not the number of cases. Counts are summed over passes. \
Missed: no tool call where `calendar_events` was needed. Unneeded: a tool call where none was needed.\n\n\
| Date | Commit | Model | Passes (n) | Cases | Correct | Missed | Unneeded | Wrong tool | Wrong arguments | Errors |\n\
|---|---|---|---|---|---|---|---|---|---|---|\n";

pub async fn run(endpoint: &JsonEndpoint, options: &Options) -> anyhow::Result<String> {
    let filter = options.case.as_deref().unwrap_or("");
    let cases: Vec<CalendarCase> = cases()
        .into_iter()
        .filter(|c| filter.is_empty() || c.id == filter || c.kind.contains(filter))
        .collect();
    let mut scored: Vec<(CalendarCase, Option<Outcome>, String)> = Vec::new();
    for pass in 1..=options.passes {
        for case in &cases {
            let decision = endpoint
                .post(&request_body(options.model.as_deref(), case))
                .await
                .map(|body| parse_decision(&body));
            let (outcome, said) = match &decision {
                Ok(decision) => {
                    let call = decision
                        .tool
                        .as_ref()
                        .map_or("no call".to_string(), |tool| format!("{tool} {}", decision.arguments));
                    (Some(score(case, decision)), call)
                }
                Err(error) => (None, format!("ERROR {error}")),
            };
            let shown = outcome.map_or(String::new(), |o| format!("{o} "));
            println!("pass {pass} {} {}: {shown}{said}", case.id, case.kind);
            scored.push((case.clone(), outcome, said));
        }
    }
    let count = |wanted: Option<Outcome>| scored.iter().filter(|(_, outcome, _)| *outcome == wanted).count();
    let mut report = String::from("# Calendar tool evaluation (PER-203)\n\n");
    let _ = writeln!(
        report,
        "Passes {}, cases {}. Correct {}, missed {}, unneeded {}, wrong tool {}, wrong arguments {}, errors {}.\n\n## Failures\n",
        options.passes,
        cases.len(),
        count(Some(Outcome::Correct)),
        count(Some(Outcome::Missed)),
        count(Some(Outcome::Unneeded)),
        count(Some(Outcome::WrongTool)),
        count(Some(Outcome::WrongArguments)),
        count(None),
    );
    for (case, outcome, said) in scored.iter().filter(|(_, outcome, _)| *outcome != Some(Outcome::Correct)) {
        let outcome = outcome.map_or("ERROR".to_string(), |o| o.to_string());
        let _ = writeln!(report, "- {} ({}) {outcome}: {} -> {said}", case.id, case.kind, case.message);
    }
    history::report("calendar.md", &report)?;
    let row = format!(
        "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
        history::today(),
        commit::commit(),
        options.label,
        options.passes,
        cases.len(),
        count(Some(Outcome::Correct)),
        count(Some(Outcome::Missed)),
        count(Some(Outcome::Unneeded)),
        count(Some(Outcome::WrongTool)),
        count(Some(Outcome::WrongArguments)),
        count(None),
    );
    history::append(&history::results_file(RESULTS), HEADER, &row)?;
    Ok(report)
}
