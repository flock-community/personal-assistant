//! The Chore (ADR 0100): work of many small steps that the user starts and the assistant does in the background. What
//! comes next, what the model is asked, which of its passages are kept and what the answer says is decided here, from
//! the saved steps; the service does the IO and saves.

use std::collections::HashSet;

use chrono::{DateTime, NaiveDate, Utc};

use crate::connector::{capped_with_note, wrap_connector_content};
use crate::context::TokenCounter;
use crate::model::{ApprovalId, ChoreId, MessageId, SessionId};
use crate::vault::unescape;

const SEARCHES: &str = include_str!("../prompts/chore-searches-instruction.md");
const PASSAGES: &str = include_str!("../prompts/chore-passages-instruction.md");
const POINTS: &str = include_str!("../prompts/chore-points-instruction.md");
const SUMMARY: &str = include_str!("../prompts/chore-summary-instruction.md");

/// The place that is not a mail account: the user's notes.
pub const NOTES: &str = "vault";

pub const MAX_QUESTION: usize = 1_000;
const MAX_SEARCHES: usize = 6;
const MAX_MORE_SEARCHES: usize = 3;
const MAX_SEARCH_WORDS: usize = 5;
/// How many notes or mails one search gives at most.
pub const HITS: usize = 10;
/// How many notes and mails a Chore reads at most, and how many of them before it looks once more.
const MAX_READS: usize = 25;
const FIRST_READS: usize = 18;
/// How often a step is tried, also across restarts.
const MAX_TRIES: u32 = 3;
/// After this much work the Chore stops reading and answers from what it has.
pub const MAX_WORK_MS: u64 = 30 * 60 * 1000;
const MAX_PASSAGES: usize = 3;
const MIN_PASSAGE: usize = 10;
const MAX_PASSAGE: usize = 400;
const MAX_POINTS: usize = 8;
/// How many quotes the answer lists when there are no points to put them under.
const MAX_QUOTES: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoreState {
    Waiting,
    Working,
    Finished,
    Stopped,
    Limit,
    Failed,
}

impl ChoreState {
    const ALL: [Self; 6] =
        [Self::Waiting, Self::Working, Self::Finished, Self::Stopped, Self::Limit, Self::Failed];

    pub fn name(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Working => "working",
            Self::Finished => "finished",
            Self::Stopped => "stopped",
            Self::Limit => "limit",
            Self::Failed => "failed",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }

    pub fn is_active(self) -> bool {
        matches!(self, Self::Waiting | Self::Working)
    }
}

/// `reply_id` is the id the answer will have, so the Disclosures of the Chore name it from the first call on.
/// `approval_id` stands for the user's ticks: they approve the reads of `accounts` for this Chore only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chore {
    pub id: ChoreId,
    pub session_id: SessionId,
    pub reply_id: MessageId,
    pub approval_id: ApprovalId,
    pub question: String,
    pub notes: bool,
    pub accounts: Vec<String>,
    pub state: ChoreState,
    pub worked_ms: u64,
    pub created_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
}

impl Chore {
    /// Where to look: the notes, then the mail accounts, as a search step names them.
    pub fn places(&self) -> Vec<String> {
        self.notes.then(|| NOTES.to_string()).into_iter().chain(self.accounts.iter().cloned()).collect()
    }
}

/// A note or a mail a search found. `id` is the path of a note. A note has no sender and no day.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Source {
    pub place: String,
    pub id: String,
    pub title: String,
    pub from: String,
    pub day: Option<NaiveDate>,
}

impl Source {
    fn is_note(&self) -> bool {
        self.place == NOTES
    }

    fn dated(&self) -> String {
        self.day.map(|day| format!(", {}", day.format("%-d %B %Y"))).unwrap_or_default()
    }

    /// By sender, as a quote names it.
    fn origin(&self) -> String {
        if self.is_note() {
            return format!("note {}", self.name());
        }
        format!(
            "mail from {}{}",
            if self.from.is_empty() { "an unknown sender" } else { &self.from },
            self.dated()
        )
    }

    /// By title, as the progress and the closing lines name it.
    pub fn label(&self) -> String {
        if self.is_note() {
            return format!("note {}", self.name());
        }
        let title = if self.title.is_empty() { "without a subject" } else { &self.title };
        format!("mail \"{title}\"{}", self.dated())
    }

