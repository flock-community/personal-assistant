mod approvals;
mod assistant;
mod backfill;
mod calendar;
mod consolidation;
mod erase;
mod mail;
mod memory;
mod models;
mod notebook;
pub mod outbound;
mod relations;
mod reply;
mod sessions;

pub use approvals::ApprovalService;
pub use assistant::AssistantService;
pub use backfill::EmbeddingBackfill;
pub use calendar::CalendarService;
pub use consolidation::ConsolidationService;
pub use erase::EraseService;
pub use mail::MailService;
pub use memory::{Backlog, MemoryWatch};
pub use models::ModelService;
pub use notebook::NotebookService;
pub use outbound::OutboundPort;
pub use relations::RelationService;
pub use reply::ReplyService;
pub use sessions::SessionService;

use std::sync::Arc;

use crate::port::outbound::{
    ApprovalStore, AssistantNameStore, BlockedCallLog, Calendar, Clock, Connector, DisclosureStore,
    FactStore, ModelGateway, NotebookFolder, PageSources, RelationStore, ReplyStreams, SessionRepository,
    SessionStateStore, ThreadStore, ThreadSummaryStore, Transactions,
};

/// The outbound ports the services share, as the composition root wires them.
#[derive(Clone)]
pub struct Ports {
    pub sessions: Arc<dyn SessionRepository>,
    pub session_states: Arc<dyn SessionStateStore>,
    pub facts: Arc<dyn FactStore>,
    pub threads: Arc<dyn ThreadStore>,
    pub relations: Arc<dyn RelationStore>,
    pub summaries: Arc<dyn ThreadSummaryStore>,
    pub transactions: Arc<dyn Transactions>,
    pub approvals: Arc<dyn ApprovalStore>,
    pub disclosures: Arc<dyn DisclosureStore>,
    pub blocked: Arc<dyn BlockedCallLog>,
    pub assistant_name: Arc<dyn AssistantNameStore>,
    pub pages: Arc<dyn PageSources>,
    pub model: Arc<dyn ModelGateway>,
    pub streams: Arc<dyn ReplyStreams>,
    pub clock: Arc<dyn Clock>,
    pub calendar: Arc<dyn Calendar>,
    /// The Connectors the user connected. Empty: the model is offered no tools.
    pub connectors: Vec<Arc<dyn Connector>>,
    /// None turns the Notebook off.
    pub notebook: Option<Arc<dyn NotebookFolder>>,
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
    pub relations: Arc<RelationService>,
    pub backfill: EmbeddingBackfill,
    pub approvals: Arc<ApprovalService>,
    pub assistant: Arc<AssistantService>,
    pub notebook: Arc<NotebookService>,
    pub models: Arc<ModelService>,
    /// Every service's model port: the model server's, watched for refusals for memory (ADR 0028).
    pub memory: Arc<MemoryWatch>,
    /// The background work a refusal for memory leaves waiting.
    pub backlog: Arc<Backlog>,
    pub calendar: Arc<CalendarService>,
    pub mail: Arc<MailService>,
}

impl Services {
    pub fn new(
        ports: Ports,
        settings: crate::settings::Settings,
        tokens: Arc<dyn pa_domain::context::TokenCounter>,
    ) -> Result<Self, outbound::ConnectorSetupError> {
        let memory = Arc::new(MemoryWatch::new(ports.model.clone(), ports.clock.clone()));
        let ports = Ports { model: memory.clone(), ..ports };
        let outbound = Arc::new(OutboundPort::new(
            &ports.connectors,
            ports.approvals.clone(),
            ports.disclosures.clone(),
            ports.blocked.clone(),
            ports.clock.clone(),
        )?);
        let calendar = Arc::new(CalendarService::new(
            ports.calendar.clone(),
            ports.clock.clone(),
            settings.calendar_days,
            settings.place.zone,
        ));
        let mail = Arc::new(MailService::new(&ports.connectors));
        let assistant =
            Arc::new(AssistantService::new(ports.assistant_name.clone(), settings.assistant_name.clone()));
        let recall = settings.recall;
        let consolidation = ConsolidationService::new(ports.clone());
        let replies = Arc::new(ReplyService::new(
            ports.clone(),
            settings,
            tokens,
            consolidation.clone(),
            outbound,
            memory.clone(),
            assistant.clone(),
        ));
        let notebook = Arc::new(NotebookService::new(ports.clone(), replies.clone()));
        let on_facts_changed = Arc::downgrade(&notebook);
        replies.on_facts_changed(Arc::new(move || {
            if let Some(notebook) = on_facts_changed.upgrade() {
                notebook.update_in_background();
            }
        }));
        let backlog = Arc::new(Backlog::new(
            replies.clone(),
            consolidation.clone(),
            EmbeddingBackfill::new(ports.clone()),
            notebook.clone(),
        ));
        memory.on_freed(Backlog::hook(&backlog));
        Ok(Self {
            sessions: Arc::new(SessionService::new(
                ports.clone(),
                replies.clone(),
                consolidation.clone(),
                notebook.clone(),
                assistant.clone(),
            )),
            erase: Arc::new(EraseService::new(
                ports.clone(),
                consolidation.clone(),
                notebook.clone(),
                recall,
            )),
            relations: Arc::new(RelationService::new(ports.clone(), notebook.clone())),
            approvals: Arc::new(ApprovalService::new(ports.clone(), replies.clone())),
            models: Arc::new(ModelService::new(memory.clone(), ports.clone())),
            calendar,
            mail,
            assistant,
            backfill: EmbeddingBackfill::new(ports),
            backlog,
            memory,
            replies,
            consolidation,
            notebook,
        })
    }
}
