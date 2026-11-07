use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::model::{Fact, FactId};
use pa_domain::recall::fuse;

use super::{ConsolidationService, NotebookService, Ports, kind};
use crate::port::inbound::{Consolidation, Erase, Notebook};
use crate::port::outbound::{StoreError, in_transaction};
use crate::settings::RecallSettings;

pub struct EraseService {
    ports: Ports,
    consolidation: ConsolidationService,
    notebook: Arc<NotebookService>,
    recall: RecallSettings,
}

impl EraseService {
    pub fn new(
        ports: Ports,
        consolidation: ConsolidationService,
        notebook: Arc<NotebookService>,
        recall: RecallSettings,
    ) -> Self {
        Self { ports, consolidation, notebook, recall }
    }
}

#[async_trait]
impl Erase for EraseService {
    /// ADR 0013: Recall's own search, keyword and vector merged (ADR 0017), over the user's words and over every
    /// Fact the store holds. The confirmation shows only what this returns, so it reaches further than Recall:
    /// superseded Facts and keyword matches of any score.
    async fn find(&self, request: &str) -> Result<Vec<Fact>, StoreError> {
        let RecallSettings { limit, max_distance, .. } = self.recall;
        let mut rankings = vec![self.ports.facts.search_history_by_keyword(request, limit)?];
        if !request.trim().is_empty() {
            match self.ports.model.embed_query(request).await {
                Ok(embedding) => rankings.push(self.ports.facts.search_history_by_embedding(
                    &embedding,
                    limit,
                    max_distance,
                )?),
                Err(e) => tracing::warn!(
                    error = kind(&e),
                    "embedding the erase request failed; the find step uses the keyword search only"
                ),
            }
        }
        let ranked_ids: Vec<Vec<FactId>> =
            rankings.iter().map(|r| r.iter().map(|f| f.id).collect()).collect();
        let by_id: HashMap<FactId, Fact> = rankings.into_iter().flatten().map(|f| (f.id, f)).collect();
        let found: Vec<Fact> =
            fuse(&ranked_ids, limit).into_iter().filter_map(|id| by_id.get(&id).cloned()).collect();
        tracing::debug!(found = found.len(), "found Facts to erase");
        Ok(found)
    }

    /// ADR 0001: destroys the Facts and every Thread summary made from them in one transaction, then writes those
    /// summaries again from the Facts that remain. A summary is never edited to take one Fact out. Every Notebook
    /// page that cites one of the Facts is written again from its other sources, or deleted, before it returns
    /// (ADR 0025).
    async fn erase_all(&self, ids: &[FactId]) -> Result<Vec<FactId>, StoreError> {
        let ports = &self.ports;
        let (erased, threads) = in_transaction(ports.transactions.as_ref(), || {
            let mut seen = HashSet::new();
            let mut erased = Vec::new();
            for &id in ids {
                if seen.insert(id) && ports.facts.find_by_id(id)?.is_some() {
                    erased.push(id);
                }
            }
            let mut threads = Vec::new();
            for &id in &erased {
                threads.extend(ports.summaries.erase_made_from(id)?);
            }
            threads.sort_unstable();
            threads.dedup();
            ports.summaries.mark_pending(&threads)?;
            ports.pages.release(&erased)?;
            for &id in &erased {
                ports.facts.erase(id)?;
            }
            Ok((erased, threads))
        })?;
        tracing::debug!(facts = erased.len(), summaries = threads.len(), "erased");
        if !erased.is_empty() {
            self.consolidation.write_pending_summaries().await;
            self.notebook.update().await;
        }
        Ok(erased)
    }
}
