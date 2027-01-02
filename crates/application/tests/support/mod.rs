#![allow(dead_code)]

use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use pa_application::port::inbound::{SendMessages, SendOutcome, SessionView, Sessions};
use pa_application::service::{
    ApprovalService, AssistantService, AttachmentService, ConsolidationService, DelegationService,
    EraseService, ModeService, ModelService, NotebookService, RelationService, ReplyService, Services,
    SessionService, SyncService, TaskService, VaultService,
};
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_domain::context::TokenCounter;
use pa_domain::extraction::{ExtractedStatement, ExtractionReply};
use pa_domain::model::{Message, MessageId, SessionId, UserMessage};

pub fn estimate(text: &str) -> usize {
    (text.encode_utf16().count() * 2).div_ceil(7)
}

pub fn settings() -> Settings {
    Settings::default()
}

pub struct App {
    pub fakes: Fakes,
    pub replies: Arc<ReplyService>,
    pub sessions: Arc<SessionService>,
    pub consolidation: ConsolidationService,
    pub erase: Arc<EraseService>,
    pub delegations: Arc<DelegationService>,
    pub relations: Arc<RelationService>,
    pub tasks: Arc<TaskService>,
    pub approvals: Arc<ApprovalService>,
    pub assistant: Arc<AssistantService>,
    pub modes: Arc<ModeService>,
    pub notebook: Arc<NotebookService>,
    pub models: Arc<ModelService>,
    pub backlog: Arc<pa_application::service::Backlog>,
    pub vault: Arc<VaultService>,
    pub attachments: Arc<AttachmentService>,
    pub sync: Arc<SyncService>,
    clock: std::sync::Mutex<DateTime<Utc>>,
}

impl App {
    pub fn new() -> Self {
        Self::with_settings(settings())
    }

    pub fn with_settings(settings: Settings) -> Self {
        Self::on(Fakes::new(), settings)
    }

    /// A new App over the same stores, model and Connectors, as after a restart.
    pub fn restarted(&self) -> Self {
        Self::on(self.fakes.clone(), settings())
    }

    pub fn on(fakes: Fakes, settings: Settings) -> Self {
        let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
        let services = Services::new(fakes.ports(), settings, tokens).expect("valid Connectors");
        Self {
            fakes,
            replies: services.replies,
            sessions: services.sessions,
            consolidation: services.consolidation,
            erase: services.erase,
            delegations: services.delegations,
            relations: services.relations,
            tasks: services.tasks,
            approvals: services.approvals,
            assistant: services.assistant,
            modes: services.modes,
            notebook: services.notebook,
            models: services.models,
            backlog: services.backlog,
            vault: services.vault,
            attachments: services.attachments,
            sync: services.sync.get("acme").unwrap().clone(),
            clock: std::sync::Mutex::new("2026-09-20T08:00:00Z".parse().unwrap()),
        }
    }

    /// A Message from the user, authored a minute after the last one.
    pub fn message(&self, text: &str) -> UserMessage {
        let mut clock = self.clock.lock().unwrap();
        *clock += Duration::minutes(1);
        UserMessage::new(MessageId::mint(), *clock, text)
    }

    pub async fn send_messages(
        &self,
        session_id: Option<&SessionId>,
        messages: Vec<UserMessage>,
    ) -> SessionId {
        let outcome = self
            .sessions
            .send(SendMessages {
                attached: Default::default(),
                session_id: session_id.cloned(),
                client_group_ref: None,
                messages,
            })
            .await
            .unwrap();
        let SendOutcome::Accepted { session_id, .. } = outcome else { panic!("not accepted: {outcome:?}") };
        self.replies.idle(&session_id).await;
        session_id
    }

    /// Sends one Message and returns when its reply and Extraction ran.
    pub async fn send(&self, session_id: Option<&SessionId>, text: &str) -> SessionId {
        let message = self.message(text);
        self.send_messages(session_id, vec![message]).await
    }

    pub async fn session(&self, id: &SessionId) -> SessionView {
        self.sessions.get(id).await.unwrap().expect("the session exists")
    }

    pub async fn close(&self, id: &SessionId) {
        self.sessions.close(id).await.unwrap();
        self.consolidation_idle().await;
    }

    pub async fn consolidation_idle(&self) {
        use pa_application::port::inbound::Consolidation;
        self.consolidation.write_pending_summaries().await;
    }

    /// The text of the last current Message the model was sent: where parts 3, 4 and 6 lead the user's words.
    pub fn last_input(&self) -> String {
        self.fakes.model.last_context().messages.last().map(|m| m.text().to_string()).unwrap_or_default()
    }

    pub fn last_system(&self) -> String {
        self.fakes.model.last_context().system
    }

    pub fn statements(&self) -> Vec<String> {
        self.fakes.store.facts().into_iter().map(|f| f.statement).collect()
    }
}

pub fn extraction(thread: &str, statements: Vec<ExtractedStatement>) -> ExtractionReply {
    ExtractionReply {
        thread: thread.into(),
        intent: "intent".into(),
        statements,
        ..ExtractionReply::default()
    }
}

pub fn says(message: usize, text: &str) -> ExtractedStatement {
    ExtractedStatement::new(message, text)
}

pub fn replies(view: &SessionView) -> Vec<pa_domain::model::AssistantMessage> {
    view.session
        .messages
        .iter()
        .filter_map(|m| match m {
            Message::Assistant(reply) => Some(reply.clone()),
            _ => None,
        })
        .collect()
}
