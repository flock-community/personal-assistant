//! PER-66: how much of each reply prompt an engine with a prefix cache could reuse from the turn before, without a
//! model. Runs the Sessions of sparring-cases.json through the real Recall, Context Assembly and Extraction, with a
//! stub model: the reply is a fixed text, and Extraction stores each user Message as one asserted Statement on one
//! Thread. Recall uses the keyword search only, because the stub has no embeddings.
//!
//! For each turn after the first it compares the prompt, rendered in the ChatML template, with the previous prompt
//! followed by its reply, and reports the prompt tokens, the tokens of the common prefix, and the part of the prompt
//! where the first difference falls. "5, previous batch" is the first Message of the previous batch: in its own turn
//! it led with the time line and parts 3, 4 and 6, which part 5 of the next turn leaves out. Token counts are the
//! backend's estimate.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::{Arc, LazyLock};

use async_trait::async_trait;
use chrono::{Duration, Utc};
use pa_application::port::outbound::{ModelError, ModelGateway, ModelSwitch, ServedModels, StreamedReply};
use pa_application::settings::Settings;
use pa_domain::consolidation::ThreadSummaryPrompt;
use pa_domain::context::{Context, TokenCounter};
use pa_domain::extraction::{ExtractedStatement, ExtractionPrompt, ExtractionReply};
use pa_domain::mail::{MailPrompt, VerdictReply};
use pa_domain::model::{Message, MessageId, Mode, SessionId};
use pa_domain::notebook::PagePrompt;
use pa_domain::round::{BriefReply, RoundPrompt};
use regex::Regex;

use crate::harness::{Backend, RecordingModel, Variant, batch, tokens};
use crate::history;
use crate::sparring::{SparringCase, cases};

/// Where a turn's prompt first differs from the previous prompt and reply. The system text is parts 1 and 2; parts
/// 3, 4 and 6 lead the first current Message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Break {
    Part1,
    Part2,
    Part5,
    PreviousBatch,
    Current,
}