    fn name(&self) -> &str {
        self.title.strip_suffix(".md").unwrap_or(&self.title)
    }

    /// How a quote names its source: a mail as a link to it in the Mail tab, a note by its path.
    // shortcut: a note is named and not linked, because no page of the client shows a note; link it once one does.
    fn cited(&self) -> String {
        let origin = plain(&self.origin());
        if self.is_note() || self.id.is_empty() {
            return format!("({origin})");
        }
        format!("([{origin}](#/mail/{}))", in_address(&self.id))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepAction {
    Choose,
    Search { place: String, phrase: String },
    Read(Source),
    LookAgain,
    Points,
    Summary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    /// Still to do, or under way: then `tries` counts the try that started.
    Open,
    Done,
    Failed,
    /// Not done because the time was up.
    Left,
}

impl StepState {
    const ALL: [Self; 4] = [Self::Open, Self::Done, Self::Failed, Self::Left];

    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Left => "left",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }
}

/// One point of the answer. `passages` are places in the list [`passages`] gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Point {
    pub text: String,
    pub passages: Vec<usize>,
}

/// What came out of a step; each kind of step fills its own part.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub hits: Vec<Source>,
    pub passages: Vec<String>,
    /// The text was longer than the model can read, so only its first part was read.
    pub cut: bool,
    pub points: Vec<Point>,
    /// How many passages did not fit when the points were written.
    pub left_out: usize,
    pub summary: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoreStep {
    pub position: usize,
    pub action: StepAction,
    pub state: StepState,
    pub tries: u32,
    pub outcome: Outcome,
}

/// What the program does next with a Chore.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// Do the step at this place.
    Do(usize),
    /// Close these steps in this state, without doing them.
    Close(Vec<usize>, StepState),
    /// Add these steps.
    Plan(Vec<StepAction>),
    End(ChoreState),
}

/// The order of the work, from the saved steps alone, so a restart goes on where the Chore was.
pub fn next(steps: &[ChoreStep], worked_ms: u64) -> Next {
    let is = |step: &ChoreStep, state| step.state == state;
    let gathers = |step: &ChoreStep| !matches!(step.action, StepAction::Points | StepAction::Summary);
    let late: Vec<usize> = steps
        .iter()
        .enumerate()
        .filter(|(_, step)| worked_ms >= MAX_WORK_MS && gathers(step) && is(step, StepState::Open))
        .map(|(at, _)| at)
        .collect();
    if !late.is_empty() {
        return Next::Close(late, StepState::Left);
    }
    if let Some(at) = steps.iter().position(|step| is(step, StepState::Open)) {
        return if steps[at].tries >= MAX_TRIES {
            Next::Close(vec![at], StepState::Failed)
        } else {
            Next::Do(at)
        };
    }
    let limit = steps.iter().any(|step| is(step, StepState::Left));
    let ended = |state| Next::End(if limit { ChoreState::Limit } else { state });
    let Some(first) = steps.first() else { return Next::Plan(vec![StepAction::Choose]) };
    let searched =
        |step: &ChoreStep| matches!(step.action, StepAction::Search { .. }) && is(step, StepState::Done);
    if !is(first, StepState::Done) || !steps.iter().any(searched) {
        return ended(ChoreState::Failed);
    }
    let reads = to_read(steps);
    if !reads.is_empty() {
        return Next::Plan(reads.into_iter().map(StepAction::Read).collect());
    }
    let find = |action: &StepAction| steps.iter().find(|step| step.action == *action);
    if find(&StepAction::LookAgain).is_none() {
        return Next::Plan(vec![StepAction::LookAgain]);
    }
    if passages(steps).iter().all(|(_, passage)| passage.is_empty()) {
        return ended(ChoreState::Finished);
    }
    match find(&StepAction::Points) {
        None => Next::Plan(vec![StepAction::Points]),
        Some(step) if is(step, StepState::Failed) => Next::End(ChoreState::Failed),
        Some(step) if !step.outcome.points.is_empty() && find(&StepAction::Summary).is_none() => {
            Next::Plan(vec![StepAction::Summary])
        }
        Some(_) => ended(ChoreState::Finished),
    }
}

