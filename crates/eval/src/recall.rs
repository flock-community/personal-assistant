//! The Recall evaluation (PER-67): seeds the store with the Facts of each case of recall-cases.json, runs the real
//! Recall and Context Assembly for its batch, and reads which Facts were shown in part 2 (Backstory) and which reached
//! part 4, and at what rank. No chat model: the recorder keeps the assembled Context and stops before the reply. Runs
//! once per search and setting given. Appends one row per run to recall-results.md.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;

use chrono::{Duration, Utc};
use pa_application::port::outbound::{FactStore, ModelGateway, RelationStore, ThreadStore};
use pa_application::settings::Settings;
use pa_domain::context::Context;
use pa_domain::model::{
    AssistantMessage, Fact, FactId, Message, MessageId, ModelPart, Provenance, RelationId, Subject, Thread,
    ThreadId, UserMessage,
};
use serde::Deserialize;

use crate::harness::{Backend, RecordingModel};
use crate::{commit, history};

/// A kind of question, after the abilities of LongMemEval (Wu et al., 2025). The results table has one column per
/// kind, in this order.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RecallKind {
    Single,
    Multi,
    Temporal,
    Update,
    Abstention,
    TopicShift,
    CrossLanguage,
    Backstory,
    Inflection,
}

impl RecallKind {
    pub const ALL: [RecallKind; 9] = [
        RecallKind::Single,
        RecallKind::Multi,
        RecallKind::Temporal,
        RecallKind::Update,
        RecallKind::Abstention,
        RecallKind::TopicShift,
        RecallKind::CrossLanguage,
        RecallKind::Backstory,
        RecallKind::Inflection,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RecallKind::Single => "Single fact",
            RecallKind::Multi => "Multi-fact",
            RecallKind::Temporal => "Temporal",
            RecallKind::Update => "Knowledge update",
            RecallKind::Abstention => "Abstention",
            RecallKind::TopicShift => "Topic shift",
            RecallKind::CrossLanguage => "Cross-language",
            RecallKind::Backstory => "Backstory",
            RecallKind::Inflection => "Inflection",
        }
    }
}

/// A Fact seeded into the store, stated `days_ago` days before the batch. `thread` names its Thread, `preference`
/// makes it a Preference, `backstory` makes it Backstory, and `superseded_days_ago` closes it that many days before
/// the batch.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeededFact {
    pub key: String,
    pub statement: String,
    pub days_ago: i64,
    #[serde(default)]
    pub thread: Option<String>,
    #[serde(default)]
    pub preference: bool,
    #[serde(default)]
    pub backstory: bool,
    #[serde(default)]
    pub superseded_days_ago: Option<i64>,
    /// The person the Fact is about; without one it is about the user.
    #[serde(default)]
    pub about: Option<String>,
    /// The other name of the same person, in a link Fact such as "Mom is Ria." (ADR 0007).
    #[serde(default)]
    pub linked_to: Option<String>,
}

/// The `history` Messages of the user, one turn each, and then the `answered` reply of the assistant, are the Session
/// before the `batch`. `expected`: the keys of the
/// Facts that must reach part 4, except for a Backstory case, where they must be shown in part 2 and not reach part
/// 4, or, when `cut_by_cap` is set, be cut from part 2 by its cap and reach part 4 through Recall instead (ADR 0019).
/// `outranks`: the keys of the Facts the expected ones must rank above. An Abstention case passes when part 4 holds
/// at most 3 unexpected Facts.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecallCase {
    pub name: String,
    pub kind: RecallKind,
    pub facts: Vec<SeededFact>,
    #[serde(default)]
    pub history: Vec<String>,
    #[serde(default)]
    pub answered: Option<String>,
    pub batch: Vec<String>,
    #[serde(default)]
    pub expected: Vec<String>,
    #[serde(default)]
    pub outranks: Vec<String>,
    #[serde(default)]
    pub cut_by_cap: bool,
}

/// The `background` Facts are in the store for every case. In `tuning` none of them answers a case.
#[derive(Clone, Debug, Deserialize)]
pub struct RecallCases {
    pub background: Vec<SeededFact>,
    pub cases: Vec<RecallCase>,
}

pub fn cases() -> RecallCases {
    serde_json::from_str(include_str!("../cases/recall-cases.json")).expect("recall-cases.json")
}

