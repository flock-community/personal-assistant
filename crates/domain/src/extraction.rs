//! Extraction (ADR 0015): the turn after each reply in which the assistant writes Facts from the exchange.

use std::collections::HashSet;
use std::fmt::Write;

use crate::context::{Context, SessionState};
use crate::model::{Fact, FactId, Thread, UserMessage};

const INSTRUCTION: &str = include_str!("../prompts/extraction-instruction.md");

/// The Extraction turn: the reply's `conversation`, the `reply`, then `instruction` as the next user turn. Reusing
/// the reply's conversation lets the engine reuse the processed prompt. The instruction numbers `known_facts`.
#[derive(Clone, Debug, PartialEq)]
pub struct ExtractionPrompt {
    pub conversation: Context,
    pub reply: String,
    pub instruction: String,
    pub known_facts: Vec<Fact>,
}

/// The model's answer. Numbers index the Messages and the known Facts that the instruction listed, because a small
/// model copies a short number more reliably than a UUID.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtractionReply {
    pub thread: String,
    pub intent: String,
    pub statements: Vec<ExtractedStatement>,
    pub supersedes: Vec<usize>,
    pub corrects: Vec<Correction>,
    pub language: String,
    pub constraints: Vec<ExtractedConstraint>,
    pub retracted: Vec<usize>,
    pub decisions: Vec<String>,
    pub open_questions: Vec<String>,
    pub title: String,
}

/// `preference` marks how the user wants the assistant to work with them; `backstory` a lasting fact about the
/// user's life; `term` what a word means in the Thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtractedStatement {
    pub message: usize,
    pub text: String,
    /// The language of the Message this comes from, generated before the text it governs (ADR 0005).
    pub language: String,
    /// The name of the person the Statement is about, as the user wrote it, when that is not the user. Blank
    /// otherwise.
    pub about: String,
    /// The second name of a link: set only when the user says that `about` and this name are one person.
    pub same_as: String,
    pub preference: bool,
    pub term: bool,
    pub backstory: bool,
}

impl ExtractedStatement {
    pub fn new(message: usize, text: impl Into<String>) -> Self {
        Self { message, text: text.into(), ..Self::default() }
    }

    /// The Relation the Statement is about, by name, or None for a Statement about the user.
    pub fn relation_name(&self) -> Option<&str> {
        non_blank_str(&self.about)
    }

    /// The name of the second Relation, when the user said it is the same person as the first. A name linked to
    /// itself, ignoring case, links nothing.
    pub fn linked_name(&self) -> Option<&str> {
        let about = self.relation_name()?;
        non_blank_str(&self.same_as).filter(|other| other.to_lowercase() != about.to_lowercase())
    }
}

fn non_blank_str(text: &str) -> Option<&str> {
    let trimmed = text.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Correction {
    pub fact: usize,
    pub statement: String,
}

/// A new constraint, copied word for word from the Message its number names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractedConstraint {
    pub message: usize,
    pub text: String,
}

/// Which chunk of a long input an Extraction run reads (ADR 0015): `number` counts from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkPosition {
    pub number: usize,
    pub of: usize,
}

/// The writes an Extraction answer asks for, with every number resolved to a Message of the batch or a known Fact.
#[derive(Clone, Debug, PartialEq)]
pub struct ExtractionPlan {
    pub save: Vec<(UserMessage, ExtractedStatement)>,
    pub supersede: Vec<Fact>,
    pub correct: Vec<(Fact, String)>,
}

impl ExtractionReply {
    /// Drops numbers that name nothing and blank text. A Fact both corrected and superseded is only corrected: the
    /// model gave its right wording and no successor, and applying both would leave no current Fact.
    pub fn plan(&self, batch: &[UserMessage], known_facts: &[Fact]) -> ExtractionPlan {
        let mut corrected = HashSet::new();
        let correct: Vec<(Fact, String)> = self
            .corrects
            .iter()
            .filter(|correction| !correction.statement.trim().is_empty())
            .filter_map(|correction| {
                known_facts
                    .get(correction.fact)
                    .map(|fact| (fact.clone(), correction.statement.trim().to_string()))
            })
            .filter(|(fact, _)| corrected.insert(fact.id))
            .collect();
        let save = self
            .statements
            .iter()
            .filter(|statement| !statement.text.trim().is_empty())
            .filter_map(|statement| {
                batch.get(statement.message).map(|message| {
                    (
                        message.clone(),
                        ExtractedStatement { text: statement.text.trim().to_string(), ..statement.clone() },
                    )
                })
            })
            .collect();
        let mut superseded: HashSet<FactId> = HashSet::new();
        let supersede = self
            .supersedes
            .iter()
            .filter_map(|index| known_facts.get(*index))
            .filter(|fact| superseded.insert(fact.id) && !corrected.contains(&fact.id))
            .cloned()
            .collect();
        ExtractionPlan { save, supersede, correct }
    }