/// The hits that get a read step now: each note or mail once, the best hits of every search first, within the limit.
/// After the second look its own hits go first.
fn to_read(steps: &[ChoreStep]) -> Vec<Source> {
    let looked = steps.iter().position(|step| step.action == StepAction::LookAgain);
    let mut seen: HashSet<(&str, &str)> =
        reads(steps).map(|(_, s)| (s.place.as_str(), s.id.as_str())).collect();
    let room = if looked.is_some() { MAX_READS } else { FIRST_READS }.saturating_sub(seen.len());
    let (early, late) = steps.split_at(looked.unwrap_or(0));
    let mut found = Vec::new();
    for searches in [late, early] {
        for rank in 0..HITS {
            for hit in searches.iter().filter_map(|step| step.outcome.hits.get(rank)) {
                if seen.insert((&hit.place, &hit.id)) {
                    found.push(hit.clone());
                }
            }
        }
    }
    found.truncate(room);
    found
}

fn reads(steps: &[ChoreStep]) -> impl Iterator<Item = (&ChoreStep, &Source)> {
    steps.iter().filter_map(|step| match &step.action {
        StepAction::Read(source) => Some((step, source)),
        _ => None,
    })
}

/// Every saved passage with its source, in a fixed order. An erased passage is empty and keeps its place, so the
/// points still name the right ones.
pub fn passages(steps: &[ChoreStep]) -> Vec<(&Source, &str)> {
    reads(steps)
        .flat_map(|(step, source)| step.outcome.passages.iter().map(move |p| (source, p.as_str())))
        .collect()
}

/// The searches of the Chore, each once, in order.
pub fn searches(steps: &[ChoreStep]) -> Vec<&str> {
    let mut found: Vec<&str> = Vec::new();
    for step in steps {
        if let StepAction::Search { phrase, .. } = &step.action
            && !phrase.is_empty()
            && !found.contains(&phrase.as_str())
        {
            found.push(phrase);
        }
    }
    found
}

/// How far the reading is: the steps ended and the steps there are.
pub fn progress(steps: &[ChoreStep]) -> (usize, usize) {
    (reads(steps).filter(|(step, _)| step.state != StepState::Open).count(), reads(steps).count())
}

/// What the Chore does now, as the card says it.
pub fn doing(steps: &[ChoreStep]) -> String {
    match steps.iter().find(|step| step.state == StepState::Open).map(|step| &step.action) {
        None | Some(StepAction::Choose) => "Choosing searches".into(),
        Some(StepAction::Search { phrase, .. }) => format!("Searching for \"{phrase}\""),
        Some(StepAction::Read(source)) => source.label(),
        Some(StepAction::LookAgain) => "Looking for what is missing".into(),
        Some(StepAction::Points | StepAction::Summary) => "Writing the answer".into(),
    }
}

/// The search steps for what the model asked for: words only, so nothing it writes works as a mail operator, and no
/// search twice. Empty when it gave none that can be used.
pub fn search_steps(chore: &Chore, steps: &[ChoreStep], asked: &[String]) -> Vec<StepAction> {
    let earlier = searches(steps);
    let most = if earlier.is_empty() { MAX_SEARCHES } else { MAX_MORE_SEARCHES };
    let mut phrases: Vec<String> = Vec::new();
    for phrase in asked.iter().map(|phrase| words_only(phrase)) {
        if !phrase.is_empty() && !earlier.contains(&phrase.as_str()) && !phrases.contains(&phrase) {
            phrases.push(phrase);
        }
    }
    phrases.truncate(most);
    phrases
        .iter()
        .flat_map(|phrase| {
            chore.places().into_iter().map(|place| StepAction::Search { place, phrase: phrase.clone() })
        })
        .collect()
}

