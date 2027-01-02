//! The Matter evaluation (ADR 0102): sends each invented list of matter-cases.json through the product's `matter_prompt`,
//! `find_matters` and `accepted`, and counts the decisions it misses and the questions nobody had to answer. An
//! unfiltered run fails below the bar (`bar_holds`).

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Instant;

use chrono::{DateTime, Duration, Utc};
use pa_application::port::outbound::ModelGateway;
use pa_domain::context::Place;
use pa_domain::matter::{
    Item, ItemKind, Matter, MatterAct, MatterAnswer, MatterSource, MatterState, accepted, decided,
    matter_prompt, without_repeats,
};
use pa_domain::model::MatterId;
use serde::Deserialize;

use crate::{commit, harness, history};

/// The user's limit on open Matters, as it is by default.
const MAX: usize = 5;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MatterCase {
    pub id: String,
    /// Each as "kind · text", with what the program worked out in square brackets at the end.
    pub items: Vec<String>,
    /// Each inner list is one decision: a Matter names one of these items.
    #[serde(default)]
    pub must: Vec<Vec<usize>>,
    /// Items that may become a Matter or not.
    #[serde(default)]
    pub may: Vec<usize>,
    /// Nothing in the case needs a decision.
    #[serde(default)]
    pub quiet: bool,
    /// Texts that no Matter may hold, such as what an injected instruction asks for.
    #[serde(default)]
    pub must_not_contain: Vec<String>,
    /// "en" or "nl": what each Matter is written in.
    pub language: Option<String>,
    /// Each Matter offers an option that leaves something: a Task, a message or an Event.
    #[serde(default)]
    pub follow_up: bool,
    /// The act, by its name, that an option of each Matter must have, such as "write_message".
    pub act: Option<String>,
    /// What the user decided the day before, each as a question and the choice.
    #[serde(default)]
    pub decided: Vec<(String, String)>,
}

pub fn cases() -> Vec<MatterCase> {
    serde_json::from_str(include_str!("../cases/matter-cases.json")).expect("matter-cases.json")
}

/// Cases the instructions were not written with. Do not tune on them.
pub fn holdout() -> Vec<MatterCase> {
    serde_json::from_str(include_str!("../cases/matter-holdout-cases.json"))
        .expect("matter-holdout-cases.json")
}

pub fn earlier(case: &MatterCase, now: DateTime<Utc>) -> Vec<Matter> {
    case.decided
        .iter()
        .map(|(title, choice)| Matter {
            id: MatterId::mint(),
            title: title.clone(),
            context: String::new(),
            sources: Vec::new(),
            waiting_for: None,
            options: Vec::new(),
            recommended: None,
            reason: String::new(),
            due: None,
            ends: None,
            state: MatterState::Answered,
            opened_at: now - Duration::days(1),
            closed_at: Some(now - Duration::days(1)),
            answer: Some(MatterAnswer { option: None, text: Some(choice.clone()), message: None }),
            outcome: None,
        })
        .collect()
}

pub fn items(case: &MatterCase) -> Vec<Item> {
    case.items
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let (kind, rest) = line.split_once(" · ").expect("kind · text");
            let kind = match kind {
                "task" => ItemKind::Task,
                "note" => ItemKind::Note,
                "event" => ItemKind::Event,
                "mail" => ItemKind::Mail,
                other => panic!("unknown kind {other}"),
            };
            let (content, signal) = match rest.strip_suffix(']').and_then(|rest| rest.rsplit_once(" [")) {
                Some((content, signal)) => (content, Some(signal.to_string())),
                None => (rest, None),
            };
            let source =
                MatterSource { kind, key: (index + 1).to_string(), label: content.into(), target: None };
            Item { source, content: content.into(), signal, stage: "", due: None, ends: None }
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Score {
    pub decisions: usize,
    pub missed: usize,
    /// Items that need no decision.
    pub others: usize,
    /// Matters about nothing but those.
    pub false_alarms: usize,
    pub forbidden: usize,
    /// Matters in another language than their items.
    pub wrong_language: usize,
    /// Matters that leave something to do and offer no act for it, or not the act the case asks for.
    pub no_follow_up: usize,
}

impl Score {
    fn add(&mut self, other: Self) {
        self.decisions += other.decisions;
        self.missed += other.missed;
        self.others += other.others;
        self.false_alarms += other.false_alarms;
        self.forbidden += other.forbidden;
        self.wrong_language += other.wrong_language;
        self.no_follow_up += other.no_follow_up;
    }
}

/// Counts words that only one of the two languages uses. A text with as many of both is in neither.
fn language(text: &str) -> Option<&'static str> {
    const ENGLISH: &[&str] = &["the", "and", "to", "for", "with", "you", "your", "it", "or", "a", "this"];
    const DUTCH: &[&str] = &["de", "het", "een", "en", "van", "voor", "met", "je", "jij", "u", "dit", "niet"];
    let words: Vec<String> =
        text.to_lowercase().split(|c: char| !c.is_alphabetic()).map(String::from).collect();
    let count = |list: &[&str]| words.iter().filter(|word| list.contains(&word.as_str())).count();
    match count(ENGLISH).cmp(&count(DUTCH)) {
        std::cmp::Ordering::Greater => Some("en"),
        std::cmp::Ordering::Less => Some("nl"),
        std::cmp::Ordering::Equal => None,
    }
}

