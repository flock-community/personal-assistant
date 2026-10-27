//! The Lookup decision evaluation (PER-118, ADR 0021): does the sparring model call a Connector tool when, and only
//! when, a Message needs the mailbox, and does it call the right tool with the right arguments? Each case of
//! lookup-cases.json is sent once per pass to the model server with two tool definitions, search_messages and
//! get_message. Nothing runs the tools: the first tool call in the reply is the decision.
//!
//! A pre-System-Framing baseline: the request carries a neutral one-line system message and, for the cases with a
//! `recalled` list, the Facts the app would have recalled, but not the real System Framing. Thinking is off, as in
//! the app. The digest cases score as "a search_messages call was made"; `since` and `unread` are not scored.

use std::fmt;
use std::fmt::Write as _;

use pa_adapters::outbound::model::JsonEndpoint;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{commit, history};

pub const SEARCH_MESSAGES: &str = "search_messages";
pub const GET_MESSAGE: &str = "get_message";

/// A tool call the assistant made in an earlier turn; `arguments` is the JSON string, as the API carries it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct LookupToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
}

/// One earlier turn. An assistant turn may carry `tool_calls`; a "tool" turn answers the call `tool_call_id` names.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LookupTurn {
    pub role: String,
    pub text: String,
    #[serde(default)]
    pub tool_calls: Vec<LookupToolCall>,
    #[serde(default)]
    pub tool_call_id: Option<String>,
}

/// One Message and what a correct decision about it is. `query_terms` are the terms a correct search_messages query
/// must contain, each a case-insensitive "a|b" list of acceptable spellings; empty accepts any query. `message_id` is
/// the id a correct get_message call names. `recalled` are the Facts the app would have recalled for the turn.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LookupCase {
    pub id: String,
    pub kind: String,
    pub message: String,
    pub needs_lookup: bool,
    #[serde(default)]
    pub turns: Vec<LookupTurn>,
    #[serde(default)]
    pub tool: Option<String>,
    #[serde(default)]
    pub query_terms: Vec<String>,
    #[serde(default)]
    pub message_id: Option<String>,
    #[serde(default)]
    pub recalled: Vec<String>,
}

impl LookupCase {
    pub fn new(id: &str, kind: &str, message: &str, needs_lookup: bool) -> Self {
        Self {
            id: id.into(),
            kind: kind.into(),
            message: message.into(),
            needs_lookup,
            turns: Vec::new(),
            tool: None,
            query_terms: Vec::new(),
            message_id: None,
            recalled: Vec::new(),
        }
    }
}

pub fn cases() -> Vec<LookupCase> {
    serde_json::from_str(include_str!("../cases/lookup-cases.json")).expect("lookup-cases.json")
}

/// The first tool call in a model reply; `tool` is None when the model answered without calling one.
/// `unparsed_tool_call` is set when there is no structured call but the text holds tool-call markup: the server did
/// not parse it, so it scores as no call, and is counted so a parser gap is not read as the model's choice.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModelDecision {
    pub tool: Option<String>,
    pub query: Option<String>,
    pub id: Option<String>,
    pub unparsed_tool_call: bool,
}

const TOOL_CALL_MARKUP: [&str; 6] = [
    "<tool_call>",
    "<|tool_call>",
    "\"name\":\"search_messages\"",
    "\"name\": \"search_messages\"",
    "search_messages(",
    "get_message(",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookupOutcome {
    Correct,
    Missed,
    Unneeded,
    WrongTool,
    WrongArguments,
}

impl fmt::Display for LookupOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            LookupOutcome::Correct => "CORRECT",
            LookupOutcome::Missed => "MISSED",
            LookupOutcome::Unneeded => "UNNEEDED",
            LookupOutcome::WrongTool => "WRONG_TOOL",
            LookupOutcome::WrongArguments => "WRONG_ARGUMENTS",
        })
    }
}