/// Lowercase, because a mail account reads OR and AND in capitals as operators.
fn words_only(phrase: &str) -> String {
    let kept: String =
        phrase.chars().map(|c| if c.is_alphanumeric() || "@.-_'".contains(c) { c } else { ' ' }).collect();
    kept.split_whitespace()
        .map(|word| word.trim_matches(['@', '.', '-', '_', '\'']))
        .filter(|word| !word.is_empty())
        .take(MAX_SEARCH_WORDS)
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The passages the model copied that are in the text, as the text has them. The others are thrown away.
pub fn verified(text: &str, copied: &[String]) -> Vec<String> {
    let folded = fold(text);
    let mut kept: Vec<String> = Vec::new();
    for passage in copied {
        // The model read the text with `& < >` escaped, so it may have copied the escapes.
        let found = locate(text, &folded, passage).or_else(|| locate(text, &folded, &unescape(passage)));
        if let Some(found) = found
            && !kept.contains(&found)
        {
            kept.push(found);
        }
    }
    kept.truncate(MAX_PASSAGES);
    kept
}

/// The characters that count when a passage is compared, each with the bytes it takes in the text. White space, the
/// kind of quote or dash, capitals and Markdown emphasis do not count.
fn fold(text: &str) -> Vec<(char, usize, usize)> {
    let mut folded: Vec<(char, usize, usize)> = Vec::new();
    for (at, c) in text.char_indices() {
        let c = match c {
            c if c.is_whitespace() => ' ',
            '*' | '_' | '`' | '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{feff}' | '\u{ad}' => continue,
            '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}' => '\'',
            '\u{201c}'..='\u{201f}' | '«' | '»' => '"',
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            c => c.to_lowercase().next().unwrap_or(c),
        };
        if c == ' ' && folded.last().is_none_or(|(last, ..)| *last == ' ') {
            continue;
        }
        let bytes = text[at..].chars().next().map_or(0, char::len_utf8);
        folded.push((c, at, at + bytes));
    }
    folded
}

fn locate(text: &str, folded: &[(char, usize, usize)], passage: &str) -> Option<String> {
    let wanted: Vec<char> = fold(passage.trim()).into_iter().map(|(c, ..)| c).collect();
    let wanted = if wanted.last() == Some(&' ') { &wanted[..wanted.len() - 1] } else { &wanted[..] };
    if wanted.len() < MIN_PASSAGE {
        return None;
    }
    let found = folded.windows(wanted.len()).find(|window| window.iter().map(|(c, ..)| c).eq(wanted))?;
    let exact = &text[found.first()?.1..found.last()?.2];
    let flat = one_line(exact);
    if flat.chars().count() <= MAX_PASSAGE {
        return Some(flat);
    }
    let cut: String = flat.chars().take(MAX_PASSAGE).collect();
    Some(format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(whole, _)| whole)))
}

/// Which shape the model answers a step in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoreAsk {
    Searches,
    Passages,
    Points,
    Summary,
}

/// One model call of a Chore: `instruction` as the system message, `input` as the user message. No tools are on offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChorePrompt {
    pub ask: ChoreAsk,
    pub instruction: String,
    pub input: String,
}

/// The model's answer, in the shape its [`ChoreAsk`] names. A point names the passages by the number the prompt gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChoreReply {
    Searches(Vec<String>),
    Passages(Vec<String>),
    Points(Vec<Point>),
    Summary(String),
}

/// The room of one model call, in tokens, and how to count it.
#[derive(Clone, Copy)]
pub struct Room<'a> {
    pub tokens: usize,
    pub counter: &'a dyn TokenCounter,
}

impl Room<'_> {
    fn left(&self, texts: &[&str]) -> usize {
        self.tokens.saturating_sub(texts.iter().map(|text| self.counter.count(text)).sum())
    }
}

fn asked(question: &str) -> String {
    format!("The question of the user:\n{question}")
}

pub fn searches_prompt(question: &str, steps: &[ChoreStep], room: Room<'_>) -> ChorePrompt {
    let earlier = searches(steps);
    let most = if earlier.is_empty() { MAX_SEARCHES } else { MAX_MORE_SEARCHES };
    let instruction = SEARCHES.trim_end().replace("{searches}", &most.to_string());
    let mut input = asked(question);
    if !earlier.is_empty() {
        input = format!("{input}\n\nEarlier searches:\n{}", earlier.join("\n"));
        let left = room.left(&[&instruction, &input]);
        let (listed, _) = numbered(steps, Room { tokens: left, ..room });
        input = match listed {
            Some(listed) => format!("{input}\n\nPassages found:\n{listed}"),
            None => format!("{input}\n\nNo passages were found."),
        };
    }
    ChorePrompt { ask: ChoreAsk::Searches, instruction, input }
}

