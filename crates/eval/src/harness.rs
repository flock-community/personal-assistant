//! The backend as the evaluations run it: the real services over a SQLite store, with the model behind a recorder.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use pa_adapters::outbound::documents::DocumentText;
use pa_adapters::outbound::model::EstimatedTokenCounter;
use pa_adapters::outbound::persistence::SqliteStore;
use pa_application::port::inbound::{Consolidation, Sessions};
use pa_application::port::outbound::{
    Clock, FactStore, ModelError, ModelGateway, ModelSwitch, ModelTurn, NoCalendar, NoModelDownloads,
    NoSpeechServer, NoTranscriber, NoVault, ReplyStats, ReplyStreams, ServedModels, SessionRepository,
    SessionStateStore, StoreError, StreamedReply, SystemClock,
};
use pa_application::service::{Ports, Services};
use pa_application::settings::Settings;
use pa_domain::connector::{ModelTool, PendingApproval, ToolExchange};
use pa_domain::consolidation::ThreadSummaryPrompt;
use pa_domain::context::{Context, SessionState, TokenCounter};
use pa_domain::extraction::{ExtractionPrompt, ExtractionReply};
use pa_domain::mail::{MailPrompt, VerdictReply};
use pa_domain::model::{AssistantMessage, Fact, Message, MessageId, Mode, Session, SessionId, UserMessage};
use pa_domain::notebook::PagePrompt;
use pa_domain::recall::ChoicePrompt;
use pa_domain::round::{BriefReply, RoundPrompt};

/// A run of the backend with the context parts it starts with. Comparing variants shows what a part contributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Variant {
    Full,
    NoState,
    NoRecall,
    NoConsolidation,
    NoBackstory,
}

impl Variant {
    pub const ALL: [Variant; 5] =
        [Variant::Full, Variant::NoState, Variant::NoRecall, Variant::NoConsolidation, Variant::NoBackstory];

    pub fn key(self) -> &'static str {
        match self {
            Variant::Full => "full",
            Variant::NoState => "no-state",
            Variant::NoRecall => "no-recall",
            Variant::NoConsolidation => "no-consolidation",
            Variant::NoBackstory => "no-backstory",
        }
    }

    /// Variants by comma-separated key, such as "full,no-recall".
    pub fn parse(keys: &str) -> anyhow::Result<Vec<Variant>> {
        keys.split(',')
            .map(|key| {
                Variant::ALL
                    .into_iter()
                    .find(|v| v.key() == key.trim())
                    .ok_or_else(|| anyhow::anyhow!("unknown variant {key}"))
            })
            .collect()
    }

    pub fn applied_to(self, mut settings: Settings) -> Settings {
        let parts = &mut settings.parts;
        match self {
            Variant::Full => {}
            Variant::NoState => parts.session_state = false,
            Variant::NoRecall => parts.recalled = false,
            Variant::NoConsolidation => parts.thread_summaries = false,
            Variant::NoBackstory => parts.backstory = false,
        }
        settings
    }
}

/// Wraps the model: keeps each reply Context and the last failure. A capturing recorder fails every reply turn after
/// keeping its Context, so the reply and its Extraction never run. Without embeddings, embedding fails as it does
/// when the embedding model does not answer.
pub struct RecordingModel {
    inner: Arc<dyn ModelGateway>,
    capture_only: bool,
    embeddings: bool,
    contexts: Mutex<Vec<Context>>,
    failure: Mutex<Option<String>>,
}

impl RecordingModel {
    pub fn new(inner: Arc<dyn ModelGateway>) -> Self {
        Self {
            inner,
            capture_only: false,
            embeddings: true,
            contexts: Mutex::default(),
            failure: Mutex::default(),
        }
    }

    pub fn capturing(inner: Arc<dyn ModelGateway>) -> Self {
        Self { capture_only: true, ..Self::new(inner) }
    }

    pub fn without_embeddings(self) -> Self {
        Self { embeddings: false, ..self }
    }

    pub fn contexts(&self) -> Vec<Context> {
        self.contexts.lock().expect("contexts lock").clone()
    }

    pub fn last_context(&self) -> Option<Context> {
        self.contexts.lock().expect("contexts lock").last().cloned()
    }

