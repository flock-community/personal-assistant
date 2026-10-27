//! Context Assembly (ADR 0012): what the assistant knows at a turn, and how it is worded.

mod assembler;
mod chunking;
mod framing;

pub use assembler::*;
pub use chunking::split;
pub use framing::*;

/// Counts the tokens of a text. Context Assembly works in tokens; the adapter decides how they are counted.
pub trait TokenCounter: Send + Sync {
    fn count(&self, text: &str) -> usize;
}

impl<F: Fn(&str) -> usize + Send + Sync> TokenCounter for F {
    fn count(&self, text: &str) -> usize {
        self(text)
    }
}