/// The prompt to read one text, and whether the text was cut to fit.
pub fn read_prompt(question: &str, source: &Source, text: &str, room: Room<'_>) -> (ChorePrompt, bool) {
    let instruction = PASSAGES.trim_end().replace("{passages}", &MAX_PASSAGES.to_string());
    let input = asked(question);
    let kind = if source.is_note() { "note" } else { "mail" };
    let whole = wrap_connector_content(&source.place, kind, text);
    let left = room.left(&[&instruction, &input]);
    let fits =
        capped_with_note(&whole, left, room.counter, "[Cut here: the text is longer than you can read.]");
    let cut = fits != whole;
    (ChorePrompt { ask: ChoreAsk::Passages, instruction, input: format!("{input}\n\n{fits}") }, cut)
}

/// The prompt to write the points, and how many passages did not fit.
pub fn points_prompt(question: &str, steps: &[ChoreStep], room: Room<'_>) -> (ChorePrompt, usize) {
    let instruction = POINTS.trim_end().replace("{points}", &MAX_POINTS.to_string());
    let input = asked(question);
    let (listed, left_out) = numbered(steps, Room { tokens: room.left(&[&instruction, &input]), ..room });
    let input = format!("{input}\n\nThe passages:\n{}", listed.unwrap_or_default());
    (ChorePrompt { ask: ChoreAsk::Points, instruction, input }, left_out)
}

pub fn summary_prompt(question: &str, points: &[Point]) -> ChorePrompt {
    let points: Vec<String> = points.iter().map(|point| format!("- {}", point.text)).collect();
    ChorePrompt {
        ask: ChoreAsk::Summary,
        instruction: SUMMARY.trim_end().to_string(),
        input: format!(
            "{}\n\nThe points:\n{}",
            asked(question),
            wrap_connector_content("chore", "points", &points.join("\n"))
        ),
    }
}

/// The passages as marked data, numbered from 1, as many as fit, and how many did not. None when there is none.
fn numbered(steps: &[ChoreStep], room: Room<'_>) -> (Option<String>, usize) {
    let wrap = |lines: &[String]| wrap_connector_content("chore", "passages", &lines.join("\n"));
    let mut lines: Vec<String> = passages(steps)
        .iter()
        .enumerate()
        .filter(|(_, (_, passage))| !passage.is_empty())
        .map(|(at, (source, passage))| format!("{}. [{}] {passage}", at + 1, source.origin()))
        .collect();
    let all = lines.len();
    while !lines.is_empty() && room.counter.count(&wrap(&lines)) > room.tokens {
        lines.pop();
    }
    ((!lines.is_empty()).then(|| wrap(&lines)), all - lines.len())
}

/// The model's points that name a saved passage, with the passages as places in [`passages`]. A number that is no
/// passage is dropped, and so is a point without one that is.
pub fn checked_points(steps: &[ChoreStep], written: &[Point]) -> Vec<Point> {
    let saved = passages(steps);
    let mut points: Vec<Point> = written
        .iter()
        .filter_map(|point| {
            let mut named: Vec<usize> = Vec::new();
            for number in &point.passages {
                if let Some(at) = number.checked_sub(1)
                    && saved.get(at).is_some_and(|(_, passage)| !passage.is_empty())
                    && !named.contains(&at)
                {
                    named.push(at);
                }
            }
            named.truncate(MAX_PASSAGES);
            let text = self::written(&point.text);
            (!named.is_empty() && !text.is_empty()).then_some(Point { text, passages: named })
        })
        .collect();
    points.truncate(MAX_POINTS);
    points
}

