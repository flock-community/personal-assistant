use async_trait::async_trait;
use pa_domain::model::FactId;

use super::{ConsolidationService, Ports};
use crate::port::inbound::{Consolidation, Erase};
use crate::port::outbound::{StoreError, in_transaction};

pub struct EraseService {
    ports: Ports,
    consolidation: ConsolidationService,
}

impl EraseService {
    pub fn new(ports: Ports, consolidation: ConsolidationService) -> Self {
        Self { ports, consolidation }
    }
}

#[async_trait]
impl Erase for EraseService {
    /// ADR 0001: destroys the Fact and every Thread summary made from it in one transaction, then writes those
    /// summaries again from the Facts that remain. A summary is never edited to take one Fact out.
    async fn erase(&self, id: FactId) -> Result<(), StoreError> {
        let ports = &self.ports;
        let threads = in_transaction(ports.transactions.as_ref(), || {
            let threads = ports.summaries.erase_made_from(id)?;
            ports.summaries.mark_pending(&threads)?;
            ports.facts.erase(id)?;
            Ok(threads)
        })?;
        tracing::debug!(fact = %id, summaries = threads.len(), "erased");
        self.consolidation.write_pending_summaries().await;
        Ok(())
    }
}
