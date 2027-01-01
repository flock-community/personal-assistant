//! The one way out of the machine (ADR 0002, ADR 0020): every model call goes through this adapter of the
//! ModelGateway port, to an OpenAI-compatible server (llama-server, ADR 0005, or oMLX). Its clients reach only the
//! origins of the configured model servers (ADR 0031); the egress test checks that no other module opens a connection.

mod endpoint;
mod wire;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use futures_util::StreamExt;
use pa_application::port::outbound::{
    BlockedCallLog, ModelError, ModelGateway, ModelSizes, ModelSwitch, ModelTurn, ServedModels, StreamedReply,
};
use pa_domain::connector::{ModelTool, ToolExchange};
use pa_domain::consolidation::ThreadSummaryPrompt;
use pa_domain::context::{Context, TokenCounter};
use pa_domain::extraction::{ExtractionPrompt, ExtractionReply};
use pa_domain::mail::{MailPrompt, MailProposal, VerdictReply};
use pa_domain::matter::{DraftMatter, MatterPrompt};
use pa_domain::model::Message;
use pa_domain::notebook::PagePrompt;
use pa_domain::recall::ChoicePrompt;
use pa_domain::round::{BriefReply, RoundPrompt};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue, WARNING};
use reqwest::{Response, StatusCode};

use super::egress::{Blocked, Egress, GuardedClient};

pub use endpoint::JsonEndpoint;
use wire::{
    ChatCompletionChunk, ChatCompletionResponse, ChatMessage, EmbeddingResponse, ModelListResponse, Timings,
    ToolCallFragments, Usage,
};

// Qwen3-Embedding embeds a query with a task instruction, and a Statement without one (ADR 0017).
const RECALL_TASK: &str = "Given what the user says in a conversation, retrieve the statements about the user's life that are relevant to it";

/// Which server answers. llama-server enforces the reply schema while sampling and, in router mode, serves every model
/// in its preset by name; oMLX serves models by name and falls back from schema enforcement with a Warning header
/// (ADR 0005, ADR 0024).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    LlamaCpp,
    Omlx,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelServer {
    pub engine: Engine,
    pub base_url: String,
    /// llama.cpp serves the embedding model from a second llama-server; oMLX serves it next to the chat model.
    pub embedding_base_url: String,
    /// The chat model to name in each request; a llama-server outside router mode ignores it.
    pub model: Option<String>,
    pub embedding_model: Option<String>,
    /// Sent as an Authorization: Bearer header when set.
    pub api_key: Option<String>,
    /// Qwen thinks before it answers by default: about 4 times the tokens and 10 times the wall time on a short reply.
    pub enable_thinking: bool,
}

pub struct ModelServerGateway {
    server: ModelServer,
    chat: GuardedClient,
    embeddings: GuardedClient,
    /// ADR 0024: oMLX and a llama-server router serve every model on disk, so a switch only changes the name the next
    /// request carries.
    model: RwLock<Option<String>>,
    /// Starts as `server.enable_thinking`; a Harness Setting changes it from the next reply on (ADR 0036).
    thinking: AtomicBool,
}

impl ModelServerGateway {
    /// A request to an origin other than the two servers' is not sent, and is recorded in `blocked`.
    pub fn new(server: ModelServer, blocked: Arc<dyn BlockedCallLog>) -> Result<Self, ModelError> {
        let headers = authorization(server.api_key.as_deref())?;
        let egress =
            Egress::allowing([server.base_url.as_str(), server.embedding_base_url.as_str()], blocked);
        let chat = egress
            .client(|builder| {
                builder
                    .default_headers(headers.clone())
                    .connect_timeout(Duration::from_secs(2))
                    .read_timeout(Duration::from_secs(120))
            })
            .map_err(|_| ModelError::Failed("could not build the HTTP client".into()))?;
        // Recall embeds its query before the reply, so a slow embedding server must not hold the reply for the read
        // timeout of the chat model (ADR 0017).
        let embeddings = egress
            .client(|builder| {
                builder
                    .default_headers(headers)
                    .connect_timeout(Duration::from_secs(2))
                    .timeout(Duration::from_secs(10))
            })
            .map_err(|_| ModelError::Failed("could not build the HTTP client".into()))?;
        let model = RwLock::new(server.model.clone());
        let thinking = AtomicBool::new(server.enable_thinking);
        Ok(Self { server, chat, embeddings, model, thinking })
    }

