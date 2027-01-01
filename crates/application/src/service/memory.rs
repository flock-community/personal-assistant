//! ADR 0052: the model server can refuse a call because it has no memory to load the model. The watch keeps the last
//! refusal and the model sizes refusals named, and asks the server for its own estimates, so the user is told what
//! did not fit and what does; the background work the refusals left waiting runs again once memory frees.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use pa_domain::connector::{ModelTool, ToolExchange};
use pa_domain::consolidation::ThreadSummaryPrompt;
use pa_domain::context::Context;
use pa_domain::extraction::{ExtractionPrompt, ExtractionReply};
use pa_domain::mail::{MailPrompt, MailProposal, VerdictReply};
use pa_domain::matter::{DraftMatter, MatterPrompt};
use pa_domain::notebook::PagePrompt;
use pa_domain::recall::ChoicePrompt;
use pa_domain::round::{BriefReply, RoundPrompt};

use super::{ConsolidationService, EmbeddingBackfill, NotebookService, ReplyService, kind};
use crate::port::inbound::{Consolidation, Notebook};
use crate::port::outbound::{
    Clock, MemoryShortfall, ModelError, ModelGateway, ModelSizes, ModelSwitch, ModelTurn, ServedModels,
    StreamedReply,
};

type Hook = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Debug)]
struct Refusal {
    model: Option<String>,
    model_gb: Option<f64>,
    ceiling_gb: Option<f64>,
    at: DateTime<Utc>,
}

#[derive(Default)]
struct WatchState {
    refusal: Option<Refusal>,
    /// The size of each model a refusal named, in GB. Kept until the backend restarts.
    sizes: HashMap<String, f64>,
}

/// The model port as the services see it: every call goes to the inner gateway, and its outcome tells the watch
/// whether the model server has memory for the model.
pub struct MemoryWatch {
    inner: Arc<dyn ModelGateway>,
    clock: Arc<dyn Clock>,
    state: Mutex<WatchState>,
    on_freed: OnceLock<Hook>,
}

impl MemoryWatch {
    pub fn new(inner: Arc<dyn ModelGateway>, clock: Arc<dyn Clock>) -> Self {
        Self { inner, clock, state: Mutex::new(WatchState::default()), on_freed: OnceLock::new() }
    }

    /// Called when a chat call succeeds after a refusal, or the user switches model: memory may have freed.
    pub fn on_freed(&self, hook: Hook) {
        let _ = self.on_freed.set(hook);
    }

    /// True while the last refusal stands: no chat call succeeded and the model was not switched since.
    pub fn refused(&self) -> bool {
        self.state.lock().expect("watch lock").refusal.is_some()
    }

    /// The last refusal as the user is shown it, with the served models that fit or might. None when no refusal
    /// stands. The served models are left out when the model server does not list them.
    pub async fn shortfall(&self) -> Option<MemoryShortfall> {
        let (refusal, sizes) = {
            let state = self.state.lock().expect("watch lock");
            (state.refusal.clone()?, state.sizes.clone())
        };
        let served = self.inner.models().await.ok();
        // The server's estimates before what refusals taught; its ceiling is the one now, not at the refusal.
        let estimated = self.inner.model_sizes().await.ok().flatten().unwrap_or_default();
        let mut sizes = sizes;
        sizes.extend(estimated.sizes);
        let ceiling_gb = estimated.ceiling_gb.or(refusal.ceiling_gb);
        let model = refusal
            .model
            .clone()
            .or_else(|| served.as_ref().and_then(|s| s.current.clone()))
            .unwrap_or_else(|| "the model".to_string());
        let (mut fits, mut size_unknown) = (Vec::new(), Vec::new());
        for name in served.map(|s| s.available).unwrap_or_default() {
            if name == model {
                continue;
            }
            match (sizes.get(&name), ceiling_gb) {
                (None, _) => size_unknown.push(name),
                (Some(size), Some(ceiling)) if *size <= ceiling => fits.push(name),
                // Known not to fit, or no ceiling to measure it against.
                (Some(_), _) => {}
            }
        }
        Some(MemoryShortfall {
            model_gb: refusal.model_gb.or_else(|| sizes.get(&model).copied()),
            model,
            ceiling_gb,
            fits,
            size_unknown,
            at: refusal.at,
        })
    }

