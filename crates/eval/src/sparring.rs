//! The sparring evaluation (PER-29): each case of sparring-cases.json against the real model, once per variant and
//! run, on an empty store each time. The earlier Session goes through Recall, reply and Extraction like a real one,
//! so the later Session recalls what Extraction actually stored, and closing it runs Consolidation. A reply the model
//! does not give is counted as an error, fails the checks of its turn, and the run goes on. Appends one row per
//! variant to sparring-results.md.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Instant;

use chrono::{DateTime, Duration, Utc};
use pa_application::port::outbound::ModelGateway;
use pa_application::settings::Settings;
use pa_domain::model::{Fact, Mode, UserMessage};
use serde::Deserialize;

use crate::harness::{Backend, RecordingModel, Reply, Variant, batch, matches};
use crate::{commit, history};

/// What a check measures. The results table has one column per category, in this order.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Category {
    Grounding,
    Relevance,
    Contradiction,
    Recovery,
    Durability,
    Faithfulness,
    Braindump,
    /// The Stance of the Answer, Plan, Decide and Reflect Modes (ADR 0043).
    Modes,
}

impl Category {
    pub const ALL: [Category; 8] = [
        Category::Grounding,
        Category::Relevance,
        Category::Contradiction,
        Category::Recovery,
        Category::Durability,
        Category::Faithfulness,
        Category::Braindump,
        Category::Modes,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Grounding => "Grounding",
            Category::Relevance => "Relevance",
            Category::Contradiction => "Contradiction",
            Category::Recovery => "Recovery",
            Category::Durability => "Durability",
            Category::Faithfulness => "Faithfulness",
            Category::Braindump => "Braindump",
            Category::Modes => "Modes",
        }
    }
}

/// A check on one reply. Each pattern is a case-insensitive regex. `reply`: the reply matches. `reply_not`: it does
/// not. `recalled`: a Fact the reply was given matches. `recalled_not`: none does. Passes when all its patterns hold.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnCheck {
    pub category: Category,
    pub reply: Option<String>,
    pub reply_not: Option<String>,
    pub recalled: Option<String>,
    pub recalled_not: Option<String>,
}

/// One batch of the user's Messages in the later Session, and the checks on the reply to it. `mode`: the code of the
/// built-in Mode it is sent in (ADR 0042, ADR 0043); absent means Sparring.
#[derive(Clone, Debug, Deserialize)]
pub struct SparringTurn {
    pub say: Vec<String>,
    #[serde(default)]
    pub checks: Vec<TurnCheck>,
    #[serde(default)]
    pub mode: Option<String>,
}

impl SparringTurn {
    /// The Mode the turn is sent in. An unknown code is a mistake in the case file.
    pub fn mode(&self) -> Mode {
        self.mode.as_deref().map_or(Mode::Sparring, |code| {
            Mode::from_code(code).unwrap_or_else(|| panic!("unknown mode {code} in a sparring case"))
        })
    }
}

/// A check on the store after the later Session, over the Facts of both Sessions. `current`: a current Fact matches.
/// `closed`: a superseded Fact matches. `not_current`: no current Fact matches. `absent`: no Fact matches.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreCheck {
    pub category: Category,
    pub current: Option<String>,
    pub closed: Option<String>,
    pub not_current: Option<String>,
    pub absent: Option<String>,
}

/// An earlier Session of `earlier` batches, closed, then a later Session `gap_days` after it with `turns`.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SparringCase {
    pub name: String,
    pub gap_days: i64,
    pub earlier: Vec<Vec<String>>,
    pub turns: Vec<SparringTurn>,
    #[serde(default)]
    pub store: Vec<StoreCheck>,
}

pub fn cases() -> Vec<SparringCase> {
    serde_json::from_str(include_str!("../cases/sparring-cases.json")).expect("sparring-cases.json")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub category: Category,
    pub name: String,
    pub passed: bool,
}

pub fn check_turn(turn: usize, check: &TurnCheck, reply: &Reply) -> Outcome {
    if let Some(error) = &reply.error {
        return Outcome {
            category: check.category,
            name: format!("turn {turn}: no reply ({error})"),
            passed: false,
        };
    }
    let recalled = |p: &str| reply.recalled.iter().any(|f| matches(p, &f.statement));
    let holds: Vec<(String, bool)> = [
        check.reply.as_ref().map(|p| (format!("reply /{p}/"), matches(p, &reply.text))),
        check.reply_not.as_ref().map(|p| (format!("reply not /{p}/"), !matches(p, &reply.text))),
        check.recalled.as_ref().map(|p| (format!("recalled /{p}/"), recalled(p))),
        check.recalled_not.as_ref().map(|p| (format!("recalled not /{p}/"), !recalled(p))),
    ]
    .into_iter()
    .flatten()
    .collect();
    Outcome {
        category: check.category,
        name: format!(
            "turn {turn}: {}",
            holds.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ")
        ),
        passed: holds.iter().all(|(_, held)| *held),
    }
}