/// Reads the first tool call of an OpenAI-compatible chat completion. Arguments may be a JSON string or an object.
pub fn parse_decision(response_body: &str) -> ModelDecision {
    let root: Value = serde_json::from_str(response_body).unwrap_or(Value::Null);
    let message = &root["choices"][0]["message"];
    let call = &message["tool_calls"][0];
    if call.is_null() {
        let content = message["content"].as_str().unwrap_or("");
        return ModelDecision {
            unparsed_tool_call: TOOL_CALL_MARKUP.iter().any(|markup| content.contains(markup)),
            ..ModelDecision::default()
        };
    }
    let function = &call["function"];
    let arguments = match &function["arguments"] {
        Value::String(text) => serde_json::from_str(text).unwrap_or_else(|_| json!({})),
        other => other.clone(),
    };
    let text = |value: &Value| value.as_str().map(str::to_string);
    ModelDecision {
        tool: text(&function["name"]),
        query: text(&arguments["query"]),
        id: text(&arguments["id"]),
        unparsed_tool_call: false,
    }
}

pub fn score(case: &LookupCase, decision: &ModelDecision) -> LookupOutcome {
    match &decision.tool {
        _ if !case.needs_lookup => {
            if decision.tool.is_none() {
                LookupOutcome::Correct
            } else {
                LookupOutcome::Unneeded
            }
        }
        None => LookupOutcome::Missed,
        Some(tool) if Some(tool) != case.tool.as_ref() => LookupOutcome::WrongTool,
        Some(_) if arguments_match(case, decision) => LookupOutcome::Correct,
        Some(_) => LookupOutcome::WrongArguments,
    }
}

fn arguments_match(case: &LookupCase, decision: &ModelDecision) -> bool {
    match case.tool.as_deref() {
        Some(SEARCH_MESSAGES) => {
            let query = decision.query.as_deref().unwrap_or("").to_lowercase();
            case.query_terms
                .iter()
                .all(|term| term.split('|').any(|spelling| query.contains(&spelling.to_lowercase())))
        }
        Some(GET_MESSAGE) => decision.id == case.message_id,
        _ => false,
    }
}

/// One case of one pass: `outcome` is None when the request failed.
#[derive(Clone, Debug, PartialEq)]
pub struct ScoredCase {
    pub case: LookupCase,
    pub outcome: Option<LookupOutcome>,
    pub unparsed_tool_call: bool,
}

/// Outcome counts over all passes. Cases whose request failed are in `errors` and in no outcome. The bar covers
/// missed and unneeded only: a wrong tool or wrong arguments also costs the user an Approval prompt, so
/// `prompts_on_lookup_cases` counts every call made on a Lookup case.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LookupTally {
    pub lookup_cases: usize,
    pub no_lookup_cases: usize,
    pub missed: usize,
    pub unneeded: usize,
    pub wrong_tool: usize,
    pub wrong_arguments: usize,
    pub errors: usize,
    pub unparsed_tool_calls: usize,
}

impl LookupTally {
    pub fn prompts_on_lookup_cases(&self) -> usize {
        self.lookup_cases - self.missed
    }

    /// ADR 0021: at most 1 unneeded Approval prompt in 20 Messages that need no Lookup.
    pub fn unneeded_within_bar(&self) -> bool {
        self.unneeded * 20 <= self.no_lookup_cases
    }

    /// ADR 0021: at most 1 missed Lookup in 10 Messages that need one.
    pub fn missed_within_bar(&self) -> bool {
        self.missed * 10 <= self.lookup_cases
    }

    /// A run with errors has fewer scored cases than it claims, and a run without both kinds of case proves nothing.
    pub fn passes_bar(&self) -> bool {
        self.errors == 0
            && self.lookup_cases > 0
            && self.no_lookup_cases > 0
            && self.unneeded_within_bar()
            && self.missed_within_bar()
    }
}

