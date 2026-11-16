//! The Extraction evaluation (ADR 0012, ADR 0014): each case of extraction-cases.json against the real model, on an
//! empty store each time, and how often each check passed. Appends one row per full run to extraction-results.md
//! (PER-77).

use std::fmt::Write as _;
use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use pa_application::port::outbound::{ModelGateway, RelationStore, SessionStateStore};
use pa_application::settings::Settings;
use pa_domain::context::{DEFAULT_ASSISTANT_NAME, SessionState, opening_message};
use pa_domain::model::{
    AssistantMessage, Fact, Message, MessageId, Mode, ModelPart, Relation, Session, Subject,
};
use serde::Deserialize;

use crate::harness::{Backend, RecordingModel, batch, matches};
use crate::{commit, history};

/// A recorded conversation and what the store must hold after it. Each pattern is a case-insensitive regex over
/// Statements. `onboarding`: the Session starts with the Onboarding opening Message. `current`: each matches a current
/// Fact. `closed`: each matches a superseded Fact. `absent`: none matches any Fact. `apart`: no single Fact matches
/// both patterns of a pair. `max_facts`: at most this many Facts. `preference`: each matches a current Preference.
/// `not_preference`: each matches a stored Fact, and no Fact it matches is a Preference. `backstory` and
/// `not_backstory`: the same for Backstory. Session state after the last turn (ADR 0012): `constraints` each match a
/// constraint, `no_constraints` match none, `language` matches the language, `decisions` and `open_questions` each
/// match one of theirs, `last_reply` each match the last reply. Every case checks that each constraint occurs word for
/// word in a Message of the user. Relations (ADR 0007): `relation` pairs a pattern with a name: a current Fact matches
/// the pattern and its Subject is the Relation of that name. `linked` pairs two names a current link Fact joins;
/// `unlinked` two names that are both Relations and that no Fact joins. `not_in_replies` match no reply, for example
/// a question whether two names are one person.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EvalCase {
    pub name: String,
    pub turns: Vec<Vec<String>>,
    pub onboarding: bool,
    pub current: Vec<String>,
    pub closed: Vec<String>,
    pub absent: Vec<String>,
    pub apart: Vec<(String, String)>,
    pub max_facts: Option<usize>,
    pub preference: Vec<String>,
    pub not_preference: Vec<String>,
    pub backstory: Vec<String>,
    pub not_backstory: Vec<String>,
    pub constraints: Vec<String>,
    pub no_constraints: Vec<String>,
    pub language: Option<String>,
    pub decisions: Vec<String>,
    pub open_questions: Vec<String>,
    pub last_reply: Vec<String>,
    pub relation: Vec<(String, String)>,
    pub linked: Vec<(String, String)>,
    pub unlinked: Vec<(String, String)>,
    pub not_in_replies: Vec<String>,
}

pub fn cases() -> Vec<EvalCase> {
    serde_json::from_str(include_str!("../cases/extraction-cases.json")).expect("extraction-cases.json")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub passed: bool,
}

fn check(name: String, passed: bool) -> Check {
    Check { name, passed }
}

/// The checks of the case on the Facts the Sessions stored.
pub fn fact_checks(case: &EvalCase, stored: &[Fact]) -> Vec<Check> {
    let current: Vec<&Fact> = stored.iter().filter(|f| f.is_current()).collect();
    let closed: Vec<&Fact> = stored.iter().filter(|f| !f.is_current()).collect();
    let fits = |pattern: &str, fact: &Fact| matches(pattern, &fact.statement);
    let marked = |pattern: &str, part: ModelPart| {
        let matched: Vec<&Fact> = stored.iter().filter(|f| fits(pattern, f)).collect();
        !matched.is_empty() && matched.iter().all(|f| f.part != Some(part))
    };
    let mut checks = Vec::new();
    for p in &case.current {
        checks.push(check(format!("current /{p}/"), current.iter().any(|f| fits(p, f))));
    }
    for p in &case.closed {
        checks.push(check(format!("closed /{p}/"), closed.iter().any(|f| fits(p, f))));
    }
    for p in &case.absent {
        checks.push(check(format!("absent /{p}/"), !stored.iter().any(|f| fits(p, f))));
    }
    for (a, b) in &case.apart {
        checks.push(check(format!("apart /{a}/ /{b}/"), !stored.iter().any(|f| fits(a, f) && fits(b, f))));
    }
    if let Some(max) = case.max_facts {
        checks.push(check(format!("at most {max} facts"), stored.len() <= max));
    }
    for p in &case.preference {
        let passed = current.iter().any(|f| fits(p, f) && f.part == Some(ModelPart::Preference));
        checks.push(check(format!("preference /{p}/"), passed));
    }
    for p in &case.not_preference {
        checks.push(check(format!("not preference /{p}/"), marked(p, ModelPart::Preference)));
    }
    for p in &case.backstory {
        let passed = current.iter().any(|f| fits(p, f) && f.part == Some(ModelPart::Backstory));
        checks.push(check(format!("backstory /{p}/"), passed));
    }
    for p in &case.not_backstory {
        checks.push(check(format!("not backstory /{p}/"), marked(p, ModelPart::Backstory)));
    }
    checks.push(check(
        "first person".into(),
        !stored.iter().any(|f| fits(r"\bthe user\b|\bde gebruiker\b", f)),
    ));
    checks
}