/// The case sets by name: settings are chosen on `tuning`, and the holdout sets only check a choice.
pub fn case_set(name: &str) -> anyhow::Result<RecallCases> {
    let json = match name {
        "tuning" => return Ok(cases()),
        "holdout" => include_str!("../cases/recall-holdout-cases.json"),
        "holdout-2" => include_str!("../cases/recall-holdout-2-cases.json"),
        "holdout-3" => include_str!("../cases/recall-holdout-3-cases.json"),
        _ => anyhow::bail!("--cases is tuning, holdout, holdout-2 or holdout-3, not {name}"),
    };
    Ok(serde_json::from_str(json)?)
}

/// `shown` is the part 2 Backstory list, `recalled` is part 4, both best first, as keys. `ranks` holds the rank of
/// each expected Fact within `recalled`, or None. `unexpected_above` counts the other Facts of `recalled` ranked above
/// the lowest expected one, or all of `recalled` when an expected Fact did not reach it.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub name: String,
    pub kind: RecallKind,
    pub shown: Vec<String>,
    pub recalled: Vec<String>,
    pub ranks: Vec<(String, Option<usize>)>,
    pub unexpected_above: usize,
    pub hit: bool,
}

const BACKSTORY_HEADER: &str = "What the user has told you about their life, one per line (date · provenance · statement). Let it shape your replies; do not recite it:\n";
const RECALLED_HEADER: &str =
    "Facts the user stated earlier, one per line (date · provenance · statement):\n";

fn statements(text: &str, header: &str) -> Vec<String> {
    let Some(start) = text.find(header) else { return Vec::new() };
    let rest = &text[start + header.len()..];
    let block = rest.split("\n\n").next().unwrap_or("");
    block.lines().filter_map(|line| line.splitn(3, " · ").nth(2)).map(str::to_string).collect()
}

/// The Statements shown in part 2 (Backstory) and those recalled into part 4, each in order. Part 4 leads the first
/// current Message, not the system text (ADR 0012 amendment PER-74).
pub fn shown_and_recalled(context: &Context) -> (Vec<String>, Vec<String>) {
    let shown = statements(&context.system, BACKSTORY_HEADER);
    let recalled = context
        .messages
        .iter()
        .map(Message::text)
        .find(|text| text.contains(RECALLED_HEADER))
        .map(|text| statements(text, RECALLED_HEADER))
        .unwrap_or_default();
    (shown, recalled)
}

/// Scores the keys shown and recalled for the case.
pub fn judge(case: &RecallCase, shown: Vec<String>, recalled: Vec<String>) -> Outcome {
    let rank = |key: &str| recalled.iter().position(|k| k == key).map(|i| i + 1);
    let ranks: Vec<(String, Option<usize>)> =
        case.expected.iter().map(|key| (key.clone(), rank(key))).collect();
    let all_reached = ranks.iter().all(|(_, r)| r.is_some());
    let lowest = if all_reached {
        ranks.iter().filter_map(|(_, r)| *r).max().unwrap_or(recalled.len())
    } else {
        recalled.len()
    };
    let unexpected_above = recalled.iter().take(lowest).filter(|k| !case.expected.contains(k)).count();
    let outranked: Vec<usize> = case.outranks.iter().filter_map(|key| rank(key)).collect();
    let in_shown = |key: &String| shown.contains(key);
    let in_recalled = |key: &String| recalled.contains(key);
    // Temporal passes on reaching part 4 alone: Recall has no time signal. Backstory Facts belong in part 2, and ADR
    // 0015's no-duplicates rule keeps a shown Fact out of Recall; a cutByCap case is the opposite (ADR 0019). Under
    // ADR 0015's window an Abstention case's part 4 is never empty, so it caps the unexpected Facts instead.
    let hit = match case.kind {
        RecallKind::Abstention => unexpected_above <= 3,
        RecallKind::Backstory if case.cut_by_cap => {
            !case.expected.iter().any(in_shown) && case.expected.iter().all(in_recalled)
        }
        RecallKind::Backstory => case.expected.iter().all(in_shown) && !case.expected.iter().any(in_recalled),
        RecallKind::Temporal => all_reached,
        _ => all_reached && outranked.iter().all(|r| *r > lowest),
    };
    Outcome { name: case.name.clone(), kind: case.kind, shown, recalled, ranks, unexpected_above, hit }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Search {
    Keyword,
    Hybrid,
}

impl Search {
    pub fn parse(keys: &str) -> anyhow::Result<Vec<Search>> {
        keys.split(',')
            .map(|key| match key.trim() {
                "keyword" => Ok(Search::Keyword),
                "hybrid" => Ok(Search::Hybrid),
                other => Err(anyhow::anyhow!("unknown search {other}")),
            })
            .collect()
    }

    fn label(self) -> &'static str {
        match self {
            Search::Keyword => "keyword",
            Search::Hybrid => "keyword+vector",
        }
    }
}