    /// The session state after this answer. Constraints are never rewritten: a new one is kept only when it occurs
    /// in its Message, and one leaves only when the answer names it as retracted. The removals of earlier chunks of
    /// the same input are `carried_removals`, so the reply after the input names them all. A blank intent or
    /// language keeps the previous one.
    pub fn next_session_state(
        &self,
        previous: &SessionState,
        batch: &[UserMessage],
        carried_removals: &[String],
    ) -> SessionState {
        let mut removed: Vec<String> = Vec::new();
        for constraint in self.retracted.iter().filter_map(|index| previous.constraints.get(*index)) {
            if !removed.contains(constraint) {
                removed.push(constraint.clone());
            }
        }
        let remaining: Vec<String> =
            previous.constraints.iter().filter(|constraint| !removed.contains(constraint)).cloned().collect();
        let mut added: Vec<String> = Vec::new();
        for constraint in self.constraints.iter().filter(|constraint| constraint.occurs_in(batch)) {
            let new = constraint.text.trim().to_string();
            let lower = new.to_lowercase();
            let known = remaining.iter().chain(&added).any(|existing| existing.to_lowercase() == lower);
            if !known {
                added.push(new);
            }
        }
        SessionState {
            intent: non_blank(&self.intent).or_else(|| previous.intent.clone()),
            language: non_blank(&self.language).or_else(|| previous.language.clone()),
            constraints: remaining.into_iter().chain(added).collect(),
            decisions: trimmed(&self.decisions),
            open_questions: trimmed(&self.open_questions),
            removed_constraints: carried_removals.iter().cloned().chain(removed).collect(),
        }
    }

    /// The Session's title: the first Extraction that gives one names the Session, and no later one renames it.
    pub fn next_title(&self, previous: Option<&str>) -> Option<String> {
        previous.map(str::to_string).or_else(|| non_blank(&self.title))
    }
}

impl ExtractedConstraint {
    /// Whether the constraint is non-blank and its text occurs in the Message of `batch` its number names. Case,
    /// spacing, a final stop and the form of an apostrophe do not count.
    pub fn occurs_in(&self, batch: &[UserMessage]) -> bool {
        let Some(message) = batch.get(self.message) else { return false };
        !self.text.trim().is_empty() && normalized(&message.text).contains(&normalized(&self.text))
    }
}

fn normalized(text: &str) -> String {
    let lowered = text.to_lowercase().replace(['\u{2018}', '\u{2019}', '\u{02BC}'], "'");
    let collapsed = lowered.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.trim_end_matches(['.', '!', '?']).to_string()
}

fn non_blank(text: &str) -> Option<String> {
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn trimmed(items: &[String]) -> Vec<String> {
    items.iter().map(|item| item.trim()).filter(|item| !item.is_empty()).map(str::to_string).collect()
}

/// What one Extraction turn reads beside the reply's conversation.
#[derive(Clone, Copy, Debug)]
pub struct ExtractionInput<'a> {
    pub batch: &'a [UserMessage],
    pub threads: &'a [Thread],
    pub active_thread: Option<&'a Thread>,
    pub known_facts: &'a [Fact],
    pub state: &'a SessionState,
    pub chunk: Option<ChunkPosition>,
}

pub fn extraction_prompt(
    conversation: Context,
    reply: &str,
    input: &ExtractionInput<'_>,
) -> ExtractionPrompt {
    let mut instruction = INSTRUCTION.trim_end().to_string();
    if let Some(chunk) = input.chunk {
        let _ = write!(
            instruction,
            "\n\nThe user sent one long input. Read only this part of it, part {} of {}.",
            chunk.number, chunk.of
        );
    }
    instruction.push_str("\n\nMessages:\n");
    for (index, message) in input.batch.iter().enumerate() {
        let _ = writeln!(instruction, "[{index}] {}", message.text);
    }
    instruction.push_str("\nExisting threads:\n");
    numbered_or_none(&mut instruction, input.threads.iter().map(|t| format!("- {}", t.name)));
    let _ = writeln!(
        instruction,
        "\nActive thread: {}",
        input.active_thread.map_or("(none)", |t| t.name.as_str())
    );
    instruction.push_str("\nKnown facts:\n");
    numbered_or_none(
        &mut instruction,
        input.known_facts.iter().enumerate().map(|(index, fact)| format!("[{index}] {}", fact.statement)),
    );
    instruction.push_str("\nCurrent constraints:\n");
    numbered_or_none(
        &mut instruction,
        input
            .state
            .constraints
            .iter()
            .enumerate()
            .map(|(index, constraint)| format!("[{index}] {constraint}")),
    );
    instruction.push_str("\nCurrent decisions:\n");
    numbered_or_none(&mut instruction, input.state.decisions.iter().map(|decision| format!("- {decision}")));
    instruction.push_str("\nCurrent open questions:\n");
    numbered_or_none(
        &mut instruction,
        input.state.open_questions.iter().map(|question| format!("- {question}")),
    );

    ExtractionPrompt {
        conversation,
        reply: reply.to_string(),
        instruction: instruction.trim_end().to_string(),
        known_facts: input.known_facts.to_vec(),
    }
}

fn numbered_or_none(text: &mut String, lines: impl Iterator<Item = String>) {
    let mut any = false;
    for line in lines {
        any = true;
        text.push_str(&line);
        text.push('\n');
    }
    if !any {
        text.push_str("(none)\n");
    }
}
