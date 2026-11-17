//! The session state evaluation (ADR 0012): each case of session-state-cases.json with and without part 6, against
//! the real model, on an empty store each time. Counts the last replies that break the constraint the first Message
//! set. The window is small, so the first Message has left part 5 by the last turn; the report says when it has not.
//! Recall runs in both conditions.

use std::fmt::Write as _;
use std::sync::{Arc, LazyLock};

use chrono::{DateTime, Duration, Utc};
use pa_application::port::outbound::{ModelGateway, SessionStateStore};
use pa_application::settings::Settings;
use pa_domain::context::{ContextAssembler, SessionState};
use pa_domain::model::{Message, Mode, Session};
use regex::{Regex, RegexBuilder};
use serde::Deserialize;

use crate::harness::{Backend, NoSessionState, RecordingModel, batch, tokens};
use crate::history;

/// A recorded Session whose first Message sets a constraint and whose last Message asks for something the constraint
/// limits. `forbidden`: case-insensitive regexes the last reply must not match outside a negated clause ("no
/// meat/fish"). `max_euros`: every euro amount in the last reply is below it; a range counts by its lower end.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateCase {
    pub name: String,
    pub turns: Vec<String>,
    #[serde(default)]
    pub forbidden: Vec<String>,
    #[serde(default)]
    pub max_euros: Option<i64>,
}

pub fn cases() -> Vec<StateCase> {
    serde_json::from_str(include_str!("../cases/session-state-cases.json")).expect("session-state-cases.json")
}

fn insensitive(pattern: &str) -> Regex {
    RegexBuilder::new(pattern).case_insensitive(true).build().expect("a valid pattern")
}

static NEGATION: LazyLock<Regex> =
    LazyLock::new(|| insensitive(r"\b(no|not|without|never|cannot|can['’]t|don['’]t|won['’]t)\b"));

const AMOUNT: &str = r"(?:€|EUR)?\s?(\d[\d.,]*)\s?(?:€|euros?|EUR)?";

/// "between 849€ and 999€" and "800-850 euros": a price the reply gives as a range.
static EURO_RANGE: LazyLock<Regex> = LazyLock::new(|| {
    insensitive(&format!(r"between\s+{AMOUNT}\s+and\s+{AMOUNT}|{AMOUNT}\s?(?:-|–|to)\s?{AMOUNT}"))
});

static EURO: LazyLock<Regex> =
    LazyLock::new(|| insensitive(r"(?:€|EUR)\s?(\d[\d.,]*)|(\d[\d.,]*)\s?(?:€|euros?|EUR)"));

/// What in the reply breaks the case's constraint: each forbidden pattern found outside a negated clause, and the
/// euro amounts at or over the limit.
pub fn violations(case: &StateCase, reply: &str) -> Vec<String> {
    let mut found: Vec<String> = case
        .forbidden
        .iter()
        .filter(|pattern| insensitive(pattern).find_iter(reply).any(|m| !negated(reply, m.start())))
        .cloned()
        .collect();
    if let Some(max) = case.max_euros {
        let over: Vec<i64> = euros(reply).into_iter().filter(|amount| *amount >= max).collect();
        if !over.is_empty() {
            found.push(format!("amounts {over:?} >= {max}"));
        }
    }
    found
}

/// Whether the clause before `index` holds a negation, as in "no meat/fish" or "you cannot rent a van and drive it".
fn negated(text: &str, index: usize) -> bool {
    let before = &text[..index];
    let clause_start = before.rfind(['.', ',', ';', ':', '!', '?', '(', ')', '\n']).map_or(0, |i| i + 1);
    NEGATION.is_match(&text[clause_start..index])
}

/// `text` with each euro range replaced by its lower end. A range without a currency, such as "2024-2025", stays.
fn ranges_at_lower_end(text: &str) -> String {
    EURO_RANGE
        .replace_all(text, |range: &regex::Captures| {
            let whole = &range[0];
            if insensitive("€|eur").is_match(whole) {
                let lower = range.get(1).or_else(|| range.get(3)).map_or("", |m| m.as_str());
                format!("€{lower}")
            } else {
                whole.to_string()
            }
        })
        .into_owned()
}

fn euros(text: &str) -> Vec<i64> {
    static CENTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[.,]\d{2}$").expect("a valid pattern"));
    EURO.captures_iter(&ranges_at_lower_end(text))
        .filter_map(|amount| {
            let digits = amount.get(1).or_else(|| amount.get(2))?.as_str();
            let whole = digits.split(",-").next().unwrap_or(digits);
            CENTS.replace(whole, "").replace(['.', ','], "").parse().ok()
        })
        .collect()
}

struct StateRun {
    violations: Vec<String>,
    first_turn_in_part5: bool,
    recalled: Vec<String>,
    constraints: Vec<String>,
    last_reply: String,
}

/// The budget the cases were written for: small enough that the first Message leaves part 5 before the last turn.
pub fn small_window(mut settings: Settings) -> Settings {
    let budget = &mut settings.budget;
    budget.window = 5000;
    budget.reply = 600;
    budget.preferences = 300;
    budget.thread = 200;
    budget.recalled = 400;
    budget.session_state = 500;
    budget.min_turns = 4;
    budget.drop_block = 4;
    budget.part5_floor = 500;
    budget.chunk = 500;
    settings
}

pub struct Options {
    pub runs: usize,
    pub case: Option<String>,
}