    pub fn clear(&self) {
        self.contexts.lock().expect("contexts lock").clear();
        self.failure.lock().expect("failure lock").take();
    }

    fn failed<T>(&self, result: Result<T, ModelError>) -> Result<T, ModelError> {
        if let Err(error) = &result {
            *self.failure.lock().expect("failure lock") = Some(error.to_string());
        }
        result
    }

    fn last_failure(&self) -> Option<String> {
        self.failure.lock().expect("failure lock").clone()
    }
}

const CAPTURED: &str = "captured before the reply";

#[async_trait]
impl ModelGateway for RecordingModel {
    async fn stream_reply(
        &self,
        context: &Context,
        on_delta: &(dyn for<'p> Fn(&'p str) + Send + Sync),
    ) -> Result<StreamedReply, ModelError> {
        self.contexts.lock().expect("contexts lock").push(context.clone());
        if self.capture_only {
            return Err(ModelError::Failed(CAPTURED.into()));
        }
        self.failed(self.inner.stream_reply(context, on_delta).await)
    }

    async fn stream_turn(
        &self,
        context: &Context,
        tools: &[ModelTool],
        exchanges: &[ToolExchange],
        on_delta: &(dyn for<'p> Fn(&'p str) + Send + Sync),
    ) -> Result<ModelTurn, ModelError> {
        self.contexts.lock().expect("contexts lock").push(context.clone());
        if self.capture_only {
            return Err(ModelError::Failed(CAPTURED.into()));
        }
        self.failed(self.inner.stream_turn(context, tools, exchanges, on_delta).await)
    }

    async fn extract(&self, prompt: &ExtractionPrompt) -> Result<ExtractionReply, ModelError> {
        self.inner.extract(prompt).await
    }

    async fn summarize(&self, prompt: &ThreadSummaryPrompt) -> Result<String, ModelError> {
        self.inner.summarize(prompt).await
    }

    async fn choose_facts(&self, prompt: &ChoicePrompt) -> Result<String, ModelError> {
        let started = std::time::Instant::now();
        let answer = self.inner.choose_facts(prompt).await;
        let readable = answer.as_ref().is_ok_and(|text| {
            let text = text.trim().to_lowercase();
            text == "none" || text.split(',').all(|n| n.trim().parse::<usize>().is_ok())
        });
        // The reply then gets every match, which the scores alone do not show.
        if !readable || started.elapsed().as_secs() >= 5 {
            println!("No usable choice after {:?}: {answer:?}", started.elapsed());
        }
        answer
    }

    async fn write_page(&self, prompt: &PagePrompt) -> Result<String, ModelError> {
        self.inner.write_page(prompt).await
    }

    async fn summarize_mail(&self, prompt: &MailPrompt) -> Result<String, ModelError> {
        self.inner.summarize_mail(prompt).await
    }

    async fn check_mail(&self, prompt: &MailPrompt) -> Result<VerdictReply, ModelError> {
        self.inner.check_mail(prompt).await
    }

    async fn draft_mail_reply(&self, prompt: &MailPrompt) -> Result<String, ModelError> {
        self.inner.draft_mail_reply(prompt).await
    }

    async fn summarize_round(&self, prompt: &RoundPrompt) -> Result<BriefReply, ModelError> {
        self.inner.summarize_round(prompt).await
    }

    async fn models(&self) -> Result<ServedModels, ModelError> {
        self.inner.models().await
    }

    async fn switch_model(&self, name: &str) -> Result<ModelSwitch, ModelError> {
        self.inner.switch_model(name).await
    }

    async fn embed_statements(&self, statements: &[String]) -> Result<Vec<Vec<f32>>, ModelError> {
        if !self.embeddings {
            return Err(ModelError::Failed("keyword search only".into()));
        }
        self.inner.embed_statements(statements).await
    }

    async fn embed_query(&self, query: &str) -> Result<Vec<f32>, ModelError> {
        if !self.embeddings {
            return Err(ModelError::Failed("keyword search only".into()));
        }
        self.inner.embed_query(query).await
    }
}

/// The system clock, or a fixed instant while one is set.
#[derive(Default)]
pub struct EvalClock {
    fixed: Mutex<Option<DateTime<Utc>>>,
}

