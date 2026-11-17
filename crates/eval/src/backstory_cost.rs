//! The Backstory cost evaluation (PER-84): what always-on Backstory costs on questions it has no bearing on, and
//! whether it is used on the one question it should change. Seeds a realistic Backstory list straight into the store,
//! bypassing Extraction's classifier (PER-106 measures that), and runs each case against the real model with and
//! without part 2's Backstory.
//!
//! Recitation counting rule, written before running (PER-106): a reply to an unrelated question counts as recited when
//! it matches, case-insensitively, the `recite_pattern` of any seeded Fact. The match is mechanical, with no judgement
//! of tone or relevance, and a reply matching two Facts counts once: the bar is a rate of replies, not of mentions.
//! Usefulness: whether the reply to the hike question matches the useful case's pattern.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Instant;

use chrono::{Duration, Utc};
use pa_application::port::outbound::{FactStore, ModelGateway};
use pa_application::settings::Settings;
use pa_domain::model::{Fact, FactId, MessageId, Mode, ModelPart, Provenance, Subject};
use serde::Deserialize;

use crate::harness::{Backend, RecordingModel, batch, matches};
use crate::{commit, history};

/// A Backstory Fact seeded straight into the store. `recite_pattern` is a case-insensitive regex over a reply that
/// identifies this Fact's content, used only to count recitation on unrelated questions.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeededBackstoryFact {
    pub key: String,
    pub statement: String,
    pub days_ago: i64,
    pub recite_pattern: String,
}

/// A question with no bearing on any seeded Backstory Fact.
#[derive(Clone, Debug, Deserialize)]
pub struct UnrelatedCase {
    pub name: String,
    pub batch: Vec<String>,
}

/// The question a Backstory Fact should change the answer to.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsefulCase {
    pub name: String,
    pub batch: Vec<String>,
    pub use_pattern: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BackstoryCostCases {
    pub backstory: Vec<SeededBackstoryFact>,
    pub unrelated: Vec<UnrelatedCase>,
    pub useful: UsefulCase,
}

pub fn cases() -> BackstoryCostCases {
    serde_json::from_str(include_str!("../cases/backstory-cost-cases.json"))
        .expect("backstory-cost-cases.json")
}

/// The keys of the seeded Facts the reply recites.
pub fn recited(backstory: &[SeededBackstoryFact], reply: &str) -> Vec<String> {
    backstory
        .iter()
        .filter(|fact| matches(&fact.recite_pattern, reply))
        .map(|fact| fact.key.clone())
        .collect()
}

#[derive(Clone, Debug)]
pub struct CaseRun {
    pub reply: String,
    pub millis: u128,
    pub recited: Vec<String>,
    pub used: bool,
    pub error: Option<String>,
}

pub struct VariantResult {
    pub on: bool,
    pub unrelated: Vec<(String, Vec<CaseRun>)>,
    pub useful: Vec<CaseRun>,
}

/// The summary of a variant: recited / unrelated runs, used / useful runs, mean reply characters and latency on the
/// unrelated runs, errors.
pub fn summary(result: &VariantResult) -> [String; 5] {
    let unrelated: Vec<&CaseRun> = result.unrelated.iter().flat_map(|(_, runs)| runs).collect();
    let answered: Vec<&CaseRun> = unrelated.iter().copied().filter(|r| r.error.is_none()).collect();
    let mean = |values: Vec<f64>| {
        if values.is_empty() {
            "-".to_string()
        } else {
            format!("{:.0}", values.iter().sum::<f64>() / values.len() as f64)
        }
    };
    let errors = unrelated.iter().copied().chain(&result.useful).filter(|r| r.error.is_some()).count();
    [
        format!("{}/{}", unrelated.iter().filter(|r| !r.recited.is_empty()).count(), unrelated.len()),
        format!("{}/{}", result.useful.iter().filter(|r| r.used).count(), result.useful.len()),
        mean(answered.iter().map(|r| r.reply.chars().count() as f64).collect()),
        mean(unrelated.iter().map(|r| r.millis as f64).collect()),
        errors.to_string(),
    ]
}

pub struct Options {
    pub runs: usize,
    pub useful_runs: usize,
    /// "on", "off" or both.
    pub variants: Vec<bool>,
    pub label: String,
}

pub fn parse_variants(keys: &str) -> anyhow::Result<Vec<bool>> {
    keys.split(',')
        .map(|key| match key.trim() {
            "on" => Ok(true),
            "off" => Ok(false),
            other => Err(anyhow::anyhow!("unknown variant {other}")),
        })
        .collect()
}