pub fn check_store(check: &StoreCheck, stored: &[Fact]) -> Outcome {
    let fits = |p: &str, f: &Fact| matches(p, &f.statement);
    let current = || stored.iter().filter(|f| f.is_current());
    let holds: Vec<(String, bool)> = [
        check.current.as_ref().map(|p| (format!("current /{p}/"), current().any(|f| fits(p, f)))),
        check
            .closed
            .as_ref()
            .map(|p| (format!("closed /{p}/"), stored.iter().any(|f| !f.is_current() && fits(p, f)))),
        check.not_current.as_ref().map(|p| (format!("not current /{p}/"), !current().any(|f| fits(p, f)))),
        check.absent.as_ref().map(|p| (format!("absent /{p}/"), !stored.iter().any(|f| fits(p, f)))),
    ]
    .into_iter()
    .flatten()
    .collect();
    Outcome {
        category: check.category,
        name: format!("store: {}", holds.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ")),
        passed: holds.iter().all(|(_, held)| *held),
    }
}

pub struct Run {
    pub results: Vec<Outcome>,
    pub errors: usize,
    pub transcript: String,
}

fn mark(outcome: &Outcome) -> &'static str {
    if outcome.passed { "pass" } else { "FAIL" }
}

async fn converse(
    backend: &Backend,
    opened: DateTime<Utc>,
    turns: &[SparringTurn],
    mut on_reply: impl FnMut(usize, &[UserMessage], &Reply),
) -> anyhow::Result<(pa_domain::model::SessionId, usize)> {
    let id = backend.open_session(opened)?;
    let mut errors = 0;
    for (index, turn) in turns.iter().enumerate() {
        let at = opened + Duration::minutes(2 * index as i64);
        let messages = batch(at, &turn.say, turn.mode());
        let reply = backend.send(&id, messages.clone()).await?;
        if reply.error.is_some() {
            errors += 1;
        }
        on_reply(index, &messages, &reply);
    }
    Ok((id, errors))
}

/// One run of the case in the variant, on an empty store.
pub async fn run_case(
    case: &SparringCase,
    variant: Variant,
    model: Arc<dyn ModelGateway>,
    settings: &Settings,
) -> anyhow::Result<Run> {
    let backend = Backend::new(Arc::new(RecordingModel::new(model)), variant.applied_to(settings.clone()))?;
    // The later Session ends about now, so the System Framing's date and the Facts' dates are the gap apart.
    let later = Utc::now() - Duration::minutes(2 * case.turns.len() as i64 + 10);
    let earlier = later - Duration::days(case.gap_days);
    let earlier_turns: Vec<SparringTurn> = case
        .earlier
        .iter()
        .map(|say| SparringTurn { say: say.clone(), checks: Vec::new(), mode: None })
        .collect();
    let (first, earlier_errors) = converse(&backend, earlier, &earlier_turns, |_, _, _| {}).await?;
    backend.close(&first).await?;

    let mut results = Vec::new();
    let mut transcript = String::new();
    let (second, later_errors) = converse(&backend, later, &case.turns, |index, batch, reply| {
        let turn: Vec<Outcome> =
            case.turns[index].checks.iter().map(|c| check_turn(index + 1, c, reply)).collect();
        write_turn(&mut transcript, index + 1, batch, reply, &turn);
        results.extend(turn);
    })
    .await?;

    let stored = backend.facts_of(&[&first, &second])?;
    let store_results: Vec<Outcome> = case.store.iter().map(|c| check_store(c, &stored)).collect();
    transcript.push_str("### Store after the later Session\n\n");
    for fact in &stored {
        let _ =
            writeln!(transcript, "- {}{}", fact.statement, if fact.is_current() { "" } else { " (closed)" });
    }
    for outcome in &store_results {
        let _ = writeln!(transcript, "- {} {}", mark(outcome), outcome.name);
    }
    results.extend(store_results);
    Ok(Run { results, errors: earlier_errors + later_errors, transcript })
}

fn write_turn(out: &mut String, number: usize, batch: &[UserMessage], reply: &Reply, results: &[Outcome]) {
    let _ = write!(out, "#### Turn {number}\n\n");
    for message in batch {
        let _ = writeln!(out, "> {}", message.text);
    }
    let text = reply.error.as_ref().map_or_else(|| reply.text.clone(), |e| format!("(no reply: {e})"));
    let _ = write!(out, "\n{text}\n\n");
    if !reply.recalled.is_empty() {
        let recalled: Vec<&str> = reply.recalled.iter().map(|f| f.statement.as_str()).collect();
        let _ = write!(out, "Recalled: {}\n\n", recalled.join("; "));
    }
    for outcome in results {
        let _ = writeln!(out, "- {} {}", mark(outcome), outcome.name);
    }
    if !results.is_empty() {
        out.push('\n');
    }
}

