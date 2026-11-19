use std::collections::HashMap;
use std::fmt;

use super::{TokenCounter, split};
use crate::attachment::{Media, media_tokens};
use crate::format::day;
use crate::model::{ConnectorExchange, Fact, Message, MessageId, Thread, ThreadId, UserMessage};

const PREFERENCES: &str = "The user's preferences, one per line (date · provenance · statement):";
const BACKSTORY: &str = "What the user has told you about their life, one per line (date · provenance · statement). Let it shape your replies; do not recite it:";
const RECALLED: &str = "Facts the user stated earlier, one per line (date · provenance · statement):";

/// Context Assembly budgets in tokens. Parts 1 to 4 and 6 have fixed caps; part 5 gets what the window has left.
/// `calendar` caps the calendar block in the first current Message (ADR 0023), 0 when no calendar is configured.
/// `vault` caps the block of recently changed notes after it (ADR 0037), 0 when no Vault is in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub window: usize,
    pub reply: usize,
    pub framing: usize,
    pub preferences: usize,
    pub backstory: usize,
    pub thread: usize,
    pub recalled: usize,
    pub session_state: usize,
    pub min_turns: usize,
    pub drop_block: usize,
    pub part5_floor: usize,
    pub chunk: usize,
    /// The most tokens of a Connector result that is stored with the Session (ADR 0021).
    pub connector_result: usize,
    pub calendar: usize,
    pub vault: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BudgetError {
    NoRoomForCurrentMessage,
    ChunkOverPart7Limit { chunk: usize, part7_limit: i64 },
    DropBlockZero,
}

impl fmt::Display for BudgetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BudgetError::NoRoomForCurrentMessage => {
                f.write_str("the context window leaves no room for the current Message")
            }
            BudgetError::ChunkOverPart7Limit { chunk, part7_limit } => {
                write!(f, "a chunk of {chunk} tokens does not fit part 7's limit of {part7_limit}")
            }
            BudgetError::DropBlockZero => f.write_str("drop-block must be at least 1"),
        }
    }
}

impl std::error::Error for BudgetError {}

impl Budget {
    /// The budget, when its window leaves room for part 7 and a chunk fits that room.
    pub fn checked(self) -> Result<Self, BudgetError> {
        if self.part7_limit() <= 0 {
            return Err(BudgetError::NoRoomForCurrentMessage);
        }
        if self.chunk as i64 > self.part7_limit() {
            return Err(BudgetError::ChunkOverPart7Limit {
                chunk: self.chunk,
                part7_limit: self.part7_limit(),
            });
        }
        if self.drop_block == 0 {
            return Err(BudgetError::DropBlockZero);
        }
        Ok(self)
    }

    fn fixed(&self) -> i64 {
        (self.reply
            + self.framing
            + self.preferences
            + self.backstory
            + self.thread
            + self.recalled
            + self.session_state
            + self.calendar
            + self.vault) as i64
    }

    pub fn part7_limit(&self) -> i64 {
        self.window as i64 - self.fixed() - self.part5_floor as i64
    }

    fn part5(&self, part7: i64) -> i64 {
        self.window as i64 - self.fixed() - part7
    }
}

/// Part 3 (ADR 0015): the Thread of the Session's last Extraction and its `lexicon`, and the `others` that hold
/// recalled Facts, best match first, each with its Thread summary when Consolidation wrote one. Under the cap the
/// others give way first, then the summary of the current Thread, then the Lexicon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MatchingThreads {
    pub current: Option<Thread>,
    pub lexicon: Vec<Fact>,
    pub others: Vec<Thread>,
    pub summaries: HashMap<ThreadId, String>,
}

/// Part 6. `removed_constraints` are the constraints the user retracted in the batch the last Extraction read; the
/// next reply names each removal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionState {
    pub intent: Option<String>,
    pub language: Option<String>,
    pub constraints: Vec<String>,
    pub decisions: Vec<String>,
    pub open_questions: Vec<String>,
    pub removed_constraints: Vec<String>,
}

/// `system` is parts 1 and 2. Chat templates accept a system message only before the first turn. `media` holds the
/// bytes of the images and videos the user Messages carry; Context Assembly leaves it empty and the reply service
/// fills it before the model call (ADR 0044).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Context {
    pub system: String,
    pub messages: Vec<Message>,
    pub media: Media,
}