impl EvalClock {
    pub fn fix(&self, at: DateTime<Utc>) {
        *self.fixed.lock().expect("clock lock") = Some(at);
    }
}

impl Clock for EvalClock {
    fn now(&self) -> DateTime<Utc> {
        self.fixed.lock().expect("clock lock").unwrap_or_else(|| SystemClock.now())
    }
}

/// Part 6 removed: the reply and Extraction see no session state, and what Extraction returns is not kept.
pub struct NoSessionState;

impl SessionStateStore for NoSessionState {
    fn find(&self, _: &SessionId) -> Result<Option<SessionState>, StoreError> {
        Ok(None)
    }

    fn save(&self, _: &SessionId, _: &SessionState) -> Result<(), StoreError> {
        Ok(())
    }
}

struct NoStreams;

impl ReplyStreams for NoStreams {
    fn delta(&self, _: &SessionId, _: &[MessageId], _: &str, _: ReplyStats) {}

    fn done(&self, _: &SessionId, _: &AssistantMessage, _: ReplyStats) {}

    fn approval_needed(&self, _: &SessionId, _: &[MessageId], _: &PendingApproval) {}

    fn failed(&self, _: &SessionId, _: &[MessageId], _: &pa_application::port::outbound::ReplyFailure) {}
}

/// A reply and the Facts it was given; `error` says why the model gave none.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub text: String,
    pub recalled: Vec<Fact>,
    pub error: Option<String>,
}

/// The real services over one store, with no calendar, Connector or Notebook. Each evaluation run gets its own.
pub struct Backend {
    pub store: SqliteStore,
    pub services: Services,
    pub model: Arc<RecordingModel>,
    pub clock: Arc<EvalClock>,
    pub settings: Settings,
}

impl Backend {
    /// On an empty store.
    pub fn new(model: Arc<RecordingModel>, settings: Settings) -> anyhow::Result<Self> {
        Self::on(SqliteStore::open_in_memory()?, model, settings, None)
    }

    /// On `store`; `session_states` stands in for the store's own session state when given.
    pub fn on(
        store: SqliteStore,
        model: Arc<RecordingModel>,
        settings: Settings,
        session_states: Option<Arc<dyn SessionStateStore>>,
    ) -> anyhow::Result<Self> {
        let clock = Arc::new(EvalClock::default());
        let ports = Ports {
            sessions: Arc::new(store.clone()),
            session_states: session_states.unwrap_or_else(|| Arc::new(store.clone())),
            facts: Arc::new(store.clone()),
            threads: Arc::new(store.clone()),
            relations: Arc::new(store.clone()),
            tasks: Arc::new(store.clone()),
            summaries: Arc::new(store.clone()),
            transactions: Arc::new(store.clone()),
            approvals: Arc::new(store.clone()),
            disclosures: Arc::new(store.clone()),
            blocked: Arc::new(store.clone()),
            mail_assist: Arc::new(store.clone()),
            mail_inbox_runs: Arc::new(store.clone()),
            rounds: Arc::new(store.clone()),
            briefs: Arc::new(store.clone()),
            assistant_name: Arc::new(store.clone()),
            modes: Arc::new(store.clone()),
            harness: Arc::new(store.clone()),
            pages: Arc::new(store.clone()),
            personal_data: Arc::new(store.clone()),
            attachments: Arc::new(store.clone()),
            documents: Arc::new(DocumentText),
            model: model.clone(),
            streams: Arc::new(NoStreams),
            clock: clock.clone(),
            calendar: Arc::new(NoCalendar),
            calendars: Arc::new(store.clone()),
            transcriber: Arc::new(NoTranscriber),
            speech: Arc::new(NoSpeechServer),
            model_downloads: Arc::new(NoModelDownloads),
            connectors: Vec::new(),
            notebook: None,
            vault: Arc::new(NoVault),
            vault_settings: Arc::new(store.clone()),
            task_extensions: Vec::new(),
            sync: Arc::new(store.clone()),
            extension_storage: Arc::new(store.clone()),
        };
        let services = Services::new(ports, settings.clone(), tokens())?;
        Ok(Self { store, services, model, clock, settings })
    }