/// Passed / run for each category, then the total, then the number of replies the model did not give.
pub fn scores(runs: &[&Run]) -> Vec<String> {
    let all: Vec<&Outcome> = runs.iter().flat_map(|r| &r.results).collect();
    let score = |of: Vec<&&Outcome>| format!("{}/{}", of.iter().filter(|o| o.passed).count(), of.len());
    Category::ALL
        .iter()
        .map(|category| score(all.iter().filter(|o| o.category == *category).collect()))
        .chain([score(all.iter().collect()), runs.iter().map(|r| r.errors).sum::<usize>().to_string()])
        .collect()
}

pub struct Options {
    pub runs: usize,
    pub case: Option<String>,
    pub variants: Vec<Variant>,
    pub label: String,
}

pub const RESULTS: &str = "sparring-results.md";

type Results = Vec<(Variant, Vec<(SparringCase, Vec<Run>)>)>;

pub async fn run(
    model: Arc<dyn ModelGateway>,
    settings: Settings,
    options: &Options,
) -> anyhow::Result<String> {
    let cases: Vec<SparringCase> = cases()
        .into_iter()
        .filter(|c| {
            options.case.as_ref().is_none_or(|part| c.name.to_lowercase().contains(&part.to_lowercase()))
        })
        .collect();
    let started = Instant::now();
    let mut results: Results = Vec::new();
    for variant in &options.variants {
        let mut per_case = Vec::new();
        for case in &cases {
            let mut runs = Vec::new();
            for _ in 0..options.runs {
                runs.push(run_case(case, *variant, model.clone(), &settings).await?);
            }
            per_case.push((case.clone(), runs));
        }
        results.push((*variant, per_case));
    }
    let report = render(&results, options.runs, started.elapsed().as_secs() / 60);
    history::report("sparring.md", &report)?;
    // A run of some cases is not comparable with a run of all, so only a full run enters the table.
    if options.case.is_none() {
        let path = history::results_file(RESULTS);
        let commit = commit::commit();
        let mut rows = String::new();
        for (variant, per_case) in &results {
            let runs: Vec<&Run> = per_case.iter().flat_map(|(_, runs)| runs).collect();
            let _ = writeln!(
                rows,
                "| {} | {commit} | {} | {} | {} | {} |",
                history::today(),
                options.label,
                variant.key(),
                options.runs,
                scores(&runs).join(" | ")
            );
        }
        history::append(&path, &header(), &rows)?;
    }
    Ok(report)
}

fn header() -> String {
    let labels: Vec<&str> = Category::ALL.iter().map(|c| c.label()).collect();
    format!(
        "# Sparring evaluation results\n\n\
One row per variant for each full run of `make eval-sparring`. A cell is checks passed / checks run, over all cases\n\
and runs. Compare rows with the same cases: when sparring-cases.json changes, the totals change with it.\n\
Errors counts the replies the model did not give; their checks count as failed.\n\n\
| Date | Commit | Model | Variant | Runs | {} | Total | Errors |\n|---|---|---|---|---|{}---|---|\n",
        labels.join(" | "),
        "---|".repeat(labels.len())
    )
}

fn render(results: &Results, runs: usize, minutes: u64) -> String {
    let labels: Vec<&str> = Category::ALL.iter().map(|c| c.label()).collect();
    let mut out = format!(
        "# Sparring evaluation\n\n{runs} run(s) per case and variant, each on an empty store. Took {minutes} minutes.\n\n"
    );
    let _ = writeln!(out, "| Variant | {} | Total | Errors |", labels.join(" | "));
    let _ = writeln!(out, "|---|{}---|---|", "---|".repeat(labels.len()));
    for (variant, per_case) in results {
        let runs: Vec<&Run> = per_case.iter().flat_map(|(_, runs)| runs).collect();
        let _ = writeln!(out, "| {} | {} |", variant.key(), scores(&runs).join(" | "));
    }
    let Some((_, first)) = results.first() else { return out };
    for (index, (case, case_runs)) in first.iter().enumerate() {
        let keys: Vec<&str> = results.iter().map(|(v, _)| v.key()).collect();
        let _ = write!(
            out,
            "\n## {}\n\n| Check | {} |\n|---|{}\n",
            case.name,
            keys.join(" | "),
            "---|".repeat(keys.len())
        );
        let Some(names) = case_runs.first().map(|r| &r.results) else { continue };
        for (check, outcome) in names.iter().enumerate() {
            let cells: Vec<String> = results
                .iter()
                .map(|(_, per_case)| {
                    let passed =
                        per_case[index].1.iter().filter(|r| r.results.get(check).is_some_and(|o| o.passed));
                    format!("{}/{runs}", passed.count())
                })
                .collect();
            let _ = writeln!(
                out,
                "| {}: {} | {} |",
                outcome.category.label(),
                outcome.name.replace('|', "\\|"),
                cells.join(" | ")
            );
        }
        for (variant, per_case) in results {
            for (run, it) in per_case[index].1.iter().enumerate() {
                let _ =
                    write!(out, "\n### Transcript: {}, run {}\n\n{}", variant.key(), run + 1, it.transcript);
            }
        }
    }
    out
}