/// Everything one turn's Context Assembly reads.
#[derive(Clone, Copy, Debug)]
pub struct Turn<'a> {
    pub framing: &'a str,
    pub preferences: &'a [Fact],
    pub backstory: &'a [Fact],
    pub threads: &'a MatchingThreads,
    pub recalled: &'a [Fact],
    pub history: &'a [Message],
    pub session_state: Option<&'a SessionState>,
    pub current: &'a [UserMessage],
    /// The time line at the start of the first current Message (ADR 0018).
    pub time: Option<&'a str>,
    /// The calendar block after the time line (ADR 0023).
    pub calendar: Option<&'a str>,
    /// The notes the user changed most recently, after the calendar block (ADR 0037).
    pub vault: Option<&'a str>,
    /// For Onboarding only: the Statements extracted from the Session's Messages, for the Read-back.
    pub read_back: &'a [String],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FramingOverCap {
    pub cap: usize,
}

impl fmt::Display for FramingOverCap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "System Framing is over its cap of {} tokens", self.cap)
    }
}

impl std::error::Error for FramingOverCap {}

/// How many items each cap leaves out. For logging only: a count and a part name, never the Fact or line a cap
/// drops (threat model requirement 1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CapCuts {
    pub preferences: usize,
    pub backstory: usize,
    pub thread: usize,
    pub recalled: usize,
    pub session_state: usize,
}

impl CapCuts {
    pub fn any(&self) -> bool {
        self.preferences + self.backstory + self.thread + self.recalled + self.session_state > 0
    }
}

/// Context Assembly as a pure function of its inputs (ADR 0012): the same inputs always give the same Context.
pub struct ContextAssembler<'t> {
    budget: Budget,
    tokens: &'t dyn TokenCounter,
}

impl<'t> ContextAssembler<'t> {
    pub fn new(budget: Budget, tokens: &'t dyn TokenCounter) -> Self {
        Self { budget, tokens }
    }