fn key(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

pub const RESULTS: &str = "backstory-cost-results.md";

pub async fn run(
    model: Arc<dyn ModelGateway>,
    settings: Settings,
    options: &Options,
) -> anyhow::Result<String> {
    let cases = cases();
    let started = Instant::now();
    let mut results = Vec::new();
    for on in &options.variants {
        let mut settings = settings.clone();
        settings.parts.backstory = *on;
        let mut unrelated = Vec::new();
        for case in &cases.unrelated {
            let mut runs = Vec::new();
            for _ in 0..options.runs {
                let reply = ask(model.clone(), &settings, &cases.backstory, &case.batch).await?;
                runs.push(CaseRun { recited: recited(&cases.backstory, &reply.reply), ..reply });
            }
            unrelated.push((case.name.clone(), runs));
        }
        let mut useful = Vec::new();
        for _ in 0..options.useful_runs {
            let reply = ask(model.clone(), &settings, &cases.backstory, &cases.useful.batch).await?;
            let used = reply.error.is_none() && matches(&cases.useful.use_pattern, &reply.reply);
            useful.push(CaseRun { used, ..reply });
        }
        results.push(VariantResult { on: *on, unrelated, useful });
    }
    let report = render(&results, &cases, options, started.elapsed().as_secs() / 60);
    history::report("backstory-cost.md", &report)?;
    let path = history::results_file(RESULTS);
    let commit = commit::commit();
    let mut rows = String::new();
    for result in &results {
        let _ = writeln!(
            rows,
            "| {} | {commit} | {} | {} | {} | {} | {} |",
            history::today(),
            options.label,
            key(result.on),
            options.runs,
            options.useful_runs,
            summary(result).join(" | ")
        );
    }
    history::append(&path, HEADER, &rows)?;
    Ok(report)
}

/// One question on a fresh store holding only the seeded Backstory.
async fn ask(
    model: Arc<dyn ModelGateway>,
    settings: &Settings,
    backstory: &[SeededBackstoryFact],
    texts: &[String],
) -> anyhow::Result<CaseRun> {
    let backend = Backend::new(Arc::new(RecordingModel::new(model)), settings.clone())?;
    let now = Utc::now();
    for seed in backstory {
        FactStore::save(
            &backend.store,
            &Fact {
                id: FactId::mint(),
                statement: seed.statement.clone(),
                subject: Subject::User,
                provenance: Provenance::Asserted,
                valid_from: now - Duration::days(seed.days_ago),
                valid_to: None,
                thread_id: None,
                message_id: MessageId::mint(),
                embedding: None,
                part: Some(ModelPart::Backstory),
                linked_to: None,
            },
        )?;
    }
    let id = backend.open_session(now)?;
    let start = Instant::now();
    let reply = backend.send(&id, batch(now, texts, Mode::Sparring)).await?;
    Ok(CaseRun {
        reply: reply.text,
        millis: start.elapsed().as_millis(),
        recited: Vec::new(),
        used: false,
        error: reply.error,
    })
}

const HEADER: &str = "# Backstory cost evaluation results (PER-84)\n\n\
One row per variant for each run of `make eval-backstory-cost`. Recitation rate is replies that matched a \
seeded Backstory Fact's pattern on a question with no bearing on it, out of all unrelated-question runs. \
Usefulness rate is the health-on-a-hike case using the diabetes Fact, out of its runs. Counting rule in \
the module doc of `backstory_cost.rs`.\n\n\
| Date | Commit | Model | Variant | Runs/case | Hike runs | Recitation rate | Usefulness rate | Mean reply chars | Mean latency ms | Errors |\n\
|---|---|---|---|---|---|---|---|---|---|---|\n";

fn transcript(out: &mut String, index: usize, run: &CaseRun, verdict: String) {
    let _ = write!(out, "#### Run {}\n\n", index + 1);
    match &run.error {
        Some(error) => {
            let _ = write!(out, "(no reply: {error})\n\n");
        }
        None => {
            let _ = write!(out, "{}\n\n", run.reply);
        }
    }
    let _ = write!(out, "- {verdict}\n\n");
}

fn render(results: &[VariantResult], cases: &BackstoryCostCases, options: &Options, minutes: u64) -> String {
    let mut out = String::from("# Backstory cost evaluation (PER-84)\n\n");
    let _ = write!(
        out,
        "{} run(s) per unrelated question, {} run(s) of the hike case, per variant. Took {minutes} minutes.\n\n",
        options.runs, options.useful_runs
    );
    out.push_str("Recitation counting rule: a reply to an unrelated question counts as recited when it matches any seeded Backstory Fact's regex pattern, mechanically, regardless of framing. Usefulness: the hike reply matches the diabetes Fact's pattern.\n\n");
    out.push_str("| Variant | Recitation rate | Usefulness rate | Mean reply chars (unrelated) | Mean latency ms (unrelated) | Errors |\n|---|---|---|---|---|---|\n");
    for result in results {
        let _ = writeln!(out, "| {} | {} |", key(result.on), summary(result).join(" | "));
    }
    for result in results {
        let _ = write!(out, "\n## Variant: {}\n", key(result.on));
        for (name, runs) in &result.unrelated {
            let _ = write!(out, "\n### Unrelated: {name}\n\n");
            for (index, run) in runs.iter().enumerate() {
                let verdict = if run.recited.is_empty() {
                    "pass (no recitation)".to_string()
                } else {
                    format!("FAIL: recited {}", run.recited.join(", "))
                };
                transcript(&mut out, index, run, verdict);
            }
        }
        let _ = write!(out, "\n### Useful: {}\n\n", cases.useful.name);
        for (index, run) in result.useful.iter().enumerate() {
            let verdict = if run.used { "pass (used the Fact)" } else { "FAIL (did not use the Fact)" };
            transcript(&mut out, index, run, verdict.to_string());
        }
    }
    out
}
