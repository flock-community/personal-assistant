use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::model::{Fact, FactId, RelationId};
use pa_domain::recall::fuse;

use super::{
    ConsolidationService, Delegator, MailInboxRunService, NotebookService, Ports, ReplyService, RoundService,
    Syncs, VaultService, kind,
};
use crate::port::inbound::{
    Consolidation, ERASE_EVERYTHING_CONFIRMATION, Erase, EverythingErasure, Notebook, SubjectErasure,
};
use crate::port::outbound::{ErasedVaultNotes, StoreError, in_transaction};
use crate::settings::{LiveSettings, RecallSettings};

pub struct EraseService {
    ports: Ports,
    consolidation: ConsolidationService,
    notebook: Arc<NotebookService>,
    replies: Arc<ReplyService>,
    rounds: Arc<RoundService>,
    sync: Arc<Syncs>,
    vault: Arc<VaultService>,
    mail_inbox_runs: Arc<MailInboxRunService>,
    delegator: Arc<Delegator>,
    settings: LiveSettings,
}

impl EraseService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        ports: Ports,
        consolidation: ConsolidationService,
        notebook: Arc<NotebookService>,
        replies: Arc<ReplyService>,
        rounds: Arc<RoundService>,
        sync: Arc<Syncs>,
        vault: Arc<VaultService>,
        mail_inbox_runs: Arc<MailInboxRunService>,
        delegator: Arc<Delegator>,
        settings: LiveSettings,
    ) -> Self {
        Self {
            ports,
            consolidation,
            notebook,
            replies,
            rounds,
            sync,
            vault,
            mail_inbox_runs,
            delegator,
            settings,
        }
    }
}

#[async_trait]
impl Erase for EraseService {
    /// ADR 0013: Recall's own search, keyword and vector merged (ADR 0017), over the user's words and over every
    /// Fact the store holds. The confirmation shows only what this returns, so it reaches further than Recall:
    /// superseded Facts and keyword matches of any score.
    async fn find(&self, request: &str) -> Result<Vec<Fact>, StoreError> {
        let RecallSettings { limit, max_distance, .. } = self.settings.get().recall;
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
        // A Mail Inbox Run in hand ends first, and one that has read a page does not store its summary after this
        // erase cleared the others (ADR 0079). Kept until the Notebook is written again.
        let _inbox_run = self.mail_inbox_runs.hold().await;
        let (erased, threads) = in_transaction(self.ports.transactions.as_ref(), || {
            let mut seen = HashSet::new();
            let mut erased = Vec::new();
            for &id in ids {
                if seen.insert(id) && facts.find_by_id(id)?.is_some() {
                    erased.push(id);
                }
            }
            let threads = self.destroy(&erased, None)?;
            Ok((erased, threads))
        })?;
        tracing::debug!(facts = erased.len(), summaries = threads, "erased");
        if !erased.is_empty() {
            self.consolidation.write_pending_summaries().await;
            self.notebook.update().await;
        }
        Ok(erased)
    }

    /// ADR 0007: Erase applied to a Relation leaves no reference to it. It destroys the Facts about it, the link
    /// Facts that name it and the Relation in one transaction, as `erase_all` does for Facts. ADR 0033: only when
    /// the confirmation listed every one of those Facts.
    async fn erase_subject(&self, id: RelationId, shown: &[FactId]) -> Result<SubjectErasure, StoreError> {
        let ports = &self.ports;
        let _inbox_run = self.mail_inbox_runs.hold().await;
        let outcome = in_transaction(ports.transactions.as_ref(), || {
            if ports.relations.find(id)?.is_none() {
                return Ok((SubjectErasure::Unknown, 0));
            }
            let held: Vec<FactId> = ports.facts.find_by_relations(&[id])?.into_iter().map(|f| f.id).collect();
            if held.iter().any(|fact| !shown.contains(fact)) {
                return Ok((SubjectErasure::Changed, 0));
            }
            let threads = self.destroy(&held, Some(id))?;
            Ok((SubjectErasure::Erased(held), threads))
        })?;
        match &outcome {
            (SubjectErasure::Erased(erased), threads) => {
                tracing::debug!(relation = %id, facts = erased.len(), summaries = threads, "erased subject");
                self.consolidation.write_pending_summaries().await;
                self.notebook.update().await;
            }
            (SubjectErasure::Changed, _) => {
                tracing::debug!(relation = %id, "the relation changed since it was shown")
            }
            (SubjectErasure::Unknown, _) => {}
        }
        Ok(outcome.0)
    }

