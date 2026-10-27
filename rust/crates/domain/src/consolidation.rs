//! Consolidation prompts: the text that asks the model for a Thread summary.

use std::fmt::Write;

use crate::format::day;
use crate::model::{Fact, Thread};

pub const INSTRUCTION_START: &str = "Write the summary of one thread";

const INSTRUCTION_REST: &str = r#": a strand of the user's life that you track. You read it later, beside the user's next messages, to recall where the thread stands.
- Use only what the facts below say. Add nothing, and leave nothing out that changes where the thread stands.
- A statement in the first person is the user speaking; write "the user" for it. Name anyone else as the facts name them.
- A fact marked inferred is something you worked out, not something the user said. Keep it marked as your inference.
- Keep dates that matter. Write in the language of the facts. Never translate a term.
- Plain prose, no heading, no list, at most 120 words."#;

/// One model call that writes a Thread summary: `instruction` as the system message, `facts` as the user message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadSummaryPrompt {
    pub instruction: String,
    pub facts: String,
}

pub fn thread_summary_prompt(thread: &Thread, facts: &[Fact]) -> ThreadSummaryPrompt {
    let mut text =
        format!("Thread: {}\n\nFacts, one per line (date · provenance · statement):\n", thread.name);
    for fact in facts {
        let _ = writeln!(text, "{} · {} · {}", day(fact.valid_from), fact.provenance.name(), fact.statement);
    }
    ThreadSummaryPrompt {
        instruction: format!("{INSTRUCTION_START}{INSTRUCTION_REST}"),
        facts: text.trim_end().to_string(),
    }
}
