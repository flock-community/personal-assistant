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

/// A failure as a log line may show it. The ports' errors carry an operation, a status or a cause by contract, never
/// model output or stored text (threat model, logging requirement 1).
pub(crate) fn kind(error: &impl std::fmt::Display) -> String {
    error.to_string()
}

/// The services wired over one set of ports.
pub struct Services {
    pub replies: Arc<ReplyService>,
    pub sessions: Arc<SessionService>,
    pub consolidation: ConsolidationService,
    pub erase: Arc<EraseService>,
    pub backfill: EmbeddingBackfill,
}

impl Services {
    pub fn new(
        ports: Ports,
        settings: crate::settings::Settings,
        tokens: Arc<dyn pa_domain::context::TokenCounter>,
    ) -> Self {
        let consolidation = ConsolidationService::new(ports.clone());
        let replies = Arc::new(ReplyService::new(ports.clone(), settings, tokens, consolidation.clone()));
        Self {
            sessions: Arc::new(SessionService::new(ports.clone(), replies.clone(), consolidation.clone())),
            erase: Arc::new(EraseService::new(ports.clone(), consolidation.clone())),
            backfill: EmbeddingBackfill::new(ports),
            replies,
            consolidation,
        }
    }
}
