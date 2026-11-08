use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::model::{Fact, FactId, RelationId};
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

    /// ADR 0001: destroys the Facts and every Thread summary made from them, then writes those summaries again from
    /// the Facts that remain. Every Notebook page that cites one of the Facts is written again from its other
    /// sources, or deleted, before it returns (ADR 0025).
    async fn erase_all(&self, ids: &[FactId]) -> Result<Vec<FactId>, StoreError> {
        let facts = &self.ports.facts;
        let (erased, threads) = self.erase_facts(
            || {
                let mut seen = HashSet::new();
                let mut erased = Vec::new();
                for &id in ids {
                    if seen.insert(id) && facts.find_by_id(id)?.is_some() {
                        erased.push(id);
                    }
                }
                Ok(erased)
            },
            None,
        )?;
        tracing::debug!(facts = erased.len(), summaries = threads, "erased");
        if !erased.is_empty() {
            self.consolidation.write_pending_summaries().await;
            self.notebook.update().await;
        }
        Ok(erased)
    }

    /// ADR 0007: Erase applied to a Relation leaves no reference to it. It destroys the Facts about it, the link
    /// Facts that name it and the Relation in one transaction, as `erase_all` does for Facts.
    async fn erase_subject(&self, id: RelationId) -> Result<Option<Vec<FactId>>, StoreError> {
        let ports = &self.ports;
        if ports.relations.find(id)?.is_none() {
            return Ok(None);
        }
        let (erased, threads) = self.erase_facts(
            || Ok(ports.facts.find_by_relations(&[id])?.into_iter().map(|f| f.id).collect()),
            Some(id),
        )?;
        tracing::debug!(relation = %id, facts = erased.len(), summaries = threads, "erased subject");
        self.consolidation.write_pending_summaries().await;
        self.notebook.update().await;
        Ok(Some(erased))
    }
}

impl EraseService {
    /// ADR 0001: destroys the Facts `select` names, every Thread summary made from them and, when given, the
    /// Relation, in one transaction, and marks those summaries to be written again from the Facts that remain. A
    /// summary is never edited to take one Fact out. Every Notebook page that cites a Fact is released, so it is
    /// written again from its other sources, or deleted (ADR 0025). Returns the Facts and how many summaries it
    /// erased.
    fn erase_facts(
        &self,
        select: impl FnOnce() -> Result<Vec<FactId>, StoreError>,
        relation: Option<RelationId>,
    ) -> Result<(Vec<FactId>, usize), StoreError> {
        let ports = &self.ports;
        in_transaction(ports.transactions.as_ref(), || {
            let ids = select()?;
            let mut threads = Vec::new();
            for &id in &ids {
                threads.extend(ports.summaries.erase_made_from(id)?);
            }
            threads.sort_unstable();
            threads.dedup();
            ports.summaries.mark_pending(&threads)?;
            ports.pages.release(&ids)?;
            for &id in &ids {
                ports.facts.erase(id)?;
            }
            if let Some(relation) = relation {
                ports.relations.erase(relation)?;
            }
            Ok((ids, threads.len()))
        })
    }
}