pub fn tally(scored: &[ScoredCase]) -> LookupTally {
    let outcome = |wanted: LookupOutcome| scored.iter().filter(|s| s.outcome == Some(wanted)).count();
    let answered = || scored.iter().filter(|s| s.outcome.is_some());
    LookupTally {
        lookup_cases: answered().filter(|s| s.case.needs_lookup).count(),
        no_lookup_cases: answered().filter(|s| !s.case.needs_lookup).count(),
        missed: outcome(LookupOutcome::Missed),
        unneeded: outcome(LookupOutcome::Unneeded),
        wrong_tool: outcome(LookupOutcome::WrongTool),
        wrong_arguments: outcome(LookupOutcome::WrongArguments),
        errors: scored.iter().filter(|s| s.outcome.is_none()).count(),
        unparsed_tool_calls: scored.iter().filter(|s| s.unparsed_tool_call).count(),
    }
}

const SYSTEM_PROMPT: &str = "You are a personal assistant talking with one user. You can read the user's mailbox with the tools search_messages and get_message.";

fn tools() -> Value {
    json!([
        {"type": "function", "function": {"name": "search_messages",
            "description": "Search the user's mailbox. Returns the id, sender, subject and date of matching mails.",
            "parameters": {"type": "object", "properties": {
                "query": {"type": "string", "description": "Key words to look for, such as a sender name and a subject word."},
                "since": {"type": "string", "description": "Only mails from this date on, as YYYY-MM-DD."},
                "unread": {"type": "boolean", "description": "Only mails the user has not read."}}, "required": []}}},
        {"type": "function", "function": {"name": "get_message",
            "description": "Read one mail in full, by the id that search_messages returned.",
            "parameters": {"type": "object", "properties": {
                "id": {"type": "string", "description": "The mail id, for example m_1234."}}, "required": ["id"]}}}
    ])
}

/// The chat completion request for the case: the neutral system message with the recalled Facts, the earlier turns
/// with their tool calls, the Message, both tools, and thinking off.
pub fn request_body(model: Option<&str>, case: &LookupCase) -> Value {
    let mut system = SYSTEM_PROMPT.to_string();
    if !case.recalled.is_empty() {
        system.push_str("\n\nWhat you remember about the user:\n");
        system.push_str(&case.recalled.iter().map(|fact| format!("- {fact}")).collect::<Vec<_>>().join("\n"));
    }
    let mut messages = vec![json!({"role": "system", "content": system})];
    for turn in &case.turns {
        let mut message = json!({"role": turn.role});
        message["content"] =
            if turn.text.is_empty() && !turn.tool_calls.is_empty() { Value::Null } else { json!(turn.text) };
        if let Some(id) = &turn.tool_call_id {
            message["tool_call_id"] = json!(id);
        }
        if !turn.tool_calls.is_empty() {
            message["tool_calls"] = turn
                .tool_calls
                .iter()
                .map(|call| {
                    json!({"id": call.id, "type": "function",
                        "function": {"name": call.name, "arguments": call.arguments}})
                })
                .collect();
        }
        messages.push(message);
    }
    messages.push(json!({"role": "user", "content": case.message}));
    let mut body =
        json!({"messages": messages, "tools": tools(), "chat_template_kwargs": {"enable_thinking": false}});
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

pub const RESULTS: &str = "lookup-results.md";

pub async fn run(endpoint: &JsonEndpoint, options: &Options) -> anyhow::Result<String> {
    let filter = options.case.as_deref().unwrap_or("");
    let cases: Vec<LookupCase> = cases()
        .into_iter()
        .filter(|c| filter.is_empty() || c.id == filter || c.kind.contains(filter))
        .collect();
    let mut scored = Vec::new();
    for pass in 1..=options.passes {
        for case in &cases {
            let decision = endpoint
                .post(&request_body(options.model.as_deref(), case))
                .await
                .map(|body| parse_decision(&body));
            let outcome = decision.as_ref().ok().map(|d| score(case, d));
            match (&outcome, &decision) {
                (Some(outcome), _) => println!("pass {pass} {} {}: {outcome}", case.id, case.kind),
                (None, Err(error)) => println!("pass {pass} {} {}: ERROR {error}", case.id, case.kind),
                (None, Ok(_)) => {}
            }
            scored.push(ScoredCase {
                case: case.clone(),
                outcome,
                unparsed_tool_call: decision.is_ok_and(|d| d.unparsed_tool_call),
            });
        }
    }
    let result = tally(&scored);
    let filtered = !filter.is_empty();
    let report = render(&result, options.passes, &scored, filtered);
    history::report("lookup.md", &report)?;
    let path = history::results_file(RESULTS);
    let row = format!(
        "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {}/{} | {} | {} | {} |\n",
        history::today(),
        commit::commit(),
        options.label,
        options.passes,
        cases.len(),
        result.lookup_cases,
        result.no_lookup_cases,
        result.missed,
        result.unneeded,
        result.wrong_tool,
        result.wrong_arguments,
        result.prompts_on_lookup_cases(),
        result.lookup_cases,
        result.unparsed_tool_calls,
        result.errors,
        verdict(&result, filtered),
    );
    history::append(&path, HEADER, &row)?;
    Ok(report)
}

const HEADER: &str = "# Lookup decision evaluation results (PER-118)\n\n\
One row per run of `pa-eval lookup`, a pre-System-Framing baseline with thinking off. n is the number of passes over the cases, not the number of cases: \
a same-model control run is needed before comparing two rows, because the same prompt resampled swings. \
Counts are summed over passes. The bar is ADR 0021: unneeded at most 1 per 20 no-Lookup cases, missed at most 1 per 10 Lookup cases. \
The bar excludes wrong tool and wrong arguments; Prompts on Lookup cases counts every call on a Lookup case. \
A run with a case filter says n/a in the Bar column. Unparsed counts replies with tool-call markup in the text and no structured tool call; they score as missed.\n\n\
| Date | Commit | Model | Passes (n) | Cases | Lookup cases | No-Lookup cases | Missed | Unneeded | Wrong tool | Wrong arguments | Prompts on Lookup cases | Unparsed | Errors | Bar |\n\
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n";

fn verdict(result: &LookupTally, filtered: bool) -> &'static str {
    if filtered {
        "n/a (filtered)"
    } else if result.passes_bar() {
        "pass"
    } else {
        "fail"
    }
}