    pub fn set_thinking(&self, on: bool) {
        self.thinking.store(on, Ordering::Relaxed);
    }

    fn model(&self) -> Option<String> {
        self.model.read().expect("model lock").clone()
    }

    fn request<'a>(&self, messages: Vec<ChatMessage<'a>>, thinking: bool) -> wire::ChatCompletionRequest<'a> {
        wire::ChatCompletionRequest::new(self.model(), messages, thinking)
    }

    /// The ids of the models the server serves, in its order.
    async fn model_ids(&self) -> Result<Vec<String>, ModelError> {
        let response = self
            .embeddings
            .get(format!("{}/v1/models", self.server.base_url.trim_end_matches('/')))
            .map_err(|e| self.blocked(&e))?
            .send()
            .await
            .map_err(|e| self.unreachable(&e))?;
        if !response.status().is_success() {
            return Err(ModelError::Failed(format!(
                "{} replied {}",
                self.name(),
                response.status().as_u16()
            )));
        }
        let list: ModelListResponse = response.json().await.map_err(|_| self.malformed())?;
        Ok(list.data.into_iter().map(|m| m.id).collect())
    }

    async fn chat_models(&self) -> Result<Vec<String>, ModelError> {
        let embedding = self.server.embedding_model.as_deref();
        Ok(self.model_ids().await?.into_iter().filter(|id| Some(id.as_str()) != embedding).collect())
    }

    fn name(&self) -> &'static str {
        match self.server.engine {
            Engine::LlamaCpp => "llama-server",
            Engine::Omlx => "oMLX",
        }
    }

    async fn post_chat(&self, body: &wire::ChatCompletionRequest<'_>) -> Result<Response, ModelError> {
        let response = self
            .chat
            .post(format!("{}/v1/chat/completions", self.server.base_url.trim_end_matches('/')))
            .map_err(|e| self.blocked(&e))?
            .json(body)
            .send()
            .await
            .map_err(|e| self.unreachable(&e))?;
        if response.status() == StatusCode::INSUFFICIENT_STORAGE {
            return Err(out_of_memory(self.model(), response).await);
        }
        // Threat model, logging requirement 1: the status only, a body can carry model output.
        if !response.status().is_success() {
            return Err(ModelError::Failed(format!(
                "{} replied {}",
                self.name(),
                response.status().as_u16()
            )));
        }
        self.check_no_warning(response.headers())?;
        Ok(response)
    }

    async fn complete(
        &self,
        body: &wire::ChatCompletionRequest<'_>,
        call: &str,
    ) -> Result<String, ModelError> {
        let response: ChatCompletionResponse =
            self.post_chat(body).await?.json().await.map_err(|_| self.malformed())?;
        self.log_usage(call, response.usage.as_ref(), response.timings.as_ref());
        response
            .first_content()
            .ok_or_else(|| ModelError::Failed(format!("{} replied without choices", self.name())))
    }

    async fn embed(&self, input: Vec<String>) -> Result<Vec<Vec<f32>>, ModelError> {
        if input.is_empty() {
            return Ok(Vec::new());
        }
        let count = input.len();
        let response = self
            .embeddings
            .post(format!("{}/v1/embeddings", self.server.embedding_base_url.trim_end_matches('/')))
            .map_err(|e| self.blocked(&e))?
            .json(&wire::EmbeddingRequest { model: self.server.embedding_model.as_deref(), input })
            .send()
            .await
            .map_err(|e| self.unreachable(&e))?;
        if response.status() == StatusCode::INSUFFICIENT_STORAGE {
            return Err(out_of_memory(self.server.embedding_model.clone(), response).await);
        }
        if !response.status().is_success() {
            return Err(ModelError::Failed(format!(
                "the embedding server replied {}",
                response.status().as_u16()
            )));
        }
        let mut data = response.json::<EmbeddingResponse>().await.map_err(|_| self.malformed())?.data;
        if data.len() != count {
            return Err(ModelError::Failed(format!(
                "the embedding server returned {} embeddings for {count} inputs",
                data.len()
            )));
        }
        data.sort_by_key(|datum| datum.index);
        Ok(data.into_iter().map(|datum| datum.embedding).collect())
    }

    // ADR 0005: a Warning header means oMLX fell back from schema enforcement to a prompt instruction.
    fn check_no_warning(&self, headers: &HeaderMap) -> Result<(), ModelError> {
        if self.server.engine == Engine::Omlx && headers.contains_key(WARNING) {
            return Err(ModelError::Failed("oMLX replied with a Warning header".into()));
        }
        Ok(())
    }

    fn unreachable(&self, error: &reqwest::Error) -> ModelError {
        let cause = if error.is_timeout() {
            "timed out"
        } else if error.is_connect() {
            "refused the connection"
        } else {
            "failed"
        };
        ModelError::Failed(format!("{} {cause}", self.name()))
    }

    fn blocked(&self, blocked: &Blocked) -> ModelError {
        ModelError::Failed(format!("{} was not called: {blocked}", self.name()))
    }

    fn malformed(&self) -> ModelError {
        ModelError::Failed(format!("{} sent a response this client cannot read", self.name()))
    }

    // Threat model, logging requirement 1: counts and timings only.
    fn log_usage(&self, call: &str, usage: Option<&Usage>, timings: Option<&Timings>) {
        tracing::debug!(
            server = self.name(),
            call,
            prompt_tokens = usage.and_then(|u| u.prompt_tokens),
            reused_tokens = usage.and_then(|u| u.cached_tokens()).or(timings.and_then(|t| t.cache_n)),
            processed_tokens = timings.and_then(|t| t.prompt_n),
            prompt_ms = timings.and_then(|t| t.prompt_ms),
            "model prompt"
        );
    }
}

