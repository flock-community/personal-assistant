#![allow(dead_code)]

use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use pa_application::port::inbound::{SendMessages, SendOutcome, SessionView, Sessions};
use pa_application::service::{ConsolidationService, EraseService, ReplyService, SessionService};
use pa_application::settings::{ContextParts, RecallSettings, Settings};
use pa_application::testing::Fakes;
use pa_domain::context::{Budget, OnboardingLength, Place, TokenCounter};
use pa_domain::extraction::{ExtractedStatement, ExtractionReply};
use pa_domain::model::{Message, MessageId, SessionId, UserMessage};

pub fn estimate(text: &str) -> usize {
    (text.encode_utf16().count() * 2).div_ceil(7)
}

pub fn settings() -> Settings {
    Settings {
        budget: Budget {
            window: 16_000,
            reply: 2_000,
            framing: 800,
            preferences: 800,
            backstory: 600,
            thread: 800,
            recalled: 1_200,
            session_state: 800,
            min_turns: 8,
            drop_block: 8,
            part5_floor: 1_500,
            chunk: 2_000,
        },
        onboarding: OnboardingLength { user_messages: 8, minutes: 15 },
        place: Place::new("Mykonos", "Europe/Athens").unwrap(),
        recall: RecallSettings { limit: 50, min_score: 0.0, max_distance: 0.55, window_turns: 4 },
        parts: ContextParts::ALL,
    }
}

pub struct App {
    pub fakes: Fakes,
    pub replies: Arc<ReplyService>,
    pub sessions: SessionService,
    pub consolidation: ConsolidationService,
    pub erase: EraseService,
    clock: std::sync::Mutex<DateTime<Utc>>,
}

impl App {
    pub fn new() -> Self {
        Self::with_settings(settings())
    }

    pub fn with_settings(settings: Settings) -> Self {
        Self::on(Fakes::new(), settings)
    }

    /// A new App over the same stores and model, as after a restart.
    pub fn restarted(&self) -> Self {
        let fakes = Fakes {
            store: self.fakes.store.clone(),
            model: self.fakes.model.clone(),
            streams: self.fakes.streams.clone(),
        };
        Self::on(fakes, settings())
    }

    fn on(fakes: Fakes, settings: Settings) -> Self {
        let ports = fakes.ports();
        let tokens: Arc<dyn TokenCounter> = Arc::new(estimate);
        let consolidation = ConsolidationService::new(ports.clone());
        let replies = Arc::new(ReplyService::new(ports.clone(), settings, tokens, consolidation.clone()));
        let sessions = SessionService::new(ports.clone(), replies.clone(), consolidation.clone());
        let erase = EraseService::new(ports, consolidation.clone());
        Self {
            fakes,
            replies,
            sessions,
            consolidation,
            erase,
            clock: std::sync::Mutex::new("2026-09-20T08:00:00Z".parse().unwrap()),
        }
    }

    /// A Message from the user, authored a minute after the last one.
    pub fn message(&self, text: &str) -> UserMessage {
        let mut clock = self.clock.lock().unwrap();
        *clock += Duration::minutes(1);
        UserMessage { id: MessageId::mint(), authored_at: *clock, text: text.into() }
    }

    pub async fn send_messages(
        &self,
        session_id: Option<&SessionId>,
        messages: Vec<UserMessage>,
    ) -> SessionId {
        let outcome = self
            .sessions
            .send(SendMessages { session_id: session_id.cloned(), client_group_ref: None, messages })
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
            Message::User(_) => None,
        })
        .collect()
}