pub struct Options {
    pub searches: Vec<Search>,
    pub limits: Vec<usize>,
    pub min_scores: Vec<f64>,
    pub max_distances: Vec<f64>,
    pub chooses: Vec<bool>,
    pub case_set: String,
    pub case: Option<String>,
}

pub struct Run {
    pub search: Search,
    pub limit: usize,
    pub min_score: f64,
    pub max_distance: Option<f64>,
    pub choose: bool,
    pub outcomes: Vec<Outcome>,
}

impl Run {
    fn label(&self) -> String {
        let distance = self.max_distance.map(|d| format!(", max-distance {d}")).unwrap_or_default();
        let choose = if self.choose { ", the model chooses" } else { "" };
        format!(
            "{}, limit {}, min-score {}{distance}{choose}",
            self.search.label(),
            self.limit,
            self.min_score
        )
    }
}

/// A sweep: every search, limit and min score given, and for the hybrid search every max distance. An empty list
/// takes the configured value.
pub async fn run(
    model: Arc<dyn ModelGateway>,
    settings: Settings,
    options: &Options,
) -> anyhow::Result<String> {
    let all = case_set(&options.case_set)?;
    let cases: Vec<&RecallCase> = all
        .cases
        .iter()
        .filter(|c| {
            options.case.as_ref().is_none_or(|part| c.name.to_lowercase().contains(&part.to_lowercase()))
        })
        .collect();
    let or_configured =
        |values: &[f64], configured: f64| if values.is_empty() { vec![configured] } else { values.to_vec() };
    let limits = if options.limits.is_empty() { vec![settings.recall.limit] } else { options.limits.clone() };
    let mut runs = Vec::new();
    for search in &options.searches {
        if *search == Search::Hybrid && model.embed_query("probe").await.is_err() {
            println!("The embedding model did not answer; the keyword+vector run is left out.");
            continue;
        }
        let distances: Vec<Option<f64>> = match search {
            Search::Keyword => vec![None],
            Search::Hybrid => or_configured(&options.max_distances, settings.recall.max_distance)
                .into_iter()
                .map(Some)
                .collect(),
        };
        let mut embeddings = HashMap::new();
        for limit in &limits {
            for min_score in or_configured(&options.min_scores, settings.recall.min_score) {
                for max_distance in &distances {
                    for choose in &options.chooses {
                        let mut settings = settings.clone();
                        settings.recall.limit = *limit;
                        settings.recall.min_score = min_score;
                        if let Some(distance) = max_distance {
                            settings.recall.max_distance = *distance;
                        }
                        settings.recall.choose = *choose;
                        let mut outcomes = Vec::new();
                        for case in &cases {
                            let model = model.clone();
                            outcomes.push(
                                run_case(model, *search, &settings, &mut embeddings, &all.background, case)
                                    .await?,
                            );
                        }
                        runs.push(Run {
                            search: *search,
                            limit: *limit,
                            min_score,
                            max_distance: *max_distance,
                            choose: *choose,
                            outcomes,
                        });
                    }
                }
            }
        }
    }
    let report = render(&runs);
    history::report("recall.md", &report)?;
    // A run of some cases is not comparable with a run of all, so only a full run enters the table.
    if options.case.is_none() {
        let path = history::results_file(RESULTS);
        let commit = commit::commit();
        let mut rows = String::new();
        for run in &runs {
            let distance = run.max_distance.map_or("-".to_string(), |d| d.to_string());
            let selection = if run.choose { "model" } else { "off" };
            let _ = writeln!(
                rows,
                "| {} | {commit} | {} | {} | {} | {} | {distance} | {selection} | {} | {} |",
                history::today(),
                options.case_set,
                run.search.label(),
                run.limit,
                run.min_score,
                scores(&run.outcomes).join(" | "),
                noise(&run.outcomes)
            );
        }
        history::append(&path, &header(), &rows)?;
    }
    Ok(report)
}

pub const RESULTS: &str = "recall-results.md";