    /// Records a refusal; a chat call that succeeded ends the one standing. An embedding call that succeeds says
    /// nothing about the chat model, so it ends none.
    fn observe<T>(&self, result: Result<T, ModelError>, chat: bool) -> Result<T, ModelError> {
        match &result {
            Err(ModelError::OutOfMemory { model, model_gb, ceiling_gb }) => {
                let mut state = self.state.lock().expect("watch lock");
                if let (Some(model), Some(size)) = (model, model_gb) {
                    state.sizes.insert(model.clone(), *size);
                }
                state.refusal = Some(Refusal {
                    model: model.clone(),
                    model_gb: *model_gb,
                    ceiling_gb: *ceiling_gb,
                    at: self.clock.now(),
                });
                tracing::warn!(
                    model_gb = model_gb.map(|gb| format!("{gb:.2}")),
                    ceiling_gb = ceiling_gb.map(|gb| format!("{gb:.2}")),
                    "the model server has no memory for the model"
                );
            }
            Ok(_) if chat => self.free(),
            _ => {}
        }
        result
    }

    fn free(&self) {
        let ended = self.state.lock().expect("watch lock").refusal.take().is_some();
        if ended {
            tracing::info!("the model server has memory for the model again");
            if let Some(hook) = self.on_freed.get() {
                hook();
            }
        }
    }
}

#[async_trait]
impl ModelGateway for MemoryWatch {
    async fn stream_reply(
        &self,
        context: &Context,
        on_delta: &(dyn for<'p> Fn(&'p str) + Send + Sync),
    ) -> Result<StreamedReply, ModelError> {
        self.observe(self.inner.stream_reply(context, on_delta).await, true)
    }

    async fn stream_turn(
        &self,
        context: &Context,
        tools: &[ModelTool],
        exchanges: &[ToolExchange],
        on_delta: &(dyn for<'p> Fn(&'p str) + Send + Sync),
    ) -> Result<ModelTurn, ModelError> {
        self.observe(self.inner.stream_turn(context, tools, exchanges, on_delta).await, true)
    }

    async fn extract(&self, prompt: &ExtractionPrompt) -> Result<ExtractionReply, ModelError> {
        let result = self.inner.extract(prompt).await;
        // Output that does not parse still came from a loaded model.
        if matches!(result, Err(ModelError::UnparseableExtraction)) {
            self.free();
            return result;
        }
        self.observe(result, true)
    }

    async fn summarize(&self, prompt: &ThreadSummaryPrompt) -> Result<String, ModelError> {
        self.observe(self.inner.summarize(prompt).await, true)
    }

    async fn choose_facts(&self, prompt: &ChoicePrompt) -> Result<String, ModelError> {
        // The user still waits for the reply after this call, so its success starts no waiting work: the reply's does.
        self.observe(self.inner.choose_facts(prompt).await, false)
    }

    async fn write_page(&self, prompt: &PagePrompt) -> Result<String, ModelError> {
        self.observe(self.inner.write_page(prompt).await, true)
    }

    async fn summarize_mail(&self, prompt: &MailPrompt) -> Result<String, ModelError> {
        self.observe(self.inner.summarize_mail(prompt).await, true)
    }

    async fn check_mail(&self, prompt: &MailPrompt) -> Result<VerdictReply, ModelError> {
        self.observe(self.inner.check_mail(prompt).await, true)
    }

    async fn draft_mail_reply(&self, prompt: &MailPrompt) -> Result<String, ModelError> {
        self.observe(self.inner.draft_mail_reply(prompt).await, true)
    }

    async fn propose_mail_act(&self, prompt: &MailPrompt) -> Result<MailProposal, ModelError> {
        self.observe(self.inner.propose_mail_act(prompt).await, true)
    }

    async fn summarize_round(&self, prompt: &RoundPrompt) -> Result<BriefReply, ModelError> {
        self.observe(self.inner.summarize_round(prompt).await, true)
    }

    async fn find_matters(&self, prompt: &MatterPrompt) -> Result<Vec<DraftMatter>, ModelError> {
        self.observe(self.inner.find_matters(prompt).await, true)
    }

    async fn models(&self) -> Result<ServedModels, ModelError> {
        self.inner.models().await
    }

    async fn model_sizes(&self) -> Result<Option<ModelSizes>, ModelError> {
        self.inner.model_sizes().await
    }

    /// Another model may fit where this one did not: the refusal no longer stands, and the waiting work tries again.
    async fn switch_model(&self, name: &str) -> Result<ModelSwitch, ModelError> {
        let switched = self.inner.switch_model(name).await?;
        if matches!(switched, ModelSwitch::Switched(_)) {
            self.free();
        }
        Ok(switched)
    }

    async fn embed_statements(&self, statements: &[String]) -> Result<Vec<Vec<f32>>, ModelError> {
        self.observe(self.inner.embed_statements(statements).await, false)
    }

    async fn embed_query(&self, query: &str) -> Result<Vec<f32>, ModelError> {
        self.observe(self.inner.embed_query(query).await, false)
    }
}