    pub fn open_session(&self, opened_at: DateTime<Utc>) -> anyhow::Result<SessionId> {
        Ok(SessionRepository::open(&self.store, &Session::new(SessionId::mint(), opened_at, None))?)
    }

    pub fn append(&self, id: &SessionId, messages: Vec<Message>) -> anyhow::Result<()> {
        SessionRepository::append(&self.store, id, &messages)?;
        Ok(())
    }

    /// Stores the batch and runs its Recall, reply and Extraction. A reply the model does not give is a Reply
    /// with an error, so the run goes on.
    pub async fn send(&self, id: &SessionId, batch: Vec<UserMessage>) -> anyhow::Result<Reply> {
        self.append(id, batch.iter().cloned().map(Message::User).collect())?;
        self.model.clear();
        self.services.replies.reply_now(id, &batch).await;
        let answering = self.session(id)?.messages.into_iter().rev().find_map(|m| match m {
            Message::Assistant(reply) if batch.iter().any(|b| reply.answers.contains(&b.id)) => Some(reply),
            _ => None,
        });
        Ok(match answering {
            Some(reply) => {
                Reply { recalled: self.facts_by_id(&reply.recalled)?, text: reply.text, error: None }
            }
            None => Reply {
                text: String::new(),
                recalled: Vec::new(),
                error: Some(self.model.last_failure().unwrap_or_else(|| "no reply".into())),
            },
        })
    }

    pub fn session(&self, id: &SessionId) -> anyhow::Result<Session> {
        SessionRepository::find(&self.store, id)?.ok_or_else(|| anyhow::anyhow!("no Session {id}"))
    }

    /// The Facts extracted from the Messages of the Sessions, in any state.
    pub fn facts_of(&self, ids: &[&SessionId]) -> anyhow::Result<Vec<Fact>> {
        let mut message_ids = Vec::new();
        for id in ids {
            message_ids.extend(self.session(id)?.messages.iter().map(Message::id));
        }
        Ok(FactStore::find_by_messages(&self.store, &message_ids)?)
    }

    /// Every Fact extracted from a Message of any Session.
    pub fn all_facts(&self) -> anyhow::Result<Vec<Fact>> {
        let ids: Vec<MessageId> = SessionRepository::all(&self.store)?
            .iter()
            .flat_map(|s| s.messages.iter().map(Message::id))
            .collect();
        Ok(FactStore::find_by_messages(&self.store, &ids)?)
    }

    pub fn facts_by_id(&self, ids: &[pa_domain::model::FactId]) -> anyhow::Result<Vec<Fact>> {
        let mut facts = Vec::new();
        for id in ids {
            facts.extend(FactStore::find_by_id(&self.store, *id)?);
        }
        Ok(facts)
    }

    /// Closes the Session and writes the Thread summaries it left pending, as the user closing it would.
    pub async fn close(&self, id: &SessionId) -> anyhow::Result<()> {
        self.services.sessions.close(id).await?;
        self.services.consolidation.write_pending_summaries().await;
        Ok(())
    }
}

pub fn tokens() -> Arc<dyn TokenCounter> {
    Arc::new(EstimatedTokenCounter)
}

/// The name of the chat model the server serves now, or "unknown".
pub async fn served_model(model: &dyn ModelGateway) -> String {
    model.models().await.ok().and_then(|served| served.current).unwrap_or_else(|| "unknown".into())
}

/// User Messages authored `at`, ten seconds apart.
pub fn batch(at: DateTime<Utc>, texts: &[String], mode: Mode) -> Vec<UserMessage> {
    texts
        .iter()
        .enumerate()
        .map(|(index, text)| UserMessage {
            id: MessageId::mint(),
            authored_at: at + chrono::Duration::seconds(10 * index as i64),
            text: text.clone(),
            mode: mode.into(),
            attachments: Vec::new(),
        })
        .collect()
}

/// Whether the case-insensitive regex `pattern` matches somewhere in `text`.
pub fn matches(pattern: &str, text: &str) -> bool {
    regex::RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .unwrap_or_else(|e| panic!("the pattern /{pattern}/ is not a regex: {e}"))
        .is_match(text)
}