    /// ADR 0041: the store and the Notebook folder are emptied while nothing else writes to them. The reply queues
    /// are held before the summary and Notebook writers, because queued work may wait on those but never the other way
    /// round. A Round waits on none of them, and is held before the replies so a turn can still make it yield. The
    /// Sync is held first: it waits on none of the others and takes no other hold, so a Sync that read before the
    /// erase writes nothing after it.
    async fn erase_everything(
        &self,
        confirmation: &str,
        vault_notes: bool,
    ) -> Result<EverythingErasure, StoreError> {
        if confirmation != ERASE_EVERYTHING_CONFIRMATION {
            return Ok(EverythingErasure::NotConfirmed);
        }
        // An agent is stopped and its work goes to its branch in the user's folder, which an erase does not touch.
        let _agents = self.delegator.hold().await?;
        let _sync = self.sync.hold().await;
        // A Mail Inbox Run ends after the mail in hand and no other starts; it waits on none of the later holds.
        let _inbox_run = self.mail_inbox_runs.hold().await;
        // The Round next: it yields only to a turn that starts, and none can start once the replies are held.
        let _round = self.rounds.hold().await;
        let _replies = self.replies.hold().await;
        let _summaries = self.consolidation.hold().await;
        // Before the store: the Disclosures are the only record of which Vault notes the assistant wrote, and a note
        // deleted before a failed erase is simply gone when the user erases again.
        let vault_notes = if vault_notes {
            self.vault.erase_written(&self.ports.disclosures.all()?)
        } else {
            ErasedVaultNotes::default()
        };
        let (data, notebook_files) =
            self.notebook.erase_all_pages(|| self.ports.personal_data.erase_personal_data()).await?;
        self.replies.forget_pages();
        // Counts only: what was erased is not named, not even by id.
        tracing::info!(
            sessions = data.sessions,
            messages = data.messages,
            facts = data.facts,
            relations = data.relations,
            disclosures = data.disclosures,
            notebook_files,
            vault_notes = vault_notes.erased,
            vault_notes_kept = vault_notes.kept,
            "erased everything"
        );
        Ok(EverythingErasure::Erased { data, notebook_files, vault_notes })
    }
}

impl EraseService {
    /// ADR 0001: destroys the Facts, every Thread summary made from them and, when given, the Relation, and marks
    /// those summaries to be written again from the Facts that remain. A summary is never edited to take one Fact
    /// out. Every Notebook page that cites a Fact is released, so it is written again from its other sources, or
    /// deleted (ADR 0025). Runs inside the caller's transaction and returns how many summaries it erased.
    // Suppress must call `clear_summaries` too when it is built (ADR 0079).
    fn destroy(&self, ids: &[FactId], relation: Option<RelationId>) -> Result<usize, StoreError> {
        let ports = &self.ports;
        let mut threads = Vec::new();
        for &id in ids {
            threads.extend(ports.summaries.erase_made_from(id)?);
        }
        threads.sort_unstable();
        threads.dedup();
        ports.summaries.mark_pending(&threads)?;
        ports.pages.release(ids)?;
        // A run summary may hold text of a page written from these Facts (ADR 0079).
        ports.mail_inbox_runs.clear_summaries()?;
        for &id in ids {
            ports.facts.erase(id)?;
        }
        if let Some(relation) = relation {
            ports.relations.erase(relation)?;
        }
        Ok(threads.len())
    }
}