/// When a streamed turn generated its first and last token, for a server that sends no timings of its own.
#[derive(Default)]
struct Generated {
    first: Option<Instant>,
    last: Option<Instant>,
    events: usize,
}

impl Generated {
    fn event(&mut self, at: Instant) {
        self.first.get_or_insert(at);
        self.last = Some(at);
        self.events += 1;
    }

    // The first token ends the prompt processing, so the rate counts the tokens after it over the time after it. A
    // server that reports no count sends one token per event.
    fn rate(&self, completion_tokens: Option<usize>) -> Option<f64> {
        let seconds = self.last?.duration_since(self.first?).as_secs_f64();
        let after_first = completion_tokens.unwrap_or(self.events).checked_sub(1)?;
        (seconds > 0.0 && after_first > 0).then_some(after_first as f64 / seconds)
    }
}

/// The longest 507 body read for its figures; oMLX's is one sentence.
const MAX_REFUSAL_BODY: usize = 4_096;

/// oMLX answers 507 when the model does not fit in the memory it can free (ADR 0052). The two sizes are read from its
/// body and the text is dropped: threat model, logging requirement 1 still holds, as a number carries no model output.
async fn out_of_memory(model: Option<String>, response: Response) -> ModelError {
    let body = response.bytes().await.unwrap_or_default();
    let body = String::from_utf8_lossy(&body[..body.len().min(MAX_REFUSAL_BODY)]);
    let (model_gb, ceiling_gb) = memory_figures(&body);
    ModelError::OutOfMemory { model, model_gb, ceiling_gb }
}

/// The first two sizes written as `(<number>GB)`: the model's, then the ceiling it does not fit under, as oMLX words
/// it: "Model 'x' (15.00GB) does not fit under the dynamic memory ceiling (14.64GB). ..."
fn memory_figures(body: &str) -> (Option<f64>, Option<f64>) {
    let mut sizes = body.split('(').skip(1).filter_map(|after| {
        let inside = after.split_once(')')?.0.trim();
        let number = inside.strip_suffix("GB")?.trim();
        number.parse::<f64>().ok().filter(|gb| gb.is_finite() && *gb >= 0.0)
    });
    (sizes.next(), sizes.next())
}

fn authorization(api_key: Option<&str>) -> Result<HeaderMap, ModelError> {
    let mut headers = HeaderMap::new();
    if let Some(key) = api_key.filter(|key| !key.trim().is_empty()) {
        let mut value = HeaderValue::from_str(&format!("Bearer {key}"))
            .map_err(|_| ModelError::Failed("the API key is not a valid header value".into()))?;
        value.set_sensitive(true);
        headers.insert(AUTHORIZATION, value);
    }
    Ok(headers)
}

