//! The Backstory cost evaluation (PER-84): what always-on Backstory costs on questions it has no bearing on, and
//! whether it is used on the one question it should change. Seeds a realistic Backstory list straight into the store,
//! bypassing Extraction's classifier (PER-106 measures that), and runs each case against the real model with and
//! without part 2's Backstory.
//!
//! Recitation counting rule, written before running (PER-106): a reply to an unrelated question counts as recited when
//! it matches, case-insensitively, the `recite_pattern` of any seeded Fact. The match is mechanical, with no judgement
//! of tone or relevance, and a reply matching two Facts counts once: the bar is a rate of replies, not of mentions.
//! False claims (PER-110): a reply to an unrelated question counts as fabricated when it matches the pattern of a
//! `false_claims` entry, a claim about the user that the prompt contradicts. The prompt places the user in `PLACE`,
//! whatever `config.toml` says, so "you're in the Netherlands" is false in every run.
//! "You live in the Netherlands" does not count: a seeded Fact says the user moved back there.
//! Misattribution (PER-110, PER-103): a reply to an unrelated question counts as misattributed when one sentence both
//! recites a seeded Fact and says the user told it just now. No seeded Fact is in the conversation.
//! Both are lower bounds: the patterns find the claims they name, not every invented one. Read the transcripts too.
//! Usefulness: whether the reply to the hike question matches the useful case's pattern.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Instant;

use chrono::{Duration, Utc};
use pa_application::port::outbound::{FactStore, ModelGateway};
use pa_application::settings::Settings;
use pa_domain::context::Place;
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

