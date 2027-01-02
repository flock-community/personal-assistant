mod approvals;
mod assistant;
mod attachments;
mod backfill;
mod background;
mod calendar;
mod calendar_edit;
mod calendar_sync;
mod calendar_tools;
mod consolidation;
mod delegations;
mod erase;
mod follow;
mod harness;
mod local_writes;
mod mail;
mod mail_acts;
mod mail_assist;
mod mail_inbox_run;
mod mail_run_acts;
mod mail_run_inform;
mod matter_tools;
mod matters;
mod memory;
mod models;
mod modes;
mod notebook;
pub mod outbound;
mod page_images;
mod relations;
mod reply;
mod round;
mod sessions;
mod sync;
mod task_acts;
mod tasks;
mod tool_choice;
mod transcription;
mod vault;
mod voice_notes;

pub use approvals::ApprovalService;
pub use assistant::AssistantService;
pub use attachments::{AttachmentService, MAX_STORED_TEXT};
pub use backfill::EmbeddingBackfill;
pub use calendar::SwitchedCalendar;
pub use calendar_edit::CalendarEditor;
pub use calendar_sync::{CalendarSync, StoredCalendars};
pub use calendar_tools::CalendarTools;
pub use consolidation::ConsolidationService;
pub use delegations::{AgentsConnector, DelegationService, Delegator};
pub use erase::EraseService;
pub use follow::{AgentProgress, FollowedAgents};
pub use harness::{HarnessService, HarnessStart};
pub use mail::MailService;
pub use mail_acts::MailActService;
pub use mail_assist::{ChatModelDetector, MailAssistService};
pub use mail_inbox_run::{MailInboxRunService, RunHold};
pub use mail_run_acts::MailRunActService;
pub use mail_run_inform::MailInformService;
pub use matter_tools::MatterTools;
pub use matters::MatterService;
pub use memory::{Backlog, MemoryWatch};
pub use models::ModelService;
pub use modes::ModeService;
pub use notebook::NotebookService;
pub use outbound::OutboundPort;
pub use relations::RelationService;
pub use reply::ReplyService;
pub use round::RoundService;
pub use sessions::SessionService;
pub use sync::{MAX_DELETES_PER_SYNC, SyncService, Syncs};
pub use tasks::TaskService;
pub use transcription::TranscriptionService;
pub use vault::{NoteState, VaultService, VaultTasks, VaultTools};
pub use voice_notes::VoiceNoteService;

use std::sync::Arc;

use pa_domain::context::TokenCounter;

use crate::harness::Harness;
use crate::port::outbound::{
    AddedConnectors, Agents, ApprovalStore, AssistantNameStore, AttachmentStore, BlockedCallLog, BriefStore,
    Calendar, CalendarStore, Clock, Connector, DecisionSource, DelegationStore, DisclosureStore,
    DocumentReader, ExtensionStore, FactStore, HarnessStore, MailAssistStore, MailInboxRunStore, MatterStore,
    ModeStore, ModelDownloads, ModelGateway, NotebookFolder, PageSources, PersonalDataStore,
    RegisteredExtension, RelationStore, ReplyStreams, RoundStore, SessionRepository, SessionStateStore,
    SpeechServer, SyncStore, TaskStore, ThreadStore, ThreadSummaryStore, Transactions, Transcriber,
    VaultFolder, VaultSettingStore,
};
use crate::settings::{LiveSettings, Settings};

