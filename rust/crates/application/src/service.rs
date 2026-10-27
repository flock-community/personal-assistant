mod backfill;
mod consolidation;
mod erase;
mod reply;
mod sessions;

pub use backfill::EmbeddingBackfill;
pub use consolidation::ConsolidationService;
pub use erase::EraseService;
pub use reply::ReplyService;
pub use sessions::SessionService;

use std::sync::Arc;

use crate::port::outbound::{
    Clock, FactStore, ModelGateway, ReplyStreams, SessionRepository, SessionStateStore, ThreadStore,
    ThreadSummaryStore, Transactions,
};

/// The outbound ports the services share, as the composition root wires them.
#[derive(Clone)]
pub struct Ports {
    pub sessions: Arc<dyn SessionRepository>,
    pub session_states: Arc<dyn SessionStateStore>,
    pub facts: Arc<dyn FactStore>,
    pub threads: Arc<dyn ThreadStore>,
    pub summaries: Arc<dyn ThreadSummaryStore>,
    pub transactions: Arc<dyn Transactions>,
    pub model: Arc<dyn ModelGateway>,
    pub streams: Arc<dyn ReplyStreams>,
    pub clock: Arc<dyn Clock>,
}

/// Only the type of a failure: its text can carry model output or stored text (threat model, logging requirement 1).
pub(crate) fn kind<E>(_: &E) -> &'static str {
    std::any::type_name::<E>()
}
