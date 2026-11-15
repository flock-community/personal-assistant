use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use pa_domain::consolidation::thread_summary_prompt;
use pa_domain::model::{ModelPart, Session, ThreadId, ThreadSummary};
use tokio::sync::Mutex;

use super::{Ports, kind};
use crate::port::inbound::Consolidation;
use crate::port::outbound::{StoreError, in_transaction};

/// The newest current Facts of a Thread that one summary is written from, so the prompt fits the window.
const FACTS_PER_SUMMARY: usize = 100;

/// Writes Thread summaries. Summaries are written one at a time, so a write that read the Facts earlier never saves
/// over a newer one.
#[derive(Clone)]
pub struct ConsolidationService {
    inner: Arc<Inner>,
}

struct Inner {
    ports: Ports,
    writer: Mutex<()>,
}

impl ConsolidationService {
    pub fn new(ports: Ports) -> Self {
        Self { inner: Arc::new(Inner { ports, writer: Mutex::new(()) }) }
    }

    /// Waits for a summary write under way and keeps the next one from starting while the guard lives, so Erase
    /// Everything leaves no summary written from what it destroyed (ADR 0041).
    pub async fn hold(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.inner.writer.lock().await
    }

    /// Queues the write of every pending summary and returns at once.
    pub fn write_pending_in_background(&self) {
        let inner = self.inner.clone();
        tokio::spawn(async move { inner.write_all_pending().await });
    }
}

#[async_trait]
impl Consolidation for ConsolidationService {
    async fn consolidate(&self, session: &Session) -> Result<(), StoreError> {
        let ports = &self.inner.ports;
        let message_ids: Vec<_> = session.messages.iter().map(|m| m.id()).collect();
        let mut thread_ids: Vec<ThreadId> = Vec::new();
        for id in ports
            .facts
            .find_by_messages(&message_ids)?
            .into_iter()
            .filter_map(|f| f.thread_id)
            .chain(session.thread_id)
        {
            if !thread_ids.contains(&id) {
                thread_ids.push(id);
            }
        }
        ports.summaries.mark_pending(&thread_ids)?;
        tracing::debug!(session = %session.id, threads = thread_ids.len(), "consolidation pending");
        self.write_pending_in_background();
        Ok(())
    }

    async fn write_pending_summaries(&self) {
        self.inner.write_all_pending().await;
    }
}

impl Inner {
    async fn write_all_pending(&self) {
        let _writing = self.writer.lock().await;
        match self.ports.summaries.pending() {
            Ok(pending) => {
                for thread_id in pending {
                    self.write_summary(thread_id).await;
                }
            }
            Err(e) => tracing::warn!(error = kind(&e), "reading the pending Thread summaries failed"),
        }
    }

    /// Writes the summary of the Thread from its current Facts, without its Terms: part 3 shows the Lexicon beside
    /// it. A Thread with no such Facts has no summary. A summary the model does not write stays pending.
    async fn write_summary(&self, thread_id: ThreadId) {
        let started = Instant::now();
        if let Err(failure) = self.try_write_summary(thread_id).await {
            tracing::warn!(
                thread = %thread_id,
                took_ms = started.elapsed().as_millis() as u64,
                error = failure,
                "Thread summary failed; it is written again at the next start"
            );
        }
    }

    async fn try_write_summary(&self, thread_id: ThreadId) -> Result<(), String> {
        let ports = &self.ports;
        let current: Vec<_> = ports
            .facts
            .find_current_by_thread(thread_id, FACTS_PER_SUMMARY)
            .map_err(|e| kind(&e))?
            .into_iter()
            .filter(|fact| fact.part != Some(ModelPart::Term))
            .collect();
        if current.is_empty() {
            in_transaction(ports.transactions.as_ref(), || {
                ports.summaries.erase(thread_id)?;
                ports.summaries.consolidated(thread_id)
            })
            .map_err(|e| kind(&e))?;
            tracing::debug!(thread = %thread_id, "thread summary erased, no Facts left");
            return Ok(());
        }
        let thread = ports
            .threads
            .find(thread_id)
            .map_err(|e| kind(&e))?
            .ok_or_else(|| "no Thread for a pending consolidation".to_string())?;
        let text =
            ports.model.summarize(&thread_summary_prompt(&thread, &current)).await.map_err(|e| kind(&e))?;
        let summary = ThreadSummary {
            thread_id,
            text: text.trim().to_string(),
            made_from: current.iter().map(|f| f.id).collect(),
        };
        in_transaction(ports.transactions.as_ref(), || {
            ports.summaries.save(&summary)?;
            ports.summaries.consolidated(thread_id)
        })
        .map_err(|e| kind(&e))?;
        tracing::debug!(thread = %thread_id, facts = current.len(), "thread summary written");
        Ok(())
    }
}