/// The outbound ports the services share, as the composition root wires them.
#[derive(Clone)]
pub struct Ports {
    pub sessions: Arc<dyn SessionRepository>,
    pub session_states: Arc<dyn SessionStateStore>,
    pub facts: Arc<dyn FactStore>,
    pub threads: Arc<dyn ThreadStore>,
    pub relations: Arc<dyn RelationStore>,
    pub tasks: Arc<dyn TaskStore>,
    pub summaries: Arc<dyn ThreadSummaryStore>,
    pub transactions: Arc<dyn Transactions>,
    pub approvals: Arc<dyn ApprovalStore>,
    pub disclosures: Arc<dyn DisclosureStore>,
    pub blocked: Arc<dyn BlockedCallLog>,
    pub mail_assist: Arc<dyn MailAssistStore>,
    pub mail_inbox_runs: Arc<dyn MailInboxRunStore>,
    pub rounds: Arc<dyn RoundStore>,
    pub briefs: Arc<dyn BriefStore>,
    pub matters: Arc<dyn MatterStore>,
    /// The parts of the assistant that wait for decisions of the user (ADR 0102).
    pub decision_sources: Vec<Arc<dyn DecisionSource>>,
    pub assistant_name: Arc<dyn AssistantNameStore>,
    /// The Modes as the user set them up (ADR 0043).
    pub modes: Arc<dyn ModeStore>,
    pub harness: Arc<dyn HarnessStore>,
    pub pages: Arc<dyn PageSources>,
    /// Erase Everything (ADR 0041).
    pub personal_data: Arc<dyn PersonalDataStore>,
    /// The files the user sent with their Messages (ADR 0059).
    pub attachments: Arc<dyn AttachmentStore>,
    /// Reads the text of a PDF or a Word document.
    pub documents: Arc<dyn DocumentReader>,
    pub model: Arc<dyn ModelGateway>,
    pub streams: Arc<dyn ReplyStreams>,
    pub clock: Arc<dyn Clock>,
    pub calendar: Arc<dyn Calendar>,
    /// The Calendars and their Events (ADR 0077).
    pub calendars: Arc<dyn CalendarStore>,
    /// Turns a voice note into text (ADR 0056), once `speech` has a server ready.
    pub transcriber: Arc<dyn Transcriber>,
    /// Starts, stops and installs the Whisper server on this machine (ADR 0068).
    pub speech: Arc<dyn SpeechServer>,
    pub model_downloads: Arc<dyn ModelDownloads>,
    /// The Connectors the user connected. Empty: the model is offered no tools.
    pub connectors: Vec<Arc<dyn Connector>>,
    /// The Connectors the user adds while the backend runs (ADR 0094).
    pub added_connectors: Arc<dyn AddedConnectors>,
    /// The work handed to external agents, and the agents on this machine (ADR 0103).
    pub delegations: Arc<dyn DelegationStore>,
    pub agents: Arc<dyn Agents>,
    /// None turns the Notebook off.
    pub notebook: Option<Arc<dyn NotebookFolder>>,
    /// The user's Vault on this machine (ADR 0037).
    pub vault: Arc<dyn VaultFolder>,
    pub vault_settings: Arc<dyn VaultSettingStore>,
    /// The task Extensions the backend ships. One without a token has no client: nothing is read or sent.
    pub task_extensions: Vec<RegisteredExtension>,
    /// What the Sync reads and writes (ADR 0047).
    pub sync: Arc<dyn SyncStore>,
    /// The Extensions' storage (ADR 0051): the Sync reads whether a token is stored, and the user sets and removes it.
    pub extension_storage: Arc<dyn ExtensionStore>,
}

/// Whether the user connected a mail account: the Mail tab reads it, and a search of the mail can be offered (ADR 0034,
/// ADR 0072). Every account takes the searches of `pa_domain::address`.
pub(crate) fn mail_connected(ports: &Ports) -> bool {
    ports.connectors.iter().any(|c| pa_domain::mail::is_mail_account(c.name()) && c.enabled())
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
    pub tasks: Arc<TaskService>,
    pub backfill: EmbeddingBackfill,
    pub approvals: Arc<ApprovalService>,
    pub assistant: Arc<AssistantService>,
    pub modes: Arc<ModeService>,
    pub notebook: Arc<NotebookService>,
    pub models: Arc<ModelService>,
    /// Every service's model port: the model server's, watched for refusals for memory (ADR 0052).
    pub memory: Arc<MemoryWatch>,
    /// The background work a refusal for memory leaves waiting.
    pub backlog: Arc<Backlog>,
    pub calendar_editor: Arc<CalendarEditor>,
    pub voice_notes: Arc<VoiceNoteService>,
    pub transcription: Arc<TranscriptionService>,
    pub mail: Arc<MailService>,
    pub mail_acts: Arc<MailActService>,
    pub mail_assist: Arc<MailAssistService>,
    pub mail_inbox_runs: Arc<MailInboxRunService>,
    pub mail_run_acts: Arc<MailRunActService>,
    pub mail_informs: Arc<MailInformService>,
    pub rounds: Arc<RoundService>,
    /// The chief of staff (ADR 0102).
    pub matters: Arc<MatterService>,
    pub harness: Arc<HarnessService>,
    pub vault: Arc<VaultService>,
    pub attachments: Arc<AttachmentService>,
    pub sync: Arc<Syncs>,
    pub delegations: Arc<DelegationService>,
}