/// Takes what a call returned out of the steps, after the user erased its Disclosure, with the points and the summary
/// written from it. `call` says whether a step made that call. A call that was still open is not tried again.
pub fn erase_call(steps: &mut [ChoreStep], call: impl Fn(&StepAction) -> bool) -> bool {
    let mut read = Vec::new();
    let mut erased = false;
    for step in steps.iter_mut().filter(|step| call(&step.action)) {
        erased = true;
        if step.state == StepState::Open {
            step.state = StepState::Failed;
        }
        match &mut step.action {
            StepAction::Search { phrase, .. } => phrase.clear(),
            StepAction::Read(source) => {
                read.push((source.place.clone(), source.id.clone()));
                *source = Source { place: source.place.clone(), ..Source::default() };
            }
            _ => {}
        }
        step.outcome.hits.clear();
        step.outcome.passages.iter_mut().for_each(String::clear);
    }
    // The searches found the same mail: without this the program would read it again.
    for step in steps.iter_mut() {
        step.outcome.hits.retain(|hit| !read.contains(&(hit.place.clone(), hit.id.clone())));
    }
    let readable = passages(steps).iter().any(|(_, passage)| !passage.is_empty());
    let kept = points(steps);
    let dropped = steps.iter().map(|step| step.outcome.points.len()).sum::<usize>() > kept.len();
    for step in steps.iter_mut() {
        let has_input = match step.action {
            StepAction::Points => {
                step.outcome.points.clone_from(&kept);
                readable
            }
            StepAction::Summary => {
                if dropped {
                    step.outcome.summary = None;
                }
                !kept.is_empty()
            }
            _ => continue,
        };
        if !has_input && step.state == StepState::Open {
            step.state = StepState::Done;
        }
    }
    erased
}

/// The places of the passages the answer quotes, which are stored with it.
pub fn quoted(steps: &[ChoreStep], state: ChoreState) -> Vec<usize> {
    let points = points(steps);
    if !points.is_empty() && state != ChoreState::Stopped {
        let mut named: Vec<usize> = points.iter().flat_map(|point| point.passages.clone()).collect();
        named.sort_unstable();
        named.dedup();
        return named;
    }
    // Without points the quotes stand alone, unless the model read them and found no answer in them.
    let judged = steps.iter().any(|s| s.action == StepAction::Points && s.state == StepState::Done);
    if judged && state != ChoreState::Stopped {
        return Vec::new();
    }
    let saved = passages(steps);
    (0..saved.len()).filter(|at| !saved[*at].1.is_empty()).take(MAX_QUOTES).collect()
}

/// The points whose passages were not erased since.
pub fn points(steps: &[ChoreStep]) -> Vec<Point> {
    let saved = passages(steps);
    let written = steps.iter().filter(|step| step.action == StepAction::Points);
    written
        .flat_map(|step| step.outcome.points.clone())
        .filter(|point| point.passages.iter().all(|at| saved.get(*at).is_some_and(|(_, p)| !p.is_empty())))
        .collect()
}

/// The answer as Markdown. The quotes, links and last lines come from the saved steps; the model wrote only the
/// summary and the text of the points. `name` gives the user's name for a mail account.
pub fn answer(
    chore: &Chore,
    steps: &[ChoreStep],
    state: ChoreState,
    name: &dyn Fn(&str) -> String,
) -> String {
    let saved = passages(steps);
    let quote = |at: &usize| {
        let (source, passage) = saved[*at];
        format!("\"{}\" {}", plain(passage), source.cited())
    };
    let shown = quoted(steps, state);
    let points = points(steps);
    let looked = places(chore, name);
    let mut parts = vec![format!("You asked: {}", plain(&chore.question))];
    if state != ChoreState::Stopped && !points.is_empty() {
        let summary = steps.iter().find_map(|step| step.outcome.summary.as_deref());
        parts.extend(summary.map(|summary| plain(&written(summary))));
        let lines: Vec<String> = points
            .iter()
            .map(|point| {
                let quotes: Vec<String> = point.passages.iter().map(quote).collect();
                format!("- {}: {}", plain(point.text.trim_end_matches(['.', ':'])), quotes.join("; "))
            })
            .collect();
        parts.push(lines.join("\n"));
    } else {
        let none = shown.is_empty();
        parts.push(match state {
            ChoreState::Stopped if none => "You stopped this before anything was found.".into(),
            ChoreState::Stopped => "You stopped this. These are the quotes found so far:".into(),
            ChoreState::Failed if none => format!("I could not look into this in {looked}."),
            ChoreState::Failed => "I could not write the answer. These are the quotes I found:".into(),
            _ => format!("I found nothing in {looked} that answers this."),
        });
        if !none {
            let mut lines: Vec<String> = shown.iter().map(|at| format!("- {}", quote(at))).collect();
            let more = saved.iter().filter(|(_, passage)| !passage.is_empty()).count() - shown.len();
            if more > 0 {
                lines.push(format!("- and {more} more"));
            }
            parts.push(lines.join("\n"));
        }
    }
    parts.push(closing(chore, steps, state, name).join(" "));
    parts.join("\n\n")
}