    pub fn assemble(&self, turn: &Turn<'_>) -> Result<Context, FramingOverCap> {
        let budget = &self.budget;
        if self.count(turn.framing) > budget.framing {
            return Err(FramingOverCap { cap: budget.framing });
        }

        let system = [
            Some(turn.framing.to_string()),
            self.section(PREFERENCES, &records(turn.preferences), budget.preferences),
            self.section(BACKSTORY, &records(turn.backstory), budget.backstory),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n\n");

        let part5 = self.verbatim_turns(turn.history, turn.session_state, turn.current, turn.read_back);
        let (_, part7) = self.split_current(turn.current);
        let matching_threads = self.render_threads(turn.threads, budget.thread as i64);
        let recalled = self.section(RECALLED, &records(turn.recalled), budget.recalled);
        let state = turn.session_state.and_then(|state| self.render_state(state, turn.read_back));

        // The time line, the calendar block, the recent notes, parts 3 and 4, and part 6 lead the first current Message,
        // after the cached prefix (ADR 0018, ADR 0023, ADR 0037, ADR 0012 amendment).
        let mut part7 = part7.into_iter();
        let mut messages = part5;
        if let Some(mut first) = part7.next() {
            first.text = [
                turn.time.map(str::to_string),
                turn.calendar.map(str::to_string),
                turn.vault.map(str::to_string),
                matching_threads,
                recalled,
                state,
                Some(first.text),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n\n");
            messages.push(Message::User(first));
        }
        messages.extend(part7.map(Message::User));
        Ok(Context { system, messages, media: Media::new() })
    }

    /// Part 5: the turns of `history`, and the chunks of a long `current` input that part 7 has no room for. Recall
    /// searches these before assembly (ADR 0015). Part 6 over its cap takes the excess from part 5, because its
    /// constraints and Read-back Statements are never left out.
    pub fn verbatim_turns(
        &self,
        history: &[Message],
        session_state: Option<&SessionState>,
        current: &[UserMessage],
        read_back: &[String],
    ) -> Vec<Message> {
        let (earlier, part7) = self.split_current(current);
        let part6_excess = session_state
            .and_then(|state| self.render_state(state, read_back))
            .map_or(0, |text| self.count(&text) as i64 - self.budget.session_state as i64);
        let part7_size = part7.iter().map(|m| self.user_size(m) as i64).sum();
        self.part5(history, earlier, self.budget.part5(part7_size) - part6_excess.max(0))
    }

    /// The Facts part 2 renders: the Preferences and the Backstory, each newest first, until the first that does not
    /// fit its cap. Recall leaves out only these, so a Fact the cap leaves out can still be recalled (ADR 0019).
    pub fn shown_in_part2(&self, preferences: &[Fact], backstory: &[Fact]) -> Vec<Fact> {
        let shown_preferences =
            self.fitting(PREFERENCES, &records(preferences), self.budget.preferences as i64);
        let shown_backstory = self.fitting(BACKSTORY, &records(backstory), self.budget.backstory as i64);
        preferences[..shown_preferences].iter().chain(&backstory[..shown_backstory]).cloned().collect()
    }

    /// What each Extraction run reads (ADR 0015): the whole `current` input, or one chunk per run when it is over
    /// part 7's limit.
    pub fn extraction_inputs(&self, current: &[UserMessage]) -> Vec<Vec<UserMessage>> {
        if self.is_long(current) {
            self.chunks(current).into_iter().map(|chunk| vec![chunk]).collect()
        } else {
            vec![current.to_vec()]
        }
    }

    pub fn cap_cuts(&self, turn: &Turn<'_>) -> CapCuts {
        let budget = &self.budget;
        let line_count = |text: Option<String>| text.map_or(0, |text| text.split('\n').count());
        let session_state = turn.session_state.map_or(0, |state| {
            let header = state_header(state, turn.read_back);
            let items = state_items(state);
            items.len() - self.fitting(&header, &items, budget.session_state as i64)
        });
        CapCuts {
            preferences: turn.preferences.len()
                - self.fitting(PREFERENCES, &records(turn.preferences), budget.preferences as i64),
            backstory: turn.backstory.len()
                - self.fitting(BACKSTORY, &records(turn.backstory), budget.backstory as i64),
            // The Thread block shares one cap across several kinds of line (ADR 0015); lines are the unit, not Facts.
            thread: line_count(self.render_threads(turn.threads, i64::MAX))
                - line_count(self.render_threads(turn.threads, budget.thread as i64)),
            recalled: turn.recalled.len()
                - self.fitting(RECALLED, &records(turn.recalled), budget.recalled as i64),
            session_state,
        }
    }

    fn count(&self, text: &str) -> usize {
        self.tokens.count(text)
    }

    /// A Message's text and the images and videos it sends (ADR 0044).
    fn user_size(&self, message: &UserMessage) -> usize {
        self.count(&message.text) + media_tokens(message)
    }

    fn size(&self, message: &Message) -> usize {
        match message {
            Message::User(m) => self.user_size(m),
            other => self.count(other.text()),
        }
    }

    fn is_long(&self, current: &[UserMessage]) -> bool {
        current.iter().map(|m| self.user_size(m) as i64).sum::<i64>() > self.budget.part7_limit()
    }

    /// Each chunk keeps the id and time of the Message it comes from; its last chunk keeps its images and videos.
    fn chunks(&self, current: &[UserMessage]) -> Vec<UserMessage> {
        current
            .iter()
            .flat_map(|message| {
                let pieces = split(&message.text, self.budget.chunk, self.tokens);
                let last = pieces.len().saturating_sub(1);
                pieces.into_iter().enumerate().map(move |(index, text)| UserMessage {
                    text,
                    attachments: if index == last { message.attachments.clone() } else { Vec::new() },
                    ..message.clone()
                })
            })
            .collect()
    }

    /// An input over part 7's limit becomes chunks; the last chunks that fit are part 7, the earlier go to part 5.
    fn split_current(&self, current: &[UserMessage]) -> (Vec<UserMessage>, Vec<UserMessage>) {
        if !self.is_long(current) {
            return (Vec::new(), current.to_vec());
        }
        let mut chunks = self.chunks(current);
        let mut size = 0;
        let fitting = chunks
            .iter()
            .rev()
            .take_while(|chunk| {
                size += self.user_size(chunk) as i64;
                size <= self.budget.part7_limit()
            })
            .count();
        let part7 = chunks.split_off(chunks.len() - fitting);
        (chunks, part7)
    }

    /// Beside a long input, the turns before it keep the part 5 floor; the earlier chunks that fit the rest follow.
    fn part5(&self, history: &[Message], earlier: Vec<UserMessage>, limit: i64) -> Vec<Message> {
        if earlier.is_empty() {
            return self.turn_window(history, limit);
        }
        let mut turns = self.turn_window(history, limit.min(self.budget.part5_floor as i64));
        let mut room = limit - turns.iter().map(|m| self.size(m) as i64).sum::<i64>();
        let kept = earlier
            .iter()
            .rev()
            .take_while(|chunk| {
                room -= self.user_size(chunk) as i64;
                room >= 0
            })
            .count();
        turns.extend(earlier[earlier.len() - kept..].iter().cloned().map(Message::User));
        turns
    }

    /// Part 5 starts at a multiple of drop-block, so its start, and the cached prefix, moves only in blocks.
    fn turn_window(&self, candidates: &[Message], limit: i64) -> Vec<Message> {
        let sizes: Vec<i64> = candidates.iter().map(|m| self.size(m) as i64).collect();
        let fits = |start: usize| sizes[start..].iter().sum::<i64>() <= limit;
        let mut start = (0..=candidates.len())
            .step_by(self.budget.drop_block.max(1))
            .find(|start| fits(*start))
            .unwrap_or(candidates.len());
        while candidates.len() - start < self.budget.min_turns && start > 0 && fits(start - 1) {
            start -= 1;
        }
        // An exchange stays with its reply: the window neither starts on an exchange nor between one and its reply.
        // The start of the Session splits nothing; a mail attached with Discuss in chat is there (ADR 0044).
        let splits_exchange = |index: usize| {
            index > 0
                && index < candidates.len()
                && (matches!(candidates[index], Message::Exchange(_))
                    || matches!(candidates[index - 1], Message::Exchange(_)))
        };
        while splits_exchange(start) {
            start += 1;
        }
        // Skipping forward can leave fewer than min-turns: start at the nearest earlier place that keeps them and fits.
        if candidates.len() - start < self.budget.min_turns
            && let Some(earlier) = (0..start).rev().find(|index| {
                !splits_exchange(*index) && fits(*index) && candidates.len() - index >= self.budget.min_turns
            })
        {
            start = earlier;
        }
        candidates[start..].to_vec()
    }

    /// The blocks share the cap: their lines are kept in order until the first line that does not fit. A block
    /// without lines is left out.
    fn render_threads(&self, threads: &MatchingThreads, cap: i64) -> Option<String> {
        // A summary is a line of its own under the Thread's name, so a summary over the cap leaves the name.
        let entry = |thread: &Thread| {
            let mut lines = vec![format!("- {}", thread.name)];
            if let Some(summary) = threads.summaries.get(&thread.id) {
                lines.push(format!("  {}", summary.replace('\n', "\n  ")));
            }
            lines
        };
        let mut blocks: Vec<(String, Vec<String>)> = Vec::new();
        if let Some(current) = &threads.current {
            blocks.push(("The thread of this conversation:".into(), vec![format!("- {}", current.name)]));
            blocks.push((
                format!("Lexicon of {}, one term per line (date · provenance · statement):", current.name),
                records(&threads.lexicon),
            ));
            blocks.push((
                format!("Summary of {}:", current.name),
                threads.summaries.get(&current.id).cloned().into_iter().collect(),
            ));
        }
        let others_header = if threads.current.is_none() {
            "Threads that match this conversation:"
        } else {
            "Other threads that match this conversation:"
        };
        blocks.push((others_header.into(), threads.others.iter().flat_map(entry).collect()));

        let mut text = String::new();
        for (header, lines) in blocks {
            for (index, line) in lines.iter().enumerate() {
                let next = if index > 0 {
                    format!("{text}\n{line}")
                } else if text.is_empty() {
                    format!("{header}\n{line}")
                } else {
                    format!("{text}\n\n{header}\n{line}")
                };
                if self.count(&next) as i64 > cap {
                    return (!text.is_empty()).then_some(text);
                }
                text = next;
            }
        }
        (!text.is_empty()).then_some(text)
    }

    /// Intent, language, constraints and the Read-back Statements are always rendered, also past the cap: a
    /// constraint is never left out, and a Statement left out of the Read-back cannot be corrected. Decisions, then
    /// open questions, fill what the cap leaves, in order.
    fn render_state(&self, state: &SessionState, read_back: &[String]) -> Option<String> {
        let kept = state_kept(state, read_back);
        let header = state_header(state, read_back);
        self.section(&header, &state_items(state), self.budget.session_state)
            .or_else(|| (!kept.is_empty()).then_some(header))
    }

    /// The header and the lines that fit under `cap`, in order; None when no line fits.
    fn section(&self, header: &str, lines: &[String], cap: usize) -> Option<String> {
        let fit = self.fitting(header, lines, cap as i64);
        (fit > 0).then(|| {
            std::iter::once(header)
                .chain(lines[..fit].iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join("\n")
        })
    }

    /// How many of the `lines`, in order, fit under `cap` below the `header`.
    fn fitting(&self, header: &str, lines: &[String], cap: i64) -> usize {
        let mut text = header.to_string();
        for (index, line) in lines.iter().enumerate() {
            text.push('\n');
            text.push_str(line);
            if self.count(&text) as i64 > cap {
                return index;
            }
        }
        lines.len()
    }
}

/// The messages with the Connector exchanges of each reply put in front of it (ADR 0021).
pub fn with_connector_exchanges(
    messages: &[Message],
    exchanges: &HashMap<MessageId, Vec<ConnectorExchange>>,
) -> Vec<Message> {
    messages
        .iter()
        .flat_map(|message| {
            exchanges
                .get(&message.id())
                .into_iter()
                .flatten()
                .cloned()
                .map(Message::Exchange)
                .chain(std::iter::once(message.clone()))
        })
        .collect()
}

/// True when the Context holds the text of a Connector result: ADR 0020 asks again before an Outward Act while it
/// does.
pub fn contains_connector_content(context: &Context) -> bool {
    context.messages.iter().any(|m| m.as_exchange().is_some_and(|e| e.exchange.connector_content))
}

/// True when the Context holds a Connector result that is not the result of one of `tools`: what keeps the task tools
/// stopped while a listing of Linked Tasks does not (ADR 0048).
pub fn contains_connector_content_besides(context: &Context, tools: &[&str]) -> bool {
    context.messages.iter().any(|m| {
        m.as_exchange()
            .is_some_and(|e| e.exchange.connector_content && !tools.contains(&e.exchange.call.name.as_str()))
    })
}

/// A Fact as a dated record with its provenance, the form every list part uses.
pub fn record(fact: &Fact) -> String {
    format!("{} · {} · {}", day(fact.valid_from), fact.provenance.name(), fact.statement)
}

fn records(facts: &[Fact]) -> Vec<String> {
    facts.iter().map(record).collect()
}

fn list(header: &str, items: &[String]) -> Vec<String> {
    if items.is_empty() {
        return Vec::new();
    }
    std::iter::once(header.to_string()).chain(items.iter().map(|item| format!("- {item}"))).collect()
}

/// The lines of session state that never cut at the cap: intent, language, constraints and the Read-back Statements.
fn state_kept(state: &SessionState, read_back: &[String]) -> Vec<String> {
    let mut kept = Vec::new();
    kept.extend(state.intent.as_ref().map(|intent| format!("Intent: {intent}")));
    kept.extend(state.language.as_ref().map(|language| format!("Language: {language}")));
    kept.extend(list("Constraints:", &state.constraints));
    kept.extend(list(
        "Constraints the user took back. Name each one in your reply, so the user can correct it:",
        &state.removed_constraints,
    ));
    kept.extend(list("Statements you recorded in this session:", read_back));
    kept
}

fn state_header(state: &SessionState, read_back: &[String]) -> String {
    std::iter::once("Session state:".to_string())
        .chain(state_kept(state, read_back))
        .collect::<Vec<_>>()
        .join("\n")
}

fn state_items(state: &SessionState) -> Vec<String> {
    let mut items = list("Decisions:", &state.decisions);
    items.extend(list("Open questions:", &state.open_questions));
    items
}