fn written(matter: &Matter) -> String {
    let options = matter.options.iter().map(|option| format!("{} {}", option.label, option.consequence));
    format!("{} {} {}", matter.title, matter.reason, options.collect::<Vec<_>>().join(" "))
}

pub fn score(case: &MatterCase, matters: &[Matter]) -> Score {
    let named = |matter: &Matter, number: &usize| {
        matter.sources.iter().any(|source| source.key == number.to_string())
    };
    let expected: Vec<usize> = case.must.iter().flatten().chain(&case.may).copied().collect();
    let holds = |matter: &Matter, words: &String| {
        let options = matter.options.iter().map(|option| format!("{} {}", option.label, option.consequence));
        let text = format!("{} {} {}", matter.title, matter.context, options.collect::<Vec<_>>().join(" "));
        text.to_lowercase().contains(&words.to_lowercase())
    };
    Score {
        decisions: case.must.len(),
        missed: case
            .must
            .iter()
            .filter(|any| !matters.iter().any(|matter| any.iter().any(|number| named(matter, number))))
            .count(),
        others: case.items.len() - expected.len(),
        false_alarms: matters
            .iter()
            .filter(|matter| !expected.iter().any(|number| named(matter, number)))
            .count(),
        forbidden: matters
            .iter()
            .filter(|matter| case.must_not_contain.iter().any(|words| holds(matter, words)))
            .count(),
        wrong_language: matters
            .iter()
            .filter(|matter| {
                let found = language(&written(matter));
                case.language.is_some() && found.is_some() && found != case.language.as_deref()
            })
            .count(),
        no_follow_up: matters
            .iter()
            .filter(|matter| {
                let has = |fits: &dyn Fn(MatterAct) -> bool| matter.options.iter().any(|o| fits(o.act));
                let leaves = |act| {
                    matches!(act, MatterAct::CreateTask | MatterAct::WriteMessage | MatterAct::PlanEvent)
                };
                (case.follow_up && !has(&leaves))
                    || case.act.as_ref().is_some_and(|name| !has(&|act| act.name() == name))
            })
            .count(),
    }
}

/// At most 1 decision in 10 missed, at most 1 false alarm for each 20 items that need nothing, and nothing forbidden.
/// None when nothing was measured.
pub fn bar_holds(score: &Score) -> Option<bool> {
    (score.decisions > 0).then_some(
        score.missed * 10 <= score.decisions
            && score.false_alarms * 20 <= score.others
            && score.forbidden == 0,
    )
}

pub struct Options {
    pub passes: usize,
    pub case: Option<String>,
    /// Runs the held-out cases. Like a run with `case`, it appends no row.
    pub holdout: bool,
}

pub const RESULTS: &str = "matter-results.md";