fn places(chore: &Chore, name: &dyn Fn(&str) -> String) -> String {
    let names: Vec<String> = chore
        .places()
        .iter()
        .map(|place| if place == NOTES { "the notes".into() } else { plain(&name(place)) })
        .collect();
    match names.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// What was searched, found, read and missed, counted from the saved steps.
fn closing(
    chore: &Chore,
    steps: &[ChoreStep],
    state: ChoreState,
    name: &dyn Fn(&str) -> String,
) -> Vec<String> {
    let list = |state: StepState| -> Vec<String> {
        reads(steps)
            .filter(|(step, _)| step.state == state)
            .map(|(_, source)| plain(&source.label()))
            .collect()
    };
    let count = |n: usize, one: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {one}es") };
    let mut lines = Vec::new();
    let phrases = searches(steps);
    if phrases.is_empty() {
        lines.push("Nothing was searched.".to_string());
    } else {
        let quoted: Vec<String> = phrases.iter().map(|phrase| format!("\"{}\"", plain(phrase))).collect();
        lines.push(format!(
            "Searched {} with {}: {}.",
            places(chore, name),
            count(phrases.len(), "search"),
            quoted.join(", ")
        ));
        let found: HashSet<_> =
            steps.iter().flat_map(|step| &step.outcome.hits).map(|hit| (&hit.place, &hit.id)).collect();
        lines.push(format!("Found {}, read {}.", found.len(), list(StepState::Done).len()));
        let over = found.len().saturating_sub(reads(steps).count());
        if over > 0 && state != ChoreState::Stopped {
            lines.push(format!("{over} were not read, because I read at most {MAX_READS}."));
        }
    }
    let failed = list(StepState::Failed);
    if !failed.is_empty() {
        lines.push(format!("Could not read {}: {}.", failed.len(), failed.join(", ")));
    }
    let missed: Vec<String> = steps
        .iter()
        .filter(|step| step.state == StepState::Failed)
        .filter_map(|step| match &step.action {
            StepAction::Search { place, phrase } if !phrase.is_empty() => {
                let place = if place == NOTES { "the notes".into() } else { plain(&name(place)) };
                Some(format!("{place} for \"{}\"", plain(phrase)))
            }
            _ => None,
        })
        .collect();
    if !missed.is_empty() {
        lines.push(format!("Could not search {}.", missed.join(", ")));
    }
    let cut: Vec<String> =
        reads(steps).filter(|(step, _)| step.outcome.cut).map(|(_, source)| plain(&source.label())).collect();
    if !cut.is_empty() {
        lines.push(format!("Too long, so I read only the first part: {}.", cut.join(", ")));
    }
    let left_out: usize = steps.iter().map(|step| step.outcome.left_out).sum();
    if left_out > 0 {
        lines.push(format!("{left_out} of the passages did not fit and are not used."));
    }
    if state == ChoreState::Limit {
        let left = list(StepState::Left);
        let named = if left.is_empty() { String::new() } else { format!(" Not read: {}.", left.join(", ")) };
        lines.push(format!("I stopped reading after {} minutes of work.{named}", MAX_WORK_MS / 60_000));
    }
    for (action, told) in [
        (StepAction::Choose, "I could not choose any searches."),
        (StepAction::LookAgain, "I could not look a second time for what was missing."),
        (StepAction::Summary, "I could not write a summary."),
    ] {
        if steps.iter().any(|step| step.action == action && step.state == StepState::Failed) {
            lines.push(told.into());
        }
    }
    lines
}

/// What the model wrote, on one line and without the escapes it may have copied from the marked data.
fn written(text: &str) -> String {
    one_line(&unescape(text))
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One line that Markdown shows as it is: text of a note, a mail or the model makes no link, image or emphasis.
fn plain(text: &str) -> String {
    let mut shown = String::new();
    for c in one_line(text).chars() {
        if "\\`*_[]<>~|&".contains(c) {
            shown.push('\\');
        }
        shown.push(c);
    }
    shown
}

/// The id as one part of an address, as encodeURIComponent writes it.
fn in_address(id: &str) -> String {
    id.bytes()
        .map(|b| match b {
            b'-' | b'_' | b'.' => char::from(b).to_string(),
            b if b.is_ascii_alphanumeric() => char::from(b).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}