impl Break {
    pub fn label(self) -> &'static str {
        match self {
            Break::Part1 => "1",
            Break::Part2 => "2",
            Break::Part5 => "5",
            Break::PreviousBatch => "5, previous batch",
            Break::Current => "current Message",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnReuse {
    pub prompt_tokens: usize,
    pub reused_tokens: usize,
    pub breaks_at: Option<Break>,
}

const SYSTEM: &str = "<|im_start|>system\n";
const END: &str = "<|im_end|>\n";
const PART_2_HEADERS: [&str; 2] =
    ["The user's preferences, one per line", "What the user has told you about their life, one per line"];
const THREAD: &str = "house move";
const INTENT: &str = "Think through the plan.";
const SUMMARY: &str = "The user is planning a move and weighs the city, the budget and the date.";

/// About 170 tokens, the length of a short sparring reply.
pub const REPLY: &str = "That gives us something to work with. Before we go further, tell me which of these you would give up first if the numbers do not add up, and why that one. I ask because the choice you make under pressure says more about what matters to you than the list you wrote when nothing was at stake. If you cannot pick, that is an answer too, and we can look at what makes the choice hard. What would make you regret this in a year?";

fn render_message(message: &Message) -> String {
    let role = if message.as_user().is_some() { "user" } else { "assistant" };
    format!("<|im_start|>{role}\n{}{END}", message.text())
}

pub fn render(context: &Context) -> String {
    format!("{SYSTEM}{}{END}", context.system)
        + &context.messages.iter().map(render_message).collect::<String>()
}

fn current_batch(context: &Context) -> Vec<MessageId> {
    context.messages.iter().rev().take_while(|m| m.as_user().is_some()).map(Message::id).collect()
}

/// The part of `prompt` that holds its character `offset` in the rendered text.
fn break_at(offset: usize, previous: &Context, prompt: &Context) -> Break {
    if offset < SYSTEM.len() + prompt.system.len() {
        let in_system = offset.saturating_sub(SYSTEM.len());
        let part2 = PART_2_HEADERS.iter().filter_map(|h| prompt.system.find(&format!("\n\n{h}"))).min();
        return if part2.is_some_and(|start| start <= in_system) { Break::Part2 } else { Break::Part1 };
    }
    let previous_batch = current_batch(previous);
    let current = current_batch(prompt);
    let mut end = SYSTEM.len() + prompt.system.len() + END.len();
    for message in &prompt.messages {
        end += render_message(message).len();
        if offset < end {
            let id = message.id();
            return if current.contains(&id) {
                Break::Current
            } else if previous_batch.contains(&id) {
                Break::PreviousBatch
            } else {
                Break::Part5
            };
        }
    }
    Break::Current
}

fn common_prefix(a: &str, b: &str) -> usize {
    a.char_indices().zip(b.chars()).find(|((_, x), y)| x != y).map_or(a.len().min(b.len()), |((i, _), _)| i)
}

/// What the prompt could reuse of the previous prompt followed by the fixed reply.
pub fn reuse(previous: Option<&Context>, prompt: &Context, tokens: &dyn TokenCounter) -> TurnReuse {
    let text = render(prompt);
    let Some(previous) = previous else {
        return TurnReuse { prompt_tokens: tokens.count(&text), reused_tokens: 0, breaks_at: None };
    };
    let before = render(previous) + &format!("<|im_start|>assistant\n{REPLY}{END}");
    let common = common_prefix(&text, &before);
    TurnReuse {
        prompt_tokens: tokens.count(&text),
        reused_tokens: tokens.count(&text[..common]),
        breaks_at: Some(break_at(common, previous, prompt)),
    }
}

/// Replies with the fixed text; Extraction stores each user Message as one Statement on one Thread.
pub struct StubModel;

static NUMBERED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[(\d+)] (.*)$").expect("a valid pattern"));

#[async_trait]
impl ModelGateway for StubModel {
    async fn stream_reply(
        &self,
        _: &Context,
        on_delta: &(dyn for<'p> Fn(&'p str) + Send + Sync),
    ) -> Result<StreamedReply, ModelError> {
        on_delta(REPLY);
        Ok(StreamedReply {
            text: REPLY.into(),
            prompt_tokens: None,
            completion_tokens: None,
            decode_rate: None,
        })
    }

    async fn extract(&self, prompt: &ExtractionPrompt) -> Result<ExtractionReply, ModelError> {
        let messages = prompt.instruction.split("\nMessages:\n").nth(1).unwrap_or("");
        let messages = messages.split("\n\nExisting threads:").next().unwrap_or("");
        let statements = messages
            .lines()
            .filter_map(|line| NUMBERED.captures(line))
            .filter_map(|m| Some(ExtractedStatement::new(m[1].parse().ok()?, &m[2])))
            .collect();
        Ok(ExtractionReply {
            thread: THREAD.into(),
            intent: INTENT.into(),
            statements,
            language: "English".into(),
            ..ExtractionReply::default()
        })
    }

    async fn summarize(&self, _: &ThreadSummaryPrompt) -> Result<String, ModelError> {
        Ok(SUMMARY.into())
    }

    async fn write_page(&self, _: &PagePrompt) -> Result<String, ModelError> {
        Err(ModelError::Failed("no Notebook".into()))
    }

    async fn summarize_mail(&self, _: &MailPrompt) -> Result<String, ModelError> {
        Err(ModelError::Failed("no mail assist".into()))
    }

    async fn check_mail(&self, _: &MailPrompt) -> Result<VerdictReply, ModelError> {
        Err(ModelError::Failed("no mail assist".into()))
    }

    async fn draft_mail_reply(&self, _: &MailPrompt) -> Result<String, ModelError> {
        Err(ModelError::Failed("no mail assist".into()))
    }

    async fn summarize_round(&self, _: &RoundPrompt) -> Result<BriefReply, ModelError> {
        Err(ModelError::Failed("no rounds".into()))
    }

    async fn models(&self) -> Result<ServedModels, ModelError> {
        Err(ModelError::Failed("no model server".into()))
    }

    async fn switch_model(&self, _: &str) -> Result<ModelSwitch, ModelError> {
        Err(ModelError::Failed("no model server".into()))
    }

    async fn embed_statements(&self, _: &[String]) -> Result<Vec<Vec<f32>>, ModelError> {
        Err(ModelError::Failed("no embedding model".into()))
    }

    async fn embed_query(&self, _: &str) -> Result<Vec<f32>, ModelError> {
        Err(ModelError::Failed("no embedding model".into()))
    }
}

async fn converse(
    backend: &Backend,
    opened: chrono::DateTime<Utc>,
    batches: &[Vec<String>],
) -> anyhow::Result<(SessionId, Vec<TurnReuse>)> {
    let id = backend.open_session(opened)?;
    let mut prompts: Vec<Context> = Vec::new();
    for (turn, texts) in batches.iter().enumerate() {
        backend.send(&id, batch(opened + Duration::minutes(2 * turn as i64), texts, Mode::Sparring)).await?;
        prompts.extend(backend.model.last_context());
    }
    let tokens = tokens();
    let reuses = prompts
        .iter()
        .enumerate()
        .map(|(index, prompt)| reuse(index.checked_sub(1).map(|i| &prompts[i]), prompt, tokens.as_ref()))
        .collect();
    Ok((id, reuses))
}

/// The prefix reuse of each turn of the earlier and the later Session of the case, on an empty store.
pub async fn run_case(
    case: &SparringCase,
    variant: Variant,
    settings: &Settings,
) -> anyhow::Result<(Vec<TurnReuse>, Vec<TurnReuse>)> {
    let backend = Backend::new(
        Arc::new(RecordingModel::new(Arc::new(StubModel))),
        variant.applied_to(settings.clone()),
    )?;
    let later = Utc::now() - Duration::minutes(2 * case.turns.len() as i64 + 10);
    let earlier = later - Duration::days(case.gap_days);
    let (first, earlier_turns) = converse(&backend, earlier, &case.earlier).await?;
    backend.close(&first).await?;
    let said: Vec<Vec<String>> = case.turns.iter().map(|t| t.say.clone()).collect();
    let (_, later_turns) = converse(&backend, later, &said).await?;
    Ok((earlier_turns, later_turns))
}

fn percent(part: usize, whole: usize) -> String {
    if whole == 0 { "-".into() } else { format!("{:.0}%", 100.0 * part as f64 / whole as f64) }
}

fn session(out: &mut String, title: &str, turns: &[TurnReuse]) {
    let compared = turns.get(1..).unwrap_or_default();
    let prompt: usize = compared.iter().map(|t| t.prompt_tokens).sum();
    let reused: usize = compared.iter().map(|t| t.reused_tokens).sum();
    let _ = write!(
        out,
        "\n## {title}\n\n{} turns after the first. Prompt tokens processed again: {} of {prompt} ({}).\n\n| Breaks at | Turns |\n|---|---|\n",
        compared.len(),
        prompt - reused,
        percent(prompt - reused, prompt)
    );
    let mut counts: BTreeMap<Option<Break>, usize> = BTreeMap::new();
    for turn in compared {
        *counts.entry(turn.breaks_at).or_default() += 1;
    }
    for (part, count) in counts {
        let _ = writeln!(out, "| {} | {count} |", part.map_or("-", Break::label));
    }
    out.push_str(
        "\n| Turn | Prompt tokens | Reused | Processed again | Breaks at |\n|---|---|---|---|---|\n",
    );
    for (index, turn) in turns.iter().enumerate() {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} |",
            index + 1,
            turn.prompt_tokens,
            turn.reused_tokens,
            turn.prompt_tokens - turn.reused_tokens,
            turn.breaks_at.map_or("-", Break::label)
        );
    }
}

pub async fn run(settings: Settings, variants: &[Variant]) -> anyhow::Result<String> {
    let mut out = String::from("# Prefix reuse\n\n");
    out.push_str("Reply prompts of synthetic Sessions (sparring-cases.json), stub model, keyword Recall only. Tokens are the backend's estimate. A turn reuses the common prefix of its prompt with the previous prompt and reply, in the ChatML template.\n");
    for variant in variants {
        for case in cases() {
            let (earlier, later) = run_case(&case, *variant, &settings).await?;
            session(&mut out, &format!("{} · {} · earlier Session", variant.key(), case.name), &earlier);
            session(&mut out, &format!("{} · {} · later Session", variant.key(), case.name), &later);
        }
    }
    history::report("prefix-reuse.md", &out)?;
    Ok(out)
}
