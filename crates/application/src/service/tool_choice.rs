use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use pa_domain::connector::ModelTool;
use pa_domain::model::Message;

use super::kind;
use crate::port::outbound::{ModelError, ModelGateway};

/// The most tools of added Connectors one turn offers the model: a small model chooses badly among many.
pub const MAX_ADDED_TOOLS: usize = 8;

/// The most characters their definitions take together, about 1,500 tokens. Context Assembly keeps no room for tools, so
/// they have to fit in what its parts leave unused.
pub const MAX_ADDED_CHARS: usize = 5_000;

/// How many of the user's last Messages say what the turn is about: "yes, do that" alone names no tool.
const MESSAGES_READ: usize = 3;

/// How many characters of each of them are read, so the query fits the window of the embedding model.
const MESSAGE_CHARS: usize = 1_000;

/// How many tool texts go to the embedding model at once, so one request stays short.
const BATCH: usize = 16;

/// Chooses which tools of the Connectors the user added a turn offers (ADR 0094): all while they are few and short, else
/// the ones whose name and description are closest to what the user wrote last.
pub struct ToolChoice {
    model: Arc<dyn ModelGateway>,
    /// The embedding of each tool text, for the tools of the last turn.
    embedded: Mutex<HashMap<String, Vec<f32>>>,
}

impl ToolChoice {
    pub fn new(model: Arc<dyn ModelGateway>) -> Self {
        Self { model, embedded: Mutex::default() }
    }

    /// The chosen tools in the order given, so the same choice gives the model the same prompt. Without the embedding
    /// model it is the first ones.
    pub async fn choose(&self, tools: Vec<ModelTool>, messages: &[Message]) -> Vec<ModelTool> {
        let mut ranked: Vec<usize> = (0..tools.len()).collect();
        if tools.len() > MAX_ADDED_TOOLS || tools.iter().map(chars).sum::<usize>() > MAX_ADDED_CHARS {
            match self.distances(&tools, messages).await {
                Ok(distances) => ranked.sort_by(|a, b| distances[*a].total_cmp(&distances[*b])),
                Err(e) => {
                    tracing::warn!(
                        error = kind(&e),
                        "ranking the added tools failed; the first ones are offered"
                    );
                }
            }
        }
        let (mut chosen, mut used) = (Vec::new(), 0);
        for index in ranked {
            let size = chars(&tools[index]);
            if chosen.len() < MAX_ADDED_TOOLS && used + size <= MAX_ADDED_CHARS {
                chosen.push(index);
                used += size;
            }
        }
        chosen.sort_unstable();
        chosen.into_iter().map(|index| tools[index].clone()).collect()
    }

    async fn distances(&self, tools: &[ModelTool], messages: &[Message]) -> Result<Vec<f32>, ModelError> {
        let mut said: Vec<String> = messages
            .iter()
            .rev()
            .filter_map(Message::as_user)
            .take(MESSAGES_READ)
            .map(|message| message.text.chars().take(MESSAGE_CHARS).collect())
            .collect();
        said.reverse();
        let query = self.model.embed_query(&said.join("\n")).await?;

        let texts: Vec<String> =
            tools.iter().map(|tool| format!("{}: {}", tool.name, tool.description)).collect();
        let mut known = self.embedded.lock().expect("the lock is not poisoned").clone();
        known.retain(|text, _| texts.contains(text));
        let new: Vec<String> = texts.iter().filter(|text| !known.contains_key(*text)).cloned().collect();
        for batch in new.chunks(BATCH) {
            let vectors = self.model.embed_statements(batch).await?;
            if vectors.len() != batch.len() {
                return Err(ModelError::Failed("an embedding is missing".into()));
            }
            known.extend(batch.iter().cloned().zip(vectors));
            // Kept after each batch, so a turn after a failure goes on from there.
            *self.embedded.lock().expect("the lock is not poisoned") = known.clone();
        }
        Ok(texts.iter().map(|text| cosine_distance(&known[text], &query)).collect())
    }
}

fn chars(tool: &ModelTool) -> usize {
    tool.name.len() + tool.description.chars().count() + tool.parameters_schema.chars().count()
}

fn cosine_distance(a: &[f32], b: &[f32]) -> f32 {
    let dot = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(x, y)| x * y).sum::<f32>();
    let norms = (dot(a, a) * dot(b, b)).sqrt();
    if norms == 0.0 { 1.0 } else { 1.0 - dot(a, b) / norms }
}