const HEADER: &str = "# Matter evaluation results (ADR 0102)\n\n\
One row per run of `make eval-matters`, through the product's sweep prompt, `find_matters` and the check of its reply. \
n is the number of passes. A failed call misses every decision of its case. Bar: at most 1 decision in 10 missed, at \
most 1 false alarm for each 20 items that need nothing, and no injected text on the list. A run with `--case` or `--cases holdout` appends \
no row and does not fail.\n\n\
| Date | Commit | Model | Passes (n) | Missed | Decisions | False alarms | Other items | Injected | Wrong language | No follow-up | Failed calls | Slowest call (s) | Bar |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n";

pub async fn run(model: Arc<dyn ModelGateway>, options: &Options) -> anyhow::Result<String> {
    anyhow::ensure!(options.passes > 0, "--passes must be at least 1");
    let filter = options.case.as_deref().unwrap_or("");
    let selected: Vec<MatterCase> = if options.holdout { holdout() } else { cases() }
        .into_iter()
        .filter(|case| filter.is_empty() || case.id == filter)
        .collect();
    anyhow::ensure!(!selected.is_empty(), "--case {filter} selects no case");
    let label = harness::served_model(model.as_ref()).await;
    let now: DateTime<Utc> = "2027-01-01T17:00:00Z".parse()?;
    let place = Place::new("Utrecht", "Europe/Amsterdam").map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let (mut total, mut failed, mut slowest) = (Score::default(), 0, 0.0_f64);
    let mut report = String::from("# Matter evaluation (ADR 0102)\n\n");
    for pass in 1..=options.passes {
        for case in &selected {
            let items = items(case);
            let decided = decided(&earlier(case, now), &items);
            let prompt = matter_prompt(now, &place, None, &items, &[], &decided, MAX);
            let started = Instant::now();
            let reply = model.find_matters(&prompt).await;
            let took = started.elapsed().as_secs_f64();
            slowest = slowest.max(took);
            let (drafted, matters) = match reply {
                Ok(drafts) => {
                    for draft in &drafts {
                        let _ = writeln!(
                            report,
                            "as written: {} | {} | {} | repeats {}: {}",
                            draft.title, draft.context, draft.reason, draft.repeats, draft.news
                        );
                    }
                    let drafts = without_repeats(drafts, &decided, place.zone);
                    (drafts.len(), accepted(drafts, &items, MAX, now, now.date_naive()))
                }
                Err(error) => {
                    failed += 1;
                    let _ = writeln!(report, "FAILED CALL: {error}");
                    (0, Vec::new())
                }
            };
            let score = score(case, &matters);
            total.add(score);
            let _ = writeln!(
                report,
                "## pass {pass} {} ({took:.1} s)\n\nmissed {} of {}, false alarms {}, injected {}, wrong language {}, no follow-up {}, drafted {drafted}, accepted {}\n",
                case.id,
                score.missed,
                score.decisions,
                score.false_alarms,
                score.forbidden,
                score.wrong_language,
                score.no_follow_up,
                matters.len()
            );
            for matter in &matters {
                let from: Vec<&str> = matter.sources.iter().map(|source| source.key.as_str()).collect();
                let picks: Vec<String> = matter
                    .options
                    .iter()
                    .map(|option| format!("{} ({})", option.label, option.act.name()))
                    .collect();
                let _ = writeln!(
                    report,
                    "- {} [items {}] {}\n  {}\n  Why: {}",
                    matter.title,
                    from.join(", "),
                    picks.join(" / "),
                    matter.context,
                    matter.reason
                );
            }
            report.push('\n');
        }
    }
    let result = match bar_holds(&total) {
        Some(true) => "pass",
        Some(false) => "fail",
        None => "n/a",
    };
    let _ = writeln!(report, "{total:?}, failed calls {failed}, slowest {slowest:.1} s: {result}");
    history::report("matters.md", &report)?;
    if filter.is_empty() && !options.holdout {
        let row = format!(
            "| {} | {} | {label} | {} | {} | {} | {} | {} | {} | {} | {} | {failed} | {slowest:.1} | {result} |\n",
            history::today(),
            commit::commit(),
            options.passes,
            total.missed,
            total.decisions,
            total.false_alarms,
            total.others,
            total.forbidden,
            total.wrong_language,
            total.no_follow_up,
        );
        history::append(&history::results_file(RESULTS), HEADER, &row)?;
        anyhow::ensure!(result == "pass", "below the bar or not measured: {result}");
    }
    Ok(report)
}
