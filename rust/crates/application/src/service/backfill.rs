use super::{Ports, kind};

const BATCH_SIZE: usize = 32;

/// ADR 0017, Backfill: at start, embeds each current Fact that has no embedding: Facts written while the embedding
/// model did not answer. Stops at the first failure; the next start continues.
pub struct EmbeddingBackfill {
    ports: Ports,
}

impl EmbeddingBackfill {
    pub fn new(ports: Ports) -> Self {
        Self { ports }
    }

    /// Returns how many Facts it embedded.
    pub async fn embed_missing(&self) -> usize {
        let mut embedded = 0;
        loop {
            let batch = match self.ports.facts.find_current_without_embedding(BATCH_SIZE) {
                Ok(batch) if !batch.is_empty() => batch,
                Ok(_) => break,
                Err(e) => {
                    tracing::warn!(error = kind(&e), "reading the Facts without an embedding failed");
                    break;
                }
            };
            let statements: Vec<String> = batch.iter().map(|fact| fact.statement.clone()).collect();
            let embeddings = match self.ports.model.embed_statements(&statements).await {
                Ok(embeddings) => embeddings,
                Err(e) => {
                    tracing::warn!(
                        facts = batch.len(),
                        error = kind(&e),
                        "embedding at start failed; the next start tries again"
                    );
                    break;
                }
            };
            for (fact, embedding) in batch.iter().zip(&embeddings) {
                if let Err(e) = self.ports.facts.set_embedding(fact.id, embedding) {
                    tracing::warn!(error = kind(&e), "storing an embedding failed");
                    return embedded;
                }
            }
            embedded += batch.len();
        }
        tracing::debug!(facts = embedded, "backfilled embeddings");
        embedded
    }
}