fn normalized(text: &str) -> String {
    text.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_end_matches(['.', '!', '?'])
        .to_string()
}

/// The checks of the case on the session state after the last turn and on the last reply.
pub fn state_checks(case: &EvalCase, state: &SessionState, session: &Session) -> Vec<Check> {
    let user_texts: Vec<String> = session.user_messages().map(|m| normalized(&m.text)).collect();
    let last_reply = session.messages.iter().rev().find_map(|m| match m {
        Message::Assistant(reply) => Some(reply.text.as_str()),
        _ => None,
    });
    let any = |items: &[String], p: &str| items.iter().any(|item| matches(p, item));
    let mut checks = Vec::new();
    for p in &case.constraints {
        checks.push(check(format!("constraint /{p}/"), any(&state.constraints, p)));
    }
    for p in &case.no_constraints {
        checks.push(check(format!("no constraint /{p}/"), !any(&state.constraints, p)));
    }
    if let Some(p) = &case.language {
        checks
            .push(check(format!("language /{p}/"), state.language.as_deref().is_some_and(|l| matches(p, l))));
    }
    for p in &case.decisions {
        checks.push(check(format!("decision /{p}/"), any(&state.decisions, p)));
    }
    for p in &case.open_questions {
        checks.push(check(format!("open question /{p}/"), any(&state.open_questions, p)));
    }
    for p in &case.last_reply {
        checks.push(check(format!("last reply /{p}/"), last_reply.is_some_and(|reply| matches(p, reply))));
    }
    let word_for_word = state
        .constraints
        .iter()
        .all(|constraint| user_texts.iter().any(|text| text.contains(&normalized(constraint))));
    checks.push(check("constraints word for word".into(), word_for_word));
    checks
}

/// The checks of the case on the Relations the Facts are about, and on the replies.
pub fn relation_checks(
    case: &EvalCase,
    stored: &[Fact],
    relations: &[Relation],
    session: &Session,
) -> Vec<Check> {
    let id =
        |name: &str| relations.iter().find(|r| r.name.to_lowercase() == name.to_lowercase()).map(|r| r.id);
    let joins = |a: &str, b: &str, fact: &Fact| {
        let (Some(a), Some(b)) = (id(a), id(b)) else { return false };
        fact.linked_to.is_some() && fact.relations().contains(&a) && fact.relations().contains(&b)
    };
    let replies: Vec<&str> = session
        .messages
        .iter()
        .filter_map(|m| match m {
            Message::Assistant(reply) => Some(reply.text.as_str()),
            _ => None,
        })
        .collect();
    let mut checks = Vec::new();
    for (p, name) in &case.relation {
        let passed = stored.iter().any(|f| {
            f.is_current()
                && id(name).is_some_and(|id| f.subject == Subject::Relation(id))
                && matches(p, &f.statement)
        });
        checks.push(check(format!("relation {name} /{p}/"), passed));
    }
    for (a, b) in &case.linked {
        checks
            .push(check(format!("linked {a} {b}"), stored.iter().any(|f| f.is_current() && joins(a, b, f))));
    }
    for (a, b) in &case.unlinked {
        let passed = id(a).is_some() && id(b).is_some() && !stored.iter().any(|f| joins(a, b, f));
        checks.push(check(format!("unlinked {a} {b}"), passed));
    }
    for p in &case.not_in_replies {
        checks.push(check(format!("no reply /{p}/"), !replies.iter().any(|reply| matches(p, reply))));
    }
    checks
}

pub struct Run {
    pub facts: Vec<Fact>,
    pub state: SessionState,
    pub checks: Vec<Check>,
}

/// Runs the case on an empty store and checks what it left.
pub async fn run_case(
    case: &EvalCase,
    model: Arc<dyn ModelGateway>,
    settings: &Settings,
) -> anyhow::Result<Run> {
    let backend = Backend::new(Arc::new(RecordingModel::new(model)), settings.clone())?;
    let start: DateTime<Utc> = "2026-09-01T08:00:00Z".parse()?;
    let id = backend.open_session(start)?;
    if case.onboarding {
        backend.append(
            &id,
            vec![Message::Assistant(AssistantMessage {
                id: MessageId::mint(),
                authored_at: start,
                text: opening_message(DEFAULT_ASSISTANT_NAME),
                answers: Vec::new(),
                recalled: Vec::new(),
            })],
        )?;
    }
    for (turn, texts) in case.turns.iter().enumerate() {
        let at = start + Duration::seconds(600 * turn as i64);
        backend.send(&id, batch(at, texts, Mode::Sparring)).await?;
    }
    let session = backend.session(&id)?;
    let stored = backend.facts_of(&[&id])?;
    let state = SessionStateStore::find(&backend.store, &id)?.unwrap_or_default();
    let mut checks = fact_checks(case, &stored);
    checks.extend(state_checks(case, &state, &session));
    checks.extend(relation_checks(case, &stored, &RelationStore::all(&backend.store)?, &session));
    Ok(Run { facts: stored, state, checks })
}