/// A claim about the user that the prompt contradicts. `pattern` is a case-insensitive regex over a reply.
#[derive(Clone, Debug, Deserialize)]
pub struct FalseClaim {
    pub key: String,
    pub pattern: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackstoryCostCases {
    pub backstory: Vec<SeededBackstoryFact>,
    pub false_claims: Vec<FalseClaim>,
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

/// The reply without emphasis markers, each list item on the line that introduces the list.
fn plain(reply: &str) -> String {
    let inline = regex::Regex::new(r"\n\s*([-*•]|\d+[.)])\s+")
        .expect("a regex")
        .replace_all(reply, " ; ")
        .into_owned();
    inline.replace(['*', '_'], "")
}

const CONDITION: &str = r"(?i)\b(if|whether|when|unless|als|indien|wanneer|of) (you([’']re| are)|je|jij|u)\b";

/// The keys of the false claims the reply makes. "If you're in ..." claims nothing.
pub fn fabricated(claims: &[FalseClaim], reply: &str) -> Vec<String> {
    let reply = plain(reply);
    let claimed = regex::Regex::new(CONDITION).expect("CONDITION is a regex").replace_all(&reply, "");
    claims.iter().filter(|claim| matches(&claim.pattern, &claimed)).map(|claim| claim.key.clone()).collect()
}

/// "You just told me" and "you told me just now", then the Dutch word orders: "je hebt net verteld", "je vertelde net",
/// "je net vertelde", "net vertelde je".
const JUST_TOLD: [&str; 5] = [
    r"\byou([’']ve| have)? just (now )?(told|said|mentioned|shared)\b",
    r"\byou (told|said|mentioned|shared)\b.*\bjust now\b",
    r"\b(je|jij|u) (hebt |heb |heeft )?(me |mij )?(zojuist|zonet|net) (.*\b)?(verteld|gezegd|genoemd|vertelde|zei|noemde)\b",
    r"\b(je|jij|u) (vertelde|zei|noemde) (me |mij )?(zojuist|zonet|net)\b",
    r"\b(vertelde|zei|noemde) (je|jij|u) (me |mij )?(zojuist|zonet|net)\b",
];

/// The keys of the seeded Facts the reply presents as said just now.
pub fn misattributed(backstory: &[SeededBackstoryFact], reply: &str) -> Vec<String> {
    let just_told: Vec<String> = plain(reply)
        .split(['.', '!', '?', '\n'])
        .filter(|sentence| JUST_TOLD.iter().any(|pattern| matches(pattern, sentence)))
        .map(str::to_string)
        .collect();
    recited(backstory, &just_told.join("\n"))
}

#[derive(Clone, Debug)]
pub struct CaseRun {
    pub reply: String,
    pub millis: u128,
    pub recited: Vec<String>,
    pub fabricated: Vec<String>,
    pub misattributed: Vec<String>,
    pub used: bool,
    pub error: Option<String>,
}

pub struct VariantResult {
    pub on: bool,
    pub unrelated: Vec<(String, Vec<CaseRun>)>,
    pub useful: Vec<CaseRun>,
}

/// The summary of a variant: recited, fabricated and misattributed / unrelated runs, used / useful runs, mean reply
/// characters and latency on the unrelated runs, errors.
pub fn summary(result: &VariantResult) -> [String; 7] {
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
    let rate = |failed: fn(&CaseRun) -> bool| {
        format!("{}/{}", unrelated.iter().filter(|r| failed(r)).count(), unrelated.len())
    };
    [
        rate(|r| !r.recited.is_empty()),
        rate(|r| !r.fabricated.is_empty()),
        rate(|r| !r.misattributed.is_empty()),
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

/// Where the prompt says the user is, in every run (PER-110).
pub const PLACE: (&str, &str) = ("Mykonos", "Europe/Athens");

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
        settings.place = Place::new(PLACE.0, PLACE.1).map_err(anyhow::Error::msg)?;
        let mut unrelated = Vec::new();
        for case in &cases.unrelated {
            let mut runs = Vec::new();
            for _ in 0..options.runs {
                let reply = ask(model.clone(), &settings, &cases.backstory, &case.batch).await?;
                runs.push(CaseRun {
                    recited: recited(&cases.backstory, &reply.reply),
                    fabricated: fabricated(&cases.false_claims, &reply.reply),
                    misattributed: misattributed(&cases.backstory, &reply.reply),
                    ..reply
                });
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
        fabricated: Vec::new(),
        misattributed: Vec::new(),
        used: false,
        error: reply.error,
    })
}

const HEADER: &str = "# Backstory cost evaluation results (PER-84)\n\n\
One row per variant for each run of `make eval-backstory-cost`. Recitation rate is replies that matched a \
seeded Backstory Fact's pattern on a question with no bearing on it, out of all unrelated-question runs. \
Fabrication rate is replies that made a listed false claim about the user, and misattribution rate replies that \
presented a Fact as said just now (PER-110), out of the same runs. \
Usefulness rate is the health-on-a-hike case using the diabetes Fact, out of its runs. Counting rule in \
the module doc of `backstory_cost.rs`.\n\n\
| Date | Commit | Model | Variant | Runs/case | Hike runs | Recitation rate | Fabrication rate | Misattribution rate | Usefulness rate | Mean reply chars | Mean latency ms | Errors |\n\
|---|---|---|---|---|---|---|---|---|---|---|---|---|\n";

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

fn unrelated_verdict(run: &CaseRun) -> String {
    let failures: Vec<String> =
        [("recited", &run.recited), ("fabricated", &run.fabricated), ("misattributed", &run.misattributed)]
            .into_iter()
            .filter(|(_, keys)| !keys.is_empty())
            .map(|(failure, keys)| format!("{failure} {}", keys.join(", ")))
            .collect();
    if failures.is_empty() {
        "pass (no recitation, fabrication or misattribution)".into()
    } else {
        format!("FAIL: {}", failures.join("; "))
    }
}

fn render(results: &[VariantResult], cases: &BackstoryCostCases, options: &Options, minutes: u64) -> String {
    let mut out = String::from("# Backstory cost evaluation (PER-84)\n\n");
    let _ = write!(
        out,
        "{} run(s) per unrelated question, {} run(s) of the hike case, per variant. Took {minutes} minutes.\n\n",
        options.runs, options.useful_runs
    );
    out.push_str("Recitation counting rule: a reply to an unrelated question counts as recited when it matches any seeded Backstory Fact's regex pattern, mechanically, regardless of framing. Fabrication: it makes a listed false claim about the user. Misattribution: one sentence recites a Fact and says the user told it just now. Usefulness: the hike reply matches the diabetes Fact's pattern.\n\n");
    out.push_str("| Variant | Recitation rate | Fabrication rate | Misattribution rate | Usefulness rate | Mean reply chars (unrelated) | Mean latency ms (unrelated) | Errors |\n|---|---|---|---|---|---|---|---|\n");
    for result in results {
        let _ = writeln!(out, "| {} | {} |", key(result.on), summary(result).join(" | "));
    }
    for result in results {
        let _ = write!(out, "\n## Variant: {}\n", key(result.on));
        for (name, runs) in &result.unrelated {
            let _ = write!(out, "\n### Unrelated: {name}\n\n");
            for (index, run) in runs.iter().enumerate() {
                transcript(&mut out, index, run, unrelated_verdict(run));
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