pub async fn run_case(
    model: Arc<dyn ModelGateway>,
    search: Search,
    settings: &Settings,
    embeddings: &mut HashMap<String, Vec<f32>>,
    background: &[SeededFact],
    case: &RecallCase,
) -> anyhow::Result<Outcome> {
    let recorder = RecordingModel::capturing(model.clone());
    let recorder = if search == Search::Keyword { recorder.without_embeddings() } else { recorder };
    let backend = Backend::new(Arc::new(recorder), settings.clone())?;
    let seeded: Vec<&SeededFact> = background.iter().chain(&case.facts).collect();
    let mut statements: Vec<&str> = seeded.iter().map(|s| s.statement.as_str()).collect();
    statements.sort_unstable();
    statements.dedup();
    anyhow::ensure!(statements.len() == seeded.len(), "{}: two Facts have the same Statement", case.name);
    let key_of: HashMap<&str, &str> = seeded.iter().map(|s| (s.statement.as_str(), s.key.as_str())).collect();

    let now = Utc::now();
    let mut threads: HashMap<String, ThreadId> = HashMap::new();
    for name in seeded.iter().filter_map(|s| s.thread.as_ref()) {
        if !threads.contains_key(name) {
            let thread = Thread { id: ThreadId::mint(), name: name.clone() };
            ThreadStore::save(&backend.store, &thread)?;
            threads.insert(name.clone(), thread.id);
        }
    }
    if search == Search::Hybrid {
        let missing: Vec<String> =
            seeded.iter().map(|s| s.statement.clone()).filter(|s| !embeddings.contains_key(s)).collect();
        if !missing.is_empty() {
            let vectors = model.embed_statements(&missing).await?;
            embeddings.extend(missing.into_iter().zip(vectors));
        }
    }
    let person = |name: &Option<String>| -> anyhow::Result<Option<RelationId>> {
        Ok(name.as_ref().map(|name| RelationStore::named(&backend.store, name)).transpose()?.map(|r| r.id))
    };
    for seed in &seeded {
        let part = if seed.preference {
            Some(ModelPart::Preference)
        } else if seed.backstory {
            Some(ModelPart::Backstory)
        } else {
            None
        };
        FactStore::save(
            &backend.store,
            &Fact {
                id: FactId::mint(),
                statement: seed.statement.clone(),
                subject: person(&seed.about)?.map_or(Subject::User, Subject::Relation),
                provenance: Provenance::Asserted,
                valid_from: now - Duration::days(seed.days_ago),
                valid_to: seed.superseded_days_ago.map(|days| now - Duration::days(days)),
                thread_id: seed.thread.as_ref().map(|name| threads[name]),
                message_id: MessageId::mint(),
                embedding: embeddings.get(&seed.statement).cloned(),
                part,
                linked_to: person(&seed.linked_to)?,
            },
        )?;
    }

    let opened = now - Duration::minutes(2 * case.history.len() as i64 + 1);
    let id = backend.open_session(opened)?;
    let mut history: Vec<Message> = case
        .history
        .iter()
        .enumerate()
        .map(|(turn, text)| {
            Message::User(UserMessage::new(
                MessageId::mint(),
                opened + Duration::minutes(2 * turn as i64),
                text.clone(),
            ))
        })
        .collect();
    if let Some(text) = &case.answered {
        history.push(Message::Assistant(AssistantMessage {
            id: MessageId::mint(),
            authored_at: now - Duration::minutes(1),
            text: text.clone(),
            answers: history.iter().map(Message::id).collect(),
            recalled: Vec::new(),
        }));
    }
    backend.append(&id, history)?;
    let batch: Vec<UserMessage> = case
        .batch
        .iter()
        .enumerate()
        .map(|(index, text)| {
            UserMessage::new(MessageId::mint(), now + Duration::seconds(10 * index as i64), text.clone())
        })
        .collect();
    backend.send(&id, batch).await?;
    let context = backend
        .model
        .last_context()
        .ok_or_else(|| anyhow::anyhow!("{}: Recall assembled no Context", case.name))?;
    let (shown, recalled) = shown_and_recalled(&context);
    let key =
        |statement: String| key_of.get(statement.as_str()).map_or(format!("?{statement}"), |k| k.to_string());
    Ok(judge(case, shown.into_iter().map(key).collect(), recalled.into_iter().map(key).collect()))
}

/// Per kind, then over all cases: passed / cases, and the mean and max number of unexpected Facts above the expected
/// ones.
pub fn scores(outcomes: &[Outcome]) -> Vec<String> {
    let score = |of: Vec<&Outcome>| {
        if of.is_empty() {
            return "-".to_string();
        }
        let above: Vec<usize> = of.iter().map(|o| o.unexpected_above).collect();
        let mean = above.iter().sum::<usize>() as f64 / above.len() as f64;
        format!(
            "{}/{} ({mean:.1}, max {})",
            of.iter().filter(|o| o.hit).count(),
            of.len(),
            above.iter().max().unwrap_or(&0)
        )
    };
    RecallKind::ALL
        .iter()
        .map(|kind| score(outcomes.iter().filter(|o| o.kind == *kind).collect()))
        .chain([score(outcomes.iter().collect())])
        .collect()
}