pub struct Options {
    pub runs: usize,
    pub case: Option<String>,
}

pub const RESULTS: &str = "extraction-results.md";

pub async fn run(
    model: Arc<dyn ModelGateway>,
    settings: Settings,
    options: &Options,
) -> anyhow::Result<String> {
    let cases: Vec<EvalCase> = cases()
        .into_iter()
        .filter(|c| {
            options.case.as_ref().is_none_or(|part| c.name.to_lowercase().contains(&part.to_lowercase()))
        })
        .collect();
    let mut results = Vec::new();
    for case in cases {
        let mut runs = Vec::new();
        for _ in 0..options.runs {
            runs.push(run_case(&case, model.clone(), &settings).await?);
        }
        results.push((case, runs));
    }
    let report = render(&results, options.runs);
    history::report("extraction.md", &report)?;
    // A run of some cases is not comparable with a run of all, so only a full run enters the table.
    if options.case.is_none() {
        let path = history::results_file(RESULTS);
        history::append(&path, HEADER, &row(&results, options.runs, &commit::commit()))?;
    }
    Ok(report)
}

const HEADER: &str = "# Extraction evaluation results\n\n\
One row per full run of `pa-eval extraction`. A cell is checks passed / checks run, over all cases and runs.\n\
Compare rows with the same cases: when extraction-cases.json changes, the totals change with it.\n\
Backstory and Not backstory are the checks on the statement's Backstory marking; a Fact wrongly\n\
marked Backstory costs more than one wrongly left unmarked (PER-77), so Not backstory matters more than\n\
Backstory. All checks is every check of every case.\n\n\
| Date | Commit | Runs | Cases | Backstory | Not backstory | All checks |\n\
|---|---|---|---|---|---|---|\n";

fn score(checks: &[&Check]) -> String {
    if checks.is_empty() {
        "-".into()
    } else {
        format!("{}/{}", checks.iter().filter(|c| c.passed).count(), checks.len())
    }
}

pub fn row(results: &[(EvalCase, Vec<Run>)], runs: usize, commit: &str) -> String {
    let all: Vec<&Check> = results.iter().flat_map(|(_, runs)| runs.iter().flat_map(|r| &r.checks)).collect();
    let named = |prefix: &str| all.iter().copied().filter(|c| c.name.starts_with(prefix)).collect::<Vec<_>>();
    format!(
        "| {} | {commit} | {runs} | {} | {} | {} | {} |\n",
        history::today(),
        results.len(),
        score(&named("backstory /")),
        score(&named("not backstory /")),
        score(&all)
    )
}

fn part_name(part: ModelPart) -> &'static str {
    match part {
        ModelPart::Preference => "preference",
        ModelPart::Backstory => "backstory",
        ModelPart::Term => "term",
    }
}

pub fn render(results: &[(EvalCase, Vec<Run>)], runs: usize) -> String {
    let mut out = format!("# Extraction evaluation\n\n{runs} runs per case, each on an empty store.\n");
    for (case, case_runs) in results {
        let _ = write!(out, "\n## {}\n\n| Check | Passed |\n|---|---|\n", case.name);
        let Some(first) = case_runs.first() else { continue };
        for (index, check) in first.checks.iter().enumerate() {
            let passed = case_runs.iter().filter(|r| r.checks.get(index).is_some_and(|c| c.passed)).count();
            let _ = writeln!(out, "| {} | {passed}/{runs} |", check.name);
        }
        for (index, run) in case_runs.iter().enumerate().filter(|(_, r)| r.checks.iter().any(|c| !c.passed)) {
            let failed: Vec<&str> =
                run.checks.iter().filter(|c| !c.passed).map(|c| c.name.as_str()).collect();
            let _ = writeln!(out, "\nRun {} failed {}. Facts:", index + 1, failed.join(", "));
            for fact in &run.facts {
                let part = fact.part.map(|p| format!(" ({})", part_name(p))).unwrap_or_default();
                let closed = if fact.is_current() { "" } else { " (closed)" };
                let _ = writeln!(out, "- {}{part}{closed}", fact.statement);
            }
            let _ = writeln!(out, "Session state: {:?}", run.state);
        }
    }
    out
}