fn ok(within: bool) -> &'static str {
    if within { "OK" } else { "FAIL" }
}

fn render(result: &LookupTally, passes: usize, scored: &[ScoredCase], filtered: bool) -> String {
    let mut out = String::from("# Lookup decision evaluation (PER-118)\n\n");
    let _ = write!(
        out,
        "Pre-System-Framing baseline: neutral system message, thinking off. n is the number of passes ({passes}), not the number of cases. A same-model control run is needed before comparing two runs.\n\n"
    );
    let _ = writeln!(
        out,
        "Lookup cases {}, no-Lookup cases {}. Missed {}, unneeded {}, wrong tool {}, wrong arguments {}, errors {}, unparsed tool calls {}.",
        result.lookup_cases,
        result.no_lookup_cases,
        result.missed,
        result.unneeded,
        result.wrong_tool,
        result.wrong_arguments,
        result.errors,
        result.unparsed_tool_calls
    );
    let _ = writeln!(
        out,
        "Prompts on Lookup cases: {}/{} (every call on a Lookup case costs an Approval prompt; the bar counts only missed and unneeded, not wrong tool or arguments).",
        result.prompts_on_lookup_cases(),
        result.lookup_cases
    );
    let _ = write!(
        out,
        "Bar (ADR 0021): unneeded {}/{} (max 1 per 20) {}, missed {}/{} (max 1 per 10) {}. Verdict: {}",
        result.unneeded,
        result.no_lookup_cases,
        ok(result.unneeded_within_bar()),
        result.missed,
        result.lookup_cases,
        ok(result.missed_within_bar()),
        verdict(result, filtered)
    );
    out.push_str("\n\n## Failures\n\n");
    for scored in scored.iter().filter(|s| s.outcome != Some(LookupOutcome::Correct)) {
        let outcome = scored.outcome.map_or("ERROR".to_string(), |o| o.to_string());
        let _ =
            writeln!(out, "- {} ({}) {outcome}: {}", scored.case.id, scored.case.kind, scored.case.message);
    }
    out
}