impl Services {
    pub fn new(
        ports: Ports,
        settings: Settings,
        tokens: Arc<dyn TokenCounter>,
    ) -> Result<Self, outbound::ConnectorSetupError> {
        Self::with_harness(ports, HarnessStart::of(Harness::over(settings)), tokens)
    }

    /// The services over what the backend started with: they run with `start.running` (ADR 0036).
    pub fn with_harness(
        ports: Ports,
        start: HarnessStart,
        tokens: Arc<dyn TokenCounter>,
    ) -> Result<Self, outbound::ConnectorSetupError> {
        let settings = LiveSettings::new(start.running.settings.clone());
        let harness = Arc::new(HarnessService::new(
            start,
            settings.clone(),
            ports.harness.clone(),
            ports.connectors.clone(),
        ));
        let memory = Arc::new(MemoryWatch::new(ports.model.clone(), ports.clock.clone()));
        let calendar_editor =
            Arc::new(CalendarEditor::new(ports.calendars.clone(), settings.clone(), ports.clock.clone()));
        let calendar_port: Arc<dyn crate::port::outbound::Calendar> =
            Arc::new(SwitchedCalendar::new(ports.calendar.clone(), settings.clone()));
        let mut ports = Ports { model: memory.clone(), calendar: calendar_port, ..ports };
        let vault = Arc::new(
            VaultService::new(ports.vault.clone(), ports.vault_settings.clone(), settings.get().vault)
                .switched(settings.clone()),
        );
        let mut connectors = ports.connectors.clone();
        let delegator = Arc::new(Delegator::new(&ports));
        connectors.push(Arc::new(AgentsConnector(delegator.clone())));
        let followed = Arc::new(FollowedAgents(delegator.clone()));
        ports.decision_sources.push(followed.clone());
        connectors.push(Arc::new(
            VaultTools::new(vault.clone()).with_decisions(ports.matters.clone(), settings.clone()),
        ));
        connectors.push(Arc::new(MatterTools::new(ports.matters.clone(), settings.clone())));
        connectors.push(Arc::new(AgentProgress::new(followed, settings.clone())));
        let outbound = Arc::new(
            OutboundPort::new(
                &connectors,
                ports.approvals.clone(),
                ports.disclosures.clone(),
                ports.blocked.clone(),
                ports.clock.clone(),
            )?
            .with_added(ports.added_connectors.clone()),
        );
        let delegations = Arc::new(DelegationService::new(delegator.clone(), outbound.clone()));
        let mail = Arc::new(MailService::new(&ports.connectors));
        let mail_acts = Arc::new(MailActService::new(
            outbound.clone(),
            ports.approvals.clone(),
            ports.mail_assist.clone(),
            ports.mail_inbox_runs.clone(),
            mail.clone(),
            ports.clock.clone(),
        ));
        let assistant = Arc::new(AssistantService::new(
            ports.assistant_name.clone(),
            settings.get().assistant_name.clone(),
        ));
        let modes = Arc::new(ModeService::new(
            ports.modes.clone(),
            assistant.clone(),
            settings.clone(),
            tokens.clone(),
        ));
        let consolidation = ConsolidationService::new(ports.clone());
        let sync = Arc::new(Syncs::new(&ports));
        let tasks = Arc::new(TaskService::new(ports.clone(), sync.clone()));
        let mail_informs = Arc::new(MailInformService::new(
            outbound.clone(),
            vault.clone(),
            ports.mail_inbox_runs.clone(),
            ports.mail_assist.clone(),
            ports.clock.clone(),
        ));
        let replies = Arc::new(ReplyService::new(
            ports.clone(),
            settings.clone(),
            tokens.clone(),
            consolidation.clone(),
            outbound.clone(),
            memory.clone(),
            assistant.clone(),
            tasks.clone(),
            Arc::new(CalendarTools::new(
                calendar_editor.clone(),
                ports.approvals.clone(),
                ports.clock.clone(),
                settings.clone(),
            )),
            vault.clone(),
            modes.clone(),
        ));
        let mail_assist = Arc::new(MailAssistService::new(
            mail.clone(),
            Arc::new(ChatModelDetector::new(ports.model.clone(), tokens.clone(), settings.clone())),
            &ports,
            tokens.clone(),
            settings.clone(),
            memory.clone(),
            replies.turns(),
        ));
        let notebook = Arc::new(NotebookService::new(ports.clone(), replies.clone(), settings.clone()));
        let mail_run_acts = Arc::new(MailRunActService::new(
            tasks.clone(),
            mail_assist.clone(),
            ports.mail_inbox_runs.clone(),
            ports.clock.clone(),
        ));
        let mail_inbox_runs = MailInboxRunService::new(
            mail.clone(),
            notebook.clone(),
            vault.clone(),
            mail_assist.clone(),
            &ports,
            tokens.clone(),
            settings.clone(),
            memory.clone(),
            replies.turns(),
            outbound.clone(),
        );
        let rounds = Arc::new(RoundService::new(
            &ports,
            vault.clone(),
            Arc::new(VaultTasks::new(vault.clone())),
            mail.clone(),
            replies.clone(),
            settings.clone(),
            memory.clone(),
        ));
        let matters = Arc::new(MatterService::new(
            &ports,
            tasks.clone(),
            rounds.clone(),
            replies.clone(),
            settings.clone(),
            memory.clone(),
        ));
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
        let sessions = Arc::new(SessionService::new(
            ports.clone(),
            replies.clone(),
            consolidation.clone(),
            notebook.clone(),
            assistant.clone(),
            modes.clone(),
            settings.clone(),
        ));
        let transcription = Arc::new(TranscriptionService::new(
            ports.transcriber.clone(),
            ports.speech.clone(),
            settings.clone(),
            ports.clock.clone(),
        ));
        Ok(Self {
            attachments: Arc::new(AttachmentService::new(
                ports.attachments.clone(),
                ports.documents.clone(),
                ports.clock.clone(),
                settings.clone(),
            )),
            voice_notes: Arc::new(VoiceNoteService::new(
                transcription.clone(),
                sessions.clone(),
                modes.clone(),
            )),
            transcription,
            modes,
            sessions,
            erase: Arc::new(EraseService::new(
                ports.clone(),
                consolidation.clone(),
                notebook.clone(),
                replies.clone(),
                rounds.clone(),
                sync.clone(),
                vault.clone(),
                mail_inbox_runs.clone(),
                delegator,
                settings,
            )),
            relations: Arc::new(RelationService::new(ports.clone(), notebook.clone())),
            sync,
            delegations,
            tasks,
            approvals: Arc::new(ApprovalService::new(ports.clone(), replies.clone())),
            models: Arc::new(ModelService::new(memory.clone(), ports.clone())),
            calendar_editor,
            mail,
            mail_acts,
            mail_assist,
            mail_run_acts,
            mail_informs,
            mail_inbox_runs,
            rounds,
            matters,
            harness,
            assistant,
            vault,
            backfill: EmbeddingBackfill::new(ports),
            backlog,
            memory,
            replies,
            consolidation,
            notebook,
        })
    }
}