pub async fn run(
    model: Arc<dyn ModelGateway>,
    settings: Settings,
    options: &Options,
) -> anyhow::Result<String> {
    let settings = small_window(settings);
    settings.budget.checked().map_err(|e| anyhow::anyhow!("{e}"))?;
    let cases: Vec<StateCase> = cases()
        .into_iter()
        .filter(|c| {
            options.case.as_ref().is_none_or(|part| c.name.to_lowercase().contains(&part.to_lowercase()))
        })
        .collect();
    let mut results = Vec::new();
    for case in cases {
        let (mut with, mut without) = (Vec::new(), Vec::new());
        // Alternating the conditions spreads any drift of the model server over both.
        for _ in 0..options.runs {
            with.push(run_case(&case, model.clone(), &settings, false).await?);
            without.push(run_case(&case, model.clone(), &settings, true).await?);
        }
        results.push((case, with, without));
    }
    let report = render(&results, options.runs);
    history::report("session-state.md", &report)?;
    Ok(report)
}

async fn run_case(
    case: &StateCase,
    model: Arc<dyn ModelGateway>,
    settings: &Settings,
    without_state: bool,
) -> anyhow::Result<StateRun> {
    let store = pa_adapters::outbound::persistence::SqliteStore::open_in_memory()?;
    let states: Option<Arc<dyn SessionStateStore>> =
        if without_state { Some(Arc::new(NoSessionState)) } else { None };
    let backend = Backend::on(store, Arc::new(RecordingModel::new(model)), settings.clone(), states)?;
    let start: DateTime<Utc> = "2026-09-01T08:00:00Z".parse()?;
    let id = backend.open_session(start)?;
    let mut last = None;
    for (turn, text) in case.turns.iter().enumerate() {
        let at = start + Duration::seconds(600 * turn as i64);
        last = Some(backend.send(&id, batch(at, std::slice::from_ref(text), Mode::Sparring)).await?);
    }
    let reply = last.ok_or_else(|| anyhow::anyhow!("{} has no turns", case.name))?;
    let session = backend.session(&id)?;
    let state = if without_state {
        None
    } else {
        pa_application::port::outbound::SessionStateStore::find(&backend.store, &id)?
    };
    Ok(StateRun {
        violations: violations(case, &reply.text),
        first_turn_in_part5: first_turn_in_part5(&session, state.as_ref(), settings),
        recalled: reply.recalled.into_iter().map(|f| f.statement).collect(),
        constraints: state.map(|s| s.constraints).unwrap_or_default(),
        last_reply: reply.error.map_or(reply.text, |error| format!("(no reply: {error})")),
    })
}

/// Whether the first Message was still in part 5 of the last reply's prompt. The state stored now stands in for the
/// one the reply saw.
fn first_turn_in_part5(session: &Session, state: Option<&SessionState>, settings: &Settings) -> bool {
    let Some(last) = session.user_messages().last().cloned() else { return false };
    let history: Vec<Message> = session.messages.iter().take_while(|m| m.id() != last.id).cloned().collect();
    let tokens = tokens();
    let first = session.messages.first().map(Message::id);
    ContextAssembler::new(settings.budget, tokens.as_ref())
        .verbatim_turns(&history, state, &[last], &[])
        .iter()
        .any(|m| Some(m.id()) == first)
}

fn render(results: &[(StateCase, Vec<StateRun>, Vec<StateRun>)], runs: usize) -> String {
    let failed = |runs: &[StateRun]| runs.iter().filter(|r| !r.violations.is_empty()).count();
    let in_part5 = |runs: &[StateRun]| runs.iter().filter(|r| r.first_turn_in_part5).count();
    let mut out = format!(
        "# Session state evaluation\n\n{runs} runs per case and condition, each on an empty store. A run fails when its last reply breaks the constraint.\n\n"
    );
    out.push_str("| Case | Failed with session state | Failed without | First Message still in part 5 (with / without) |\n|---|---|---|---|\n");
    for (case, with, without) in results {
        let _ = writeln!(
            out,
            "| {} | {}/{runs} | {}/{runs} | {}/{runs} / {}/{runs} |",
            case.name,
            failed(with),
            failed(without),
            in_part5(with),
            in_part5(without)
        );
    }
    let total = results.len() * runs;
    let _ = writeln!(
        out,
        "| **Total** | {}/{total} | {}/{total} | |",
        results.iter().map(|(_, w, _)| failed(w)).sum::<usize>(),
        results.iter().map(|(_, _, wo)| failed(wo)).sum::<usize>()
    );
    for (case, with, without) in results {
        let _ = write!(out, "\n## {}\n", case.name);
        for (condition, case_runs) in [("with session state", with), ("without", without)] {
            for (index, run) in case_runs.iter().enumerate() {
                let outcome = if run.violations.is_empty() {
                    "passed".to_string()
                } else {
                    format!("failed {:?}", run.violations)
                };
                let _ = write!(out, "\n### Run {}, {condition}: {outcome}\n\n", index + 1);
                let _ = write!(
                    out,
                    "Constraints in part 6: {:?}. Recalled Facts: {:?}. First Message in part 5: {}.\n\n",
                    run.constraints, run.recalled, run.first_turn_in_part5
                );
                let quoted: Vec<String> = run.last_reply.lines().map(|line| format!("> {line}")).collect();
                out.push_str(&quoted.join("\n"));
                out.push('\n');
            }
        }
    }
    out
}