/// The background work a refusal leaves waiting: the pending Extractions and the turns of answered Approvals, the
/// pending Thread summaries, the Facts without an embedding, and the Notebook pages. The same work as at start
/// (ADR 0015), run again once memory frees.
pub struct Backlog {
    replies: Arc<ReplyService>,
    consolidation: ConsolidationService,
    backfill: EmbeddingBackfill,
    notebook: Arc<NotebookService>,
    running: AtomicBool,
}

impl Backlog {
    pub(super) fn new(
        replies: Arc<ReplyService>,
        consolidation: ConsolidationService,
        backfill: EmbeddingBackfill,
        notebook: Arc<NotebookService>,
    ) -> Self {
        Self { replies, consolidation, backfill, notebook, running: AtomicBool::new(false) }
    }

    /// The hook for [`MemoryWatch::on_freed`]. Weak: the watch is in the ports the backlog's services hold.
    pub(super) fn hook(backlog: &Arc<Self>) -> Hook {
        let backlog: Weak<Self> = Arc::downgrade(backlog);
        Arc::new(move || {
            if let Some(backlog) = backlog.upgrade() {
                backlog.run_in_background();
            }
        })
    }

    /// Runs the waiting work in the background, unless a run is under way.
    pub fn run_in_background(self: &Arc<Self>) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        let backlog = self.clone();
        tokio::spawn(async move {
            match backlog.replies.resume_pending_extractions() {
                Ok(queued) => tracing::debug!(queued, "queued the waiting Extractions again"),
                Err(e) => tracing::warn!(error = kind(&e), "reading the waiting Extractions failed"),
            }
            backlog.consolidation.write_pending_summaries().await;
            backlog.backfill.embed_missing().await;
            backlog.notebook.update().await;
            backlog.running.store(false, Ordering::SeqCst);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{ScriptedModel, SteppingClock};

    fn refused(model: &str, size: f64, ceiling: f64) -> ModelError {
        ModelError::OutOfMemory { model: Some(model.into()), model_gb: Some(size), ceiling_gb: Some(ceiling) }
    }

    fn watch(model: Arc<ScriptedModel>) -> MemoryWatch {
        MemoryWatch::new(model, Arc::new(SteppingClock::starting_at("2026-11-06T10:00:00Z".parse().unwrap())))
    }

    fn serve(model: &ScriptedModel, names: &[&str], current: &str) {
        model.serve(
            Ok(ServedModels {
                current: Some(current.into()),
                available: names.iter().map(|n| n.to_string()).collect(),
            }),
            true,
        );
    }

    #[tokio::test]
    async fn a_refusal_for_a_mail_summary_is_recorded_like_any_other_refusal() {
        let model = Arc::new(ScriptedModel::default());
        model.mail_summary(Err(refused("big", 15.0, 14.6)));
        let watch = watch(model);
        let prompt = MailPrompt { instruction: String::new(), mail: String::new() };

        assert!(matches!(watch.summarize_mail(&prompt).await, Err(ModelError::OutOfMemory { .. })));

        assert!(watch.refused());
    }

    #[tokio::test]
    async fn a_refusal_stands_until_a_chat_call_succeeds() {
        let model = Arc::new(ScriptedModel::default());
        model.summary(Err(refused("big", 15.0, 14.6)));
        model.summary(Ok("summary"));
        let watch = watch(model);
        let freed = Arc::new(AtomicBool::new(false));
        let flag = freed.clone();
        watch.on_freed(Arc::new(move || flag.store(true, Ordering::SeqCst)));
        let prompt = ThreadSummaryPrompt { instruction: String::new(), facts: String::new() };

        assert!(watch.summarize(&prompt).await.is_err());
        assert!(watch.refused());
        assert!(!freed.load(Ordering::SeqCst));

        assert!(watch.summarize(&prompt).await.is_ok());
        assert!(!watch.refused());
        assert!(freed.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn the_shortfall_offers_the_models_a_refusal_measured_under_the_ceiling() {
        let model = Arc::new(ScriptedModel::default());
        serve(&model, &["big", "small", "huge", "fresh"], "big");
        for (name, size) in [("small", 8.0), ("huge", 30.0), ("big", 15.0)] {
            model.summary(Err(refused(name, size, 14.6)));
        }
        let watch = watch(model);
        let prompt = ThreadSummaryPrompt { instruction: String::new(), facts: String::new() };
        for _ in 0..3 {
            let _ = watch.summarize(&prompt).await;
        }

        let shortfall = watch.shortfall().await.expect("a refusal stands");
        assert_eq!(shortfall.model, "big");
        assert_eq!((shortfall.model_gb, shortfall.ceiling_gb), (Some(15.0), Some(14.6)));
        assert_eq!(shortfall.fits, vec!["small".to_string()]);
        assert_eq!(shortfall.size_unknown, vec!["fresh".to_string()]);
    }

    #[tokio::test]
    async fn the_server_estimates_measure_models_no_refusal_named() {
        let model = Arc::new(ScriptedModel::default());
        serve(&model, &["big", "small", "huge"], "big");
        model.size_models(ModelSizes {
            ceiling_gb: Some(14.0),
            sizes: [("big".to_string(), 15.0), ("small".to_string(), 8.0), ("huge".to_string(), 20.0)].into(),
        });
        model.summary(Err(ModelError::OutOfMemory {
            model: Some("big".into()),
            model_gb: None,
            ceiling_gb: None,
        }));
        let watch = watch(model);
        let prompt = ThreadSummaryPrompt { instruction: String::new(), facts: String::new() };
        let _ = watch.summarize(&prompt).await;

        let shortfall = watch.shortfall().await.expect("a refusal stands");
        assert_eq!((shortfall.model_gb, shortfall.ceiling_gb), (Some(15.0), Some(14.0)));
        assert_eq!(shortfall.fits, vec!["small".to_string()]);
        assert!(shortfall.size_unknown.is_empty());
    }

    #[tokio::test]
    async fn switching_model_ends_the_refusal() {
        let model = Arc::new(ScriptedModel::default());
        serve(&model, &["big", "small"], "big");
        model.summary(Err(refused("big", 15.0, 14.6)));
        let watch = watch(model);
        let prompt = ThreadSummaryPrompt { instruction: String::new(), facts: String::new() };
        let _ = watch.summarize(&prompt).await;

        watch.switch_model("small").await.unwrap();

        assert!(!watch.refused());
        assert!(watch.shortfall().await.is_none());
    }
}