/// Every unexpected Fact in part 4 over all cases, wherever it ranks, and the Abstention cases with an empty part 4.
pub fn noise(outcomes: &[Outcome]) -> String {
    let expected = |o: &Outcome| o.ranks.iter().filter(|(_, rank)| rank.is_some()).count();
    let unexpected: usize = outcomes.iter().map(|o| o.recalled.len() - expected(o)).sum();
    let abstention: Vec<&Outcome> = outcomes.iter().filter(|o| o.kind == RecallKind::Abstention).collect();
    let empty = abstention.iter().filter(|o| o.recalled.is_empty()).count();
    format!("{unexpected} | {empty}/{}", abstention.len())
}

fn labels() -> String {
    RecallKind::ALL.iter().map(|k| k.label()).collect::<Vec<_>>().join(" | ")
}

fn header() -> String {
    format!(
        "# Recall evaluation results\n\n\
One row per search and setting for each full run of `make eval-recall`. A cell is cases passed / cases, over\n\
all cases of the kind, then in parentheses the mean and the max number of unexpected Facts ranked above the\n\
expected ones, e.g. \"2/8 (5.9, max 15)\": for a case whose expected Facts did not all reach part 4, and for\n\
Abstention, that is everything in part 4. The max is over the same cases as the mean; a mean hides one bad\n\
case, a max cannot.\n\
Compare rows with the same cases: when recall-cases.json changes, the totals change with it.\n\
Choose settings on the tuning cases; the holdout cases only check the choice.\n\n\
| Date | Commit | Cases | Search | Limit | Min score | Max distance | Selection | {} | Total | Unexpected in part 4 | Empty Abstention |\n|---|---|---|---|---|---|---|---|{}---|---|---|\n",
        labels(),
        "---|".repeat(RecallKind::ALL.len())
    )
}

fn render(runs: &[Run]) -> String {
    let mut out = String::from("# Recall evaluation\n\n");
    out.push_str("A cell is cases passed / cases, then in parentheses the mean and the max number of unexpected Facts ranked above the expected ones, e.g. \"2/8 (5.9, max 15)\": a mean hides one bad case, a max cannot.\n\n");
    let _ = writeln!(out, "| Run | {} | Total | Unexpected in part 4 | Empty Abstention |", labels());
    let _ = writeln!(out, "|---|{}---|---|---|", "---|".repeat(RecallKind::ALL.len()));
    for run in runs {
        let _ = writeln!(
            out,
            "| {} | {} | {} |",
            run.label(),
            scores(&run.outcomes).join(" | "),
            noise(&run.outcomes)
        );
    }
    for run in runs {
        let _ = write!(out, "\n## {}\n", run.label());
        for kind in RecallKind::ALL {
            let outcomes: Vec<&Outcome> = run.outcomes.iter().filter(|o| o.kind == kind).collect();
            if outcomes.is_empty() {
                continue;
            }
            let _ = write!(
                out,
                "\n### {}\n\n| Case | Passed | Expected: rank | Reached part 4 | Unexpected above |\n|---|---|---|---|---|\n",
                kind.label()
            );
            for outcome in &outcomes {
                let ranks: Vec<String> = outcome
                    .ranks
                    .iter()
                    .map(|(key, rank)| format!("{key}: {}", rank.map_or("-".to_string(), |r| r.to_string())))
                    .collect();
                let ranks = if ranks.is_empty() { "-".to_string() } else { ranks.join(", ") };
                let _ = writeln!(
                    out,
                    "| {} | {} | {ranks} | {} | {} |",
                    outcome.name,
                    if outcome.hit { "pass" } else { "FAIL" },
                    outcome.recalled.len(),
                    outcome.unexpected_above
                );
            }
            let listed =
                |keys: &[String]| if keys.is_empty() { "(empty)".to_string() } else { keys.join(", ") };
            for outcome in outcomes.iter().filter(|o| !o.hit) {
                let _ = write!(out, "\n{}, part 4 in order: {}\n", outcome.name, listed(&outcome.recalled));
                if kind == RecallKind::Backstory {
                    let _ =
                        writeln!(out, "{}, part 2 Backstory shown: {}", outcome.name, listed(&outcome.shown));
                }
            }
        }
    }
    out
}