fn conversation(context: &Context) -> Vec<ChatMessage<'_>> {
    let mut messages = vec![ChatMessage::text("system", &context.system)];
    for message in &context.messages {
        match message {
            Message::User(m) => {
                let media = m
                    .attachments
                    .iter()
                    .filter_map(|a| Some((a, context.media.get(&a.id)?)))
                    .flat_map(|(a, files)| {
                        files.iter().filter_map(|bytes| wire::Part::media(a.kind, &a.media_type, bytes))
                    })
                    .collect();
                messages.push(ChatMessage::with_media(&m.text, media));
            }
            Message::Assistant(m) => messages.push(ChatMessage::text("assistant", &m.text)),
            Message::Exchange(m) => messages.extend(ChatMessage::exchange(&m.exchange)),
        }
    }
    messages
}

#[async_trait]
impl ModelGateway for ModelServerGateway {
    async fn stream_reply(
        &self,
        context: &Context,
        on_delta: &(dyn for<'p> Fn(&'p str) + Send + Sync),
    ) -> Result<StreamedReply, ModelError> {
        match self.stream_turn(context, &[], &[], on_delta).await? {
            ModelTurn::Reply(reply) => Ok(reply),
            ModelTurn::ToolRequest { .. } => {
                Err(ModelError::Failed(format!("{} asked for a tool that was not offered", self.name())))
            }
        }
    }

    async fn stream_turn(
        &self,
        context: &Context,
        tools: &[ModelTool],
        exchanges: &[ToolExchange],
        on_delta: &(dyn for<'p> Fn(&'p str) + Send + Sync),
    ) -> Result<ModelTurn, ModelError> {
        let mut messages = conversation(context);
        messages.extend(exchanges.iter().flat_map(ChatMessage::exchange));
        let body = self.request(messages, self.thinking.load(Ordering::Relaxed)).streamed().with_tools(tools);
        let response = self.post_chat(&body).await?;
        let event_stream = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("text/event-stream"));
        if !event_stream {
            // A server that ignores `stream` answers with one JSON body: one piece.
            let whole: ChatCompletionResponse = response.json().await.map_err(|_| self.malformed())?;
            if let Some((call, ignored_calls)) = whole.first_call() {
                return Ok(ModelTurn::ToolRequest { call, ignored_calls });
            }
            let text = whole
                .first_content()
                .ok_or_else(|| ModelError::Failed(format!("{} replied without choices", self.name())))?;
            on_delta(&text);
            self.log_usage("reply", whole.usage.as_ref(), whole.timings.as_ref());
            return Ok(ModelTurn::Reply(StreamedReply {
                text,
                prompt_tokens: whole.usage.as_ref().and_then(|u| u.prompt_tokens),
                completion_tokens: whole.usage.as_ref().and_then(|u| u.completion_tokens),
                decode_rate: whole.timings.as_ref().and_then(Timings::decode_rate),
            }));
        }

        let mut text = String::new();
        let mut usage: Option<Usage> = None;
        let mut timings: Option<Timings> = None;
        let mut finished = false;
        let mut generated = Generated::default();
        let mut calls = ToolCallFragments::default();
        let mut buffer: Vec<u8> = Vec::new();
        let mut bytes = response.bytes_stream();
        let mut handle_line = |line: &[u8]| -> Result<(), ModelError> {
            let Some(data) = line.strip_prefix(b"data:") else { return Ok(()) };
            let data = String::from_utf8_lossy(data);
            let data = data.trim();
            if data.is_empty() {
                return Ok(());
            }
            if data == "[DONE]" {
                finished = true;
                return Ok(());
            }
            let chunk: ChatCompletionChunk = serde_json::from_str(data).map_err(|_| self.malformed())?;
            // Not the error itself: it can quote the prompt.
            if chunk.error.is_some() {
                return Err(ModelError::Failed(format!("{} sent an error event mid-stream", self.name())));
            }
            if chunk.usage.is_some() {
                usage = chunk.usage;
            }
            if chunk.timings.is_some() {
                timings = chunk.timings;
            }
            if let Some(choice) = chunk.choices.into_iter().next() {
                if choice.finish_reason.is_some() {
                    finished = true;
                }
                if let Some(delta) = choice.delta {
                    if delta.generated() {
                        generated.event(Instant::now());
                    }
                    for fragment in delta.tool_calls.into_iter().flatten() {
                        calls.add(fragment);
                    }
                    if let Some(piece) = delta.content.filter(|p| !p.is_empty()) {
                        text.push_str(&piece);
                        on_delta(&piece);
                    }
                }
            }
            Ok(())
        };
        while let Some(next) = bytes.next().await {
            let next = next.map_err(|e| self.unreachable(&e))?;
            buffer.extend_from_slice(&next);
            while let Some(end) = buffer.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buffer.drain(..=end).collect();
                handle_line(line.trim_ascii_end())?;
            }
        }
        handle_line(buffer.trim_ascii_end())?;
        // A stream cut off before its end is a failed reply, not a short one: it is not stored.
        if !finished {
            return Err(ModelError::Failed(format!(
                "{} ended the stream before the reply was finished",
                self.name()
            )));
        }
        self.log_usage("reply", usage.as_ref(), timings.as_ref());
        if let Some((call, ignored_calls)) = calls.first() {
            return Ok(ModelTurn::ToolRequest { call, ignored_calls });
        }
        Ok(ModelTurn::Reply(StreamedReply {
            text,
            prompt_tokens: usage.as_ref().and_then(|u| u.prompt_tokens),
            completion_tokens: usage.as_ref().and_then(|u| u.completion_tokens),
            decode_rate: timings
                .as_ref()
                .and_then(Timings::decode_rate)
                .or_else(|| generated.rate(usage.as_ref().and_then(|u| u.completion_tokens))),
        }))
    }

    async fn extract(&self, prompt: &ExtractionPrompt) -> Result<ExtractionReply, ModelError> {
        let mut messages = conversation(&prompt.conversation);
        messages.push(ChatMessage::text("assistant", &prompt.reply));
        messages.push(ChatMessage::text("user", &prompt.instruction));
        // Extraction is a copy task; thinking adds latency to every turn and no accuracy we measured.
        let body = self.request(messages, false).with_extraction_format();
        let content = self.complete(&body, "extraction").await?;
        wire::parse_extraction(&content)
    }

    async fn summarize(&self, prompt: &ThreadSummaryPrompt) -> Result<String, ModelError> {
        let messages =
            vec![ChatMessage::text("system", &prompt.instruction), ChatMessage::text("user", &prompt.facts)];
        self.complete(&self.request(messages, false), "summary").await
    }

    async fn choose_facts(&self, prompt: &ChoicePrompt) -> Result<String, ModelError> {
        let messages =
            vec![ChatMessage::text("system", &prompt.instruction), ChatMessage::text("user", &prompt.input)];
        self.complete(&self.request(messages, false).greedy(), "fact choice").await
    }

    async fn write_page(&self, prompt: &PagePrompt) -> Result<String, ModelError> {
        let messages =
            vec![ChatMessage::text("system", &prompt.instruction), ChatMessage::text("user", &prompt.input)];
        self.complete(&self.request(messages, false), "notebook page").await
    }

    async fn summarize_mail(&self, prompt: &MailPrompt) -> Result<String, ModelError> {
        let messages =
            vec![ChatMessage::text("system", &prompt.instruction), ChatMessage::text("user", &prompt.mail)];
        self.complete(&self.request(messages, false), "mail summary").await
    }

    async fn check_mail(&self, prompt: &MailPrompt) -> Result<VerdictReply, ModelError> {
        let messages =
            vec![ChatMessage::text("system", &prompt.instruction), ChatMessage::text("user", &prompt.mail)];
        let body = self.request(messages, false).with_verdict_format();
        wire::parse_verdict(&self.complete(&body, "mail verdict").await?)
    }

    async fn draft_mail_reply(&self, prompt: &MailPrompt) -> Result<String, ModelError> {
        let messages =
            vec![ChatMessage::text("system", &prompt.instruction), ChatMessage::text("user", &prompt.mail)];
        self.complete(&self.request(messages, false), "mail reply").await
    }

    async fn propose_mail_act(&self, prompt: &MailPrompt) -> Result<MailProposal, ModelError> {
        let messages =
            vec![ChatMessage::text("system", &prompt.instruction), ChatMessage::text("user", &prompt.mail)];
        let body = self.request(messages, false).with_proposal_format();
        wire::parse_proposal(&self.complete(&body, "mail proposal").await?)
    }

    async fn summarize_round(&self, prompt: &RoundPrompt) -> Result<BriefReply, ModelError> {
        let messages =
            vec![ChatMessage::text("system", &prompt.instruction), ChatMessage::text("user", &prompt.input)];
        let body = self.request(messages, false).with_round_format();
        wire::parse_round(&self.complete(&body, "round").await?)
    }

    async fn find_matters(&self, prompt: &MatterPrompt) -> Result<Vec<DraftMatter>, ModelError> {
        let messages =
            vec![ChatMessage::text("system", &prompt.instruction), ChatMessage::text("user", &prompt.input)];
        let body = self.request(messages, false).with_matters_format();
        wire::parse_matters(&self.complete(&body, "matters").await?)
    }

    async fn models(&self) -> Result<ServedModels, ModelError> {
        let available = self.chat_models().await?;
        // A llama-server outside router mode lists only the model it started with and ignores the name (ADR 0024).
        if self.server.engine == Engine::LlamaCpp && available.len() < 2 {
            return Ok(ServedModels { current: available.first().cloned(), available });
        }
        Ok(ServedModels { current: self.model(), available })
    }

    async fn switch_model(&self, name: &str) -> Result<ModelSwitch, ModelError> {
        let available = self.chat_models().await?;
        if !available.iter().any(|model| model == name) {
            if self.server.engine == Engine::LlamaCpp && available.len() < 2 {
                return Ok(ModelSwitch::Fixed);
            }
            return Ok(ModelSwitch::NotServed(ServedModels { current: self.model(), available }));
        }
        *self.model.write().expect("model lock") = Some(name.to_string());
        Ok(ModelSwitch::Switched(ServedModels { current: Some(name.to_string()), available }))
    }

    /// oMLX estimates each model's size, and the ceiling it must fit under, without loading one (ADR 0052).
    async fn model_sizes(&self) -> Result<Option<ModelSizes>, ModelError> {
        if self.server.engine != Engine::Omlx {
            return Ok(None);
        }
        let response = self
            .embeddings
            .get(format!("{}/v1/models/status", self.server.base_url.trim_end_matches('/')))
            .map_err(|e| self.blocked(&e))?
            .send()
            .await
            .map_err(|e| self.unreachable(&e))?;
        if !response.status().is_success() {
            return Err(ModelError::Failed(format!(
                "{} replied {}",
                self.name(),
                response.status().as_u16()
            )));
        }
        let status: wire::ModelStatusResponse = response.json().await.map_err(|_| self.malformed())?;
        Ok(Some(status.sizes()))
    }

    async fn embed_statements(&self, statements: &[String]) -> Result<Vec<Vec<f32>>, ModelError> {
        self.embed(statements.to_vec()).await
    }

    async fn embed_query(&self, query: &str) -> Result<Vec<f32>, ModelError> {
        let mut embeddings = self.embed(vec![format!("Instruct: {RECALL_TASK}\nQuery:{query}")]).await?;
        embeddings
            .pop()
            .ok_or_else(|| ModelError::Failed("the embedding server returned no embedding".into()))
    }
}

