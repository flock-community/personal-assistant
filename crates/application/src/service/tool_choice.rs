use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use pa_domain::connector::ModelTool;
use pa_domain::model::Message;

use super::kind;
use crate::port::outbound::{ModelError, ModelGateway};

/// The most tools of added Connectors one turn offers the model. Each costs context, and a small model chooses badly
/// among many.
pub const MAX_ADDED_TOOLS: usize = 8;

/// How many of the user's last Messages say what the turn is about: "yes, do that" alone names no tool.
const MESSAGES_READ: usize = 3;

/// Chooses which tools of the Connectors the user added a turn offers (ADR 0094): all while they are few, else the ones
/// whose name and description are closest to what the user wrote last.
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
    pub async fn choose(&self, mut tools: Vec<ModelTool>, messages: &[Message]) -> Vec<ModelTool> {
        if tools.len() <= MAX_ADDED_TOOLS {
            return tools;
        }
        match self.distances(&tools, messages).await {
            Ok(distances) => {
                let mut ranked: Vec<usize> = (0..tools.len()).collect();
                ranked.sort_by(|a, b| distances[*a].total_cmp(&distances[*b]));
                ranked.truncate(MAX_ADDED_TOOLS);
                let mut index = 0..;
                tools.retain(|_| index.next().is_some_and(|i| ranked.contains(&i)));
            }
            Err(e) => {
                tracing::warn!(
                    error = kind(&e),
                    "ranking the added tools failed; the first ones are offered"
                );
                tools.truncate(MAX_ADDED_TOOLS);
            }
        }
        tools
    }

    async fn distances(&self, tools: &[ModelTool], messages: &[Message]) -> Result<Vec<f32>, ModelError> {
        let mut said: Vec<&str> = messages
            .iter()
            .rev()
            .filter_map(Message::as_user)
            .take(MESSAGES_READ)
            .map(|message| message.text.as_str())
            .collect();
        said.reverse();
        let query = self.model.embed_query(&said.join("\n")).await?;

        let texts: Vec<String> =
            tools.iter().map(|tool| format!("{}: {}", tool.name, tool.description)).collect();
        let mut known = self.embedded.lock().expect("the lock is not poisoned").clone();
        known.retain(|text, _| texts.contains(text));
        let new: Vec<String> = texts.iter().filter(|text| !known.contains_key(*text)).cloned().collect();
        if !new.is_empty() {
            let vectors = self.model.embed_statements(&new).await?;
            if vectors.len() != new.len() {
                return Err(ModelError::Failed("an embedding is missing".into()));
            }
            known.extend(new.into_iter().zip(vectors));
        }
        let distances = texts.iter().map(|text| cosine_distance(&known[text], &query)).collect();
        *self.embedded.lock().expect("the lock is not poisoned") = known;
        Ok(distances)
    }
}

fn cosine_distance(a: &[f32], b: &[f32]) -> f32 {
    let dot = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(x, y)| x * y).sum::<f32>();
    let norms = (dot(a, a) * dot(b, b)).sqrt();
    if norms == 0.0 { 1.0 } else { 1.0 - dot(a, b) / norms }
}