/// About 3.5 characters per token, counted in UTF-16 units as the budgets were calibrated; it overcounts English,
/// which keeps prompts inside the window.
pub struct EstimatedTokenCounter;

impl TokenCounter for EstimatedTokenCounter {
    fn count(&self, text: &str) -> usize {
        (text.encode_utf16().count() * 2).div_ceil(7)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{Generated, memory_figures};

    #[test]
    fn the_gateway_rate_counts_the_tokens_after_the_first_over_the_time_after_it() {
        let start = Instant::now();
        let mut generated = Generated::default();
        for i in 0..5 {
            generated.event(start + Duration::from_millis(250 * i));
        }
        assert_eq!(generated.rate(None), Some(4.0));
        assert_eq!(generated.rate(Some(9)), Some(8.0));
    }

    #[test]
    fn a_turn_of_one_token_or_none_has_no_gateway_rate() {
        let mut generated = Generated::default();
        assert_eq!(generated.rate(Some(3)), None);
        generated.event(Instant::now());
        assert_eq!(generated.rate(Some(1)), None);
    }

    #[test]
    fn the_sizes_are_read_from_omlx_refusal() {
        let body = r#"{"error":{"message":"Model 'gemma-4-26b-a4b-it-4bit' (15.00GB) does not fit under the dynamic memory ceiling (14.64GB). Close other apps to free RAM (static cap is 26.00GB but only 14.62GB is reclaimable right now), raise memory_guard_tier (safe -> balanced -> aggressive), or use a smaller model."}}"#;
        assert_eq!(memory_figures(body), (Some(15.0), Some(14.64)));
    }

    #[test]
    fn a_refusal_without_sizes_gives_none() {
        assert_eq!(memory_figures("out of memory (try later)"), (None, None));
        assert_eq!(memory_figures(""), (None, None));
    }
}
