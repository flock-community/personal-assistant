//! The OpenAI-compatible wire format the model servers speak.

use std::iter;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use pa_application::port::outbound::ModelError;
use pa_domain::attachment::{AttachmentKind, image_type};
use pa_domain::connector::{ModelTool, ToolCall, ToolExchange};
use pa_domain::extraction::{Correction, ExtractedConstraint, ExtractedStatement, ExtractionReply};
use pa_domain::mail::{MailProposal, ProposedAct, VerdictReply, task_title};
use pa_domain::matter::{DraftMatter, DraftOption};
use pa_domain::round::BriefReply;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A message's content: text, or text and the images and videos after it (ADR 0059).
#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum Content<'a> {
    Text(&'a str),
    Parts(Vec<Part<'a>>),
}

/// A content part in the OpenAI shape that llama-server, oMLX and vLLM read: a media file is a data URL. `video_url`
/// is the part vLLM and the Qwen-VL servers take for a video.
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum Part<'a> {
    Text { text: &'a str },
    ImageUrl { image_url: DataUrl },
    VideoUrl { video_url: DataUrl },
}

#[derive(Serialize)]
pub(super) struct DataUrl {
    pub url: String,
}

impl Part<'_> {
    pub fn media(kind: AttachmentKind, media_type: &str, bytes: &[u8]) -> Option<Self> {
        let url =
            |media_type| DataUrl { url: format!("data:{media_type};base64,{}", STANDARD.encode(bytes)) };
        match kind {
            AttachmentKind::Image => Some(Part::ImageUrl { image_url: url(media_type) }),
            AttachmentKind::Video => Some(Part::VideoUrl { video_url: url(media_type) }),
            AttachmentKind::Document => Some(Part::ImageUrl { image_url: url(image_type(bytes)?) }),
            AttachmentKind::File => None,
        }
    }
}

/// An assistant message that asks for a tool has no content, and a tool message answers one call by its id.
#[derive(Serialize)]
pub(super) struct ChatMessage<'a> {
    pub role: &'static str,
    pub content: Option<Content<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<WireToolCall<'a>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<&'a str>,
}

impl<'a> ChatMessage<'a> {
    pub fn text(role: &'static str, content: &'a str) -> Self {
        Self { role, content: Some(Content::Text(content)), tool_calls: None, tool_call_id: None }
    }

    /// A user message with its images and videos after its text.
    pub fn with_media(content: &'a str, media: Vec<Part<'a>>) -> Self {
        if media.is_empty() {
            return Self::text("user", content);
        }
        let parts = iter::once(Part::Text { text: content }).chain(media).collect();
        Self { role: "user", content: Some(Content::Parts(parts)), tool_calls: None, tool_call_id: None }
    }

    /// A Connector exchange is the call the model made and the tool message that answered it.
    pub fn exchange(exchange: &'a ToolExchange) -> [Self; 2] {
        let call = &exchange.call;
        [
            Self {
                role: "assistant",
                content: None,
                tool_calls: Some(vec![WireToolCall {
                    id: &call.id,
                    kind: "function",
                    function: WireFunction { name: &call.name, arguments: &call.arguments },
                }]),
                tool_call_id: None,
            },
            Self {
                role: "tool",
                content: Some(Content::Text(&exchange.result)),
                tool_calls: None,
                tool_call_id: Some(&call.id),
            },
        ]
    }
}

#[derive(Serialize)]
pub(super) struct WireToolCall<'a> {
    id: &'a str,
    #[serde(rename = "type")]
    kind: &'static str,
    function: WireFunction<'a>,
}

#[derive(Serialize)]
struct WireFunction<'a> {
    name: &'a str,
    arguments: &'a str,
}

#[derive(Serialize)]
struct ChatTemplateKwargs {
    enable_thinking: bool,
}

#[derive(Serialize)]
struct StreamOptions {
    include_usage: bool,
}

#[derive(Serialize)]
pub(super) struct ChatCompletionRequest<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    messages: Vec<ChatMessage<'a>>,
    chat_template_kwargs: ChatTemplateKwargs,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_format: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stream: Option<bool>,
    // include_usage: the last event carries the token counts the meters show.
    #[serde(skip_serializing_if = "Option::is_none")]
    stream_options: Option<StreamOptions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f64>,
}

impl<'a> ChatCompletionRequest<'a> {
    pub fn new(model: Option<String>, messages: Vec<ChatMessage<'a>>, enable_thinking: bool) -> Self {
        Self {
            model,
            messages,
            chat_template_kwargs: ChatTemplateKwargs { enable_thinking },
            response_format: None,
            stream: None,
            stream_options: None,
            tools: None,
            temperature: None,
        }
    }

    /// The most probable answer each time, for a choice rather than a text.
    pub fn greedy(self) -> Self {
        Self { temperature: Some(0.0), ..self }
    }

    pub fn with_tools(self, tools: &[ModelTool]) -> Self {
        if tools.is_empty() {
            return self;
        }
        let definitions = tools
            .iter()
            .map(|tool| {
                let parameters: Value = serde_json::from_str(&tool.parameters_schema).unwrap_or_else(|_| json!({}));
                json!({
                    "type": "function",
                    "function": { "name": tool.name, "description": tool.description, "parameters": parameters },
                })
            })
            .collect();
        Self { tools: Some(definitions), ..self }
    }

    pub fn streamed(self) -> Self {
        Self { stream: Some(true), stream_options: Some(StreamOptions { include_usage: true }), ..self }
    }

    pub fn with_extraction_format(self) -> Self {
        Self { response_format: Some(extraction_format()), ..self }
    }

    pub fn with_verdict_format(self) -> Self {
        Self { response_format: Some(verdict_format()), ..self }
    }

    pub fn with_proposal_format(self) -> Self {
        Self { response_format: Some(proposal_format()), ..self }
    }

    pub fn with_matters_format(self) -> Self {
        Self { response_format: Some(matters_format()), ..self }
    }

    pub fn with_round_format(self) -> Self {
        Self { response_format: Some(round_format()), ..self }
    }
}

fn object(properties: &[(&str, Value)]) -> Value {
    let map: serde_json::Map<String, Value> =
        properties.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect();
    json!({
        "type": "object",
        "properties": map,
        "required": properties.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
        "additionalProperties": false,
    })
}

fn array(items: Value) -> Value {
    json!({ "type": "array", "items": items })
}

/// The reason comes before the two answers it supports: field order is generation order.
pub(super) fn verdict_format() -> Value {
    json!({
        "type": "json_schema",
        "json_schema": {
            "name": "verdict",
            "strict": true,
            "schema": object(&[
                ("reason", json!({ "type": "string" })),
                ("spamOrPhishing", json!({ "type": "boolean" })),
                ("assistantInstructions", json!({ "type": "boolean" })),
            ]),
        },
    })
}

/// The reason comes before the act it supports, and the act before the title and day that only a task has: field order
/// is generation order.
pub(super) fn proposal_format() -> Value {
    json!({
        "type": "json_schema",
        "json_schema": {
            "name": "mail_proposal",
            "strict": true,
            "schema": object(&[
                ("reason", json!({ "type": "string" })),
                ("act", json!({ "type": "string", "enum": ["archive", "reply", "task", "keep", "inform"] })),
                ("title", json!({ "type": "string" })),
                ("due", json!({ "type": "string" })),
            ]),
        },
    })
}

/// One string: the Latest developments of a Round (ADR 0040). The domain cuts it to its cap.
pub(super) fn round_format() -> Value {
    json!({
        "type": "json_schema",
        "json_schema": {
            "name": "round_brief",
            "strict": true,
            "schema": object(&[("brief", json!({ "type": "string" }))]),
        },
    })
}

/// The Matters of a sweep (ADR 0102). The items and the context come first, so the question and the options are written
/// from them, and the recommendation comes after the options.
pub(super) fn matters_format() -> Value {
    let string = json!({ "type": "string" });
    let integer = json!({ "type": "integer" });
    let act = json!({
        "type": "string",
        "enum": ["none", "write_message", "plan_event", "create_task", "complete_task", "postpone_task"],
    });
    let option = object(&[
        ("label", string.clone()),
        ("consequence", string.clone()),
        ("act", act),
        ("days", integer.clone()),
    ]);
    let matter = object(&[
        ("items", array(integer.clone())),
        ("language", string.clone()),
        ("repeats", integer.clone()),
        ("news", string.clone()),
        ("context", string.clone()),
        ("title", string.clone()),
        ("waiting_for", string.clone()),
        ("options", array(option)),
        ("recommended", integer),
        ("reason", string),
    ]);
    // A word on every item comes before the list. A model that starts with the list tends to answer that it is empty.
    let check = object(&[
        ("item", json!({ "type": "integer" })),
        ("open", json!({ "type": "string" })),
        ("needs", json!({ "type": "string", "enum": ["choice", "someone", "nothing"] })),
    ]);
    let answer = object(&[("checks", array(check)), ("matters", array(matter))]);
    json!({
        "type": "json_schema",
        "json_schema": { "name": "matters", "strict": true, "schema": answer },
    })
}

/// Field order is generation order under strict schema enforcement (ADR 0005): a language precedes the text it
/// governs. The Session language precedes the statements, and each statement names the language of its own Message
/// before its text, so one batch can mix languages.
pub(super) fn extraction_format() -> Value {
    let string = json!({ "type": "string" });
    let integer = json!({ "type": "integer" });
    let boolean = json!({ "type": "boolean" });
    json!({
        "type": "json_schema",
        "json_schema": {
            "name": "extraction",
            "strict": true,
            "schema": object(&[
                ("thread", string.clone()),
                ("intent", string.clone()),
                ("title", string.clone()),
                ("language", string.clone()),
                ("statements", array(object(&[
                    ("message", integer.clone()),
                    ("language", string.clone()),
                    ("text", string.clone()),
                    ("about", string.clone()),
                    ("sameAs", string.clone()),
                    ("preference", boolean.clone()),
                    ("term", boolean.clone()),
                    ("backstory", boolean),
                ]))),
                ("supersedes", array(integer.clone())),
                ("corrects", array(object(&[("fact", integer.clone()), ("statement", string.clone())]))),
                ("constraints", array(object(&[("message", integer.clone()), ("text", string.clone())]))),
                ("retracted", array(integer)),
                ("decisions", array(string.clone())),
                ("openQuestions", array(string)),
            ]),
        },
    })
}

/// The server's own responses carry fields this client does not read; they are ignored.
#[derive(Deserialize)]
pub(super) struct ChatCompletionResponse {
    #[serde(default)]
    choices: Vec<Choice>,
    pub usage: Option<Usage>,
    pub timings: Option<Timings>,
}

impl ChatCompletionResponse {
    pub fn first_content(&self) -> Option<String> {
        self.choices.first().and_then(|c| c.message.as_ref()).and_then(|m| m.content.clone())
    }

    /// The first call the model asked for, and how many more it asked for.
    pub fn first_call(&self) -> Option<(ToolCall, usize)> {
        let calls = self.choices.first()?.message.as_ref()?.tool_calls.as_ref()?;
        let first = calls.first()?;
        let arguments = first.function.arguments.clone().unwrap_or_default();
        Some((
            ToolCall {
                id: first.id.clone().unwrap_or_else(|| "call_0".into()),
                name: first.function.name.clone().unwrap_or_default(),
                arguments: if arguments.trim().is_empty() { "{}".into() } else { arguments },
            },
            calls.len() - 1,
        ))
    }
}

#[derive(Deserialize)]
struct Choice {
    message: Option<ResponseMessage>,
}

#[derive(Deserialize)]
struct ResponseMessage {
    content: Option<String>,
    tool_calls: Option<Vec<ToolCallDelta>>,
}

/// `usage` is the OpenAI field; `timings` is llama-server's own. Both report how much of the prompt the engine took
/// from its prefix cache.
#[derive(Clone, Deserialize)]
pub(super) struct Usage {
    pub prompt_tokens: Option<usize>,
    pub completion_tokens: Option<usize>,
    prompt_tokens_details: Option<PromptTokensDetails>,
}

impl Usage {
    pub fn cached_tokens(&self) -> Option<usize> {
        self.prompt_tokens_details.as_ref().and_then(|d| d.cached_tokens)
    }
}

#[derive(Clone, Deserialize)]
struct PromptTokensDetails {
    cached_tokens: Option<usize>,
}

#[derive(Clone, Deserialize)]
pub(super) struct Timings {
    pub prompt_n: Option<usize>,
    pub cache_n: Option<usize>,
    pub prompt_ms: Option<f64>,
    pub predicted_n: Option<usize>,
    pub predicted_ms: Option<f64>,
}

impl Timings {
    /// llama-server's own decode speed: the tokens it generated over the time it spent generating them.
    pub fn decode_rate(&self) -> Option<f64> {
        let tokens = self.predicted_n? as f64;
        let ms = self.predicted_ms.filter(|ms| *ms > 0.0)?;
        (tokens > 0.0).then_some(tokens * 1000.0 / ms)
    }
}

/// One server-sent event of a streamed completion. The last events carry the usage and, from llama-server, timings.
#[derive(Deserialize)]
pub(super) struct ChatCompletionChunk {
    #[serde(default)]
    pub choices: Vec<ChunkChoice>,
    pub usage: Option<Usage>,
    pub timings: Option<Timings>,
    pub error: Option<Value>,
}

#[derive(Deserialize)]
pub(super) struct ChunkChoice {
    pub delta: Option<Delta>,
    pub finish_reason: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Delta {
    pub content: Option<String>,
    pub reasoning_content: Option<String>,
    pub reasoning: Option<String>,
    pub tool_calls: Option<Vec<ToolCallDelta>>,
}

impl Delta {
    /// Whether the model generated anything in this event: text, thinking or a piece of a call.
    pub fn generated(&self) -> bool {
        [&self.content, &self.reasoning_content, &self.reasoning].into_iter().flatten().any(|t| !t.is_empty())
            || self.tool_calls.as_ref().is_some_and(|c| !c.is_empty())
    }
}

/// A fragment of a call the model writes: the calls of a reply are told apart by `index`, and the arguments arrive
/// in pieces.
#[derive(Deserialize)]
pub(super) struct ToolCallDelta {
    #[serde(default)]
    pub index: usize,
    pub id: Option<String>,
    #[serde(default)]
    pub function: FunctionDelta,
}

#[derive(Default, Deserialize)]
pub(super) struct FunctionDelta {
    pub name: Option<String>,
    pub arguments: Option<String>,
}

/// A call being put together: its id, name and arguments so far.
type Partial = (Option<String>, String, String);

/// The calls of one streamed reply, put together from their fragments. Only the first is kept.
#[derive(Default)]
pub(super) struct ToolCallFragments {
    partials: std::collections::BTreeMap<usize, Partial>,
}

impl ToolCallFragments {
    pub fn add(&mut self, delta: ToolCallDelta) {
        let partial = self.partials.entry(delta.index).or_default();
        if delta.id.is_some() {
            partial.0 = delta.id;
        }
        partial.1.push_str(delta.function.name.as_deref().unwrap_or_default());
        partial.2.push_str(delta.function.arguments.as_deref().unwrap_or_default());
    }

    /// The first call and how many more the model asked for.
    pub fn first(self) -> Option<(ToolCall, usize)> {
        let named: Vec<(usize, Partial)> =
            self.partials.into_iter().filter(|(_, p)| !p.1.is_empty()).collect();
        let others = named.len().saturating_sub(1);
        let (index, (id, name, arguments)) = named.into_iter().next()?;
        Some((
            ToolCall {
                id: id.unwrap_or_else(|| format!("call_{index}")),
                name,
                arguments: if arguments.trim().is_empty() { "{}".into() } else { arguments },
            },
            others,
        ))
    }
}

/// oMLX's `/v1/models/status`: its estimate of each model's size and the ceiling a model must fit under, in bytes
/// (ADR 0052). oMLX writes GB for 2^30 bytes.
#[derive(Deserialize)]
pub(super) struct ModelStatusResponse {
    final_ceiling: Option<u64>,
    #[serde(default)]
    models: Vec<ModelStatus>,
}

#[derive(Deserialize)]
struct ModelStatus {
    id: String,
    estimated_size: Option<u64>,
}

const BYTES_PER_GB: f64 = 1_073_741_824.0;

impl ModelStatusResponse {
    pub fn sizes(self) -> pa_application::port::outbound::ModelSizes {
        pa_application::port::outbound::ModelSizes {
            ceiling_gb: self.final_ceiling.map(|bytes| bytes as f64 / BYTES_PER_GB),
            sizes: self
                .models
                .into_iter()
                .filter_map(|m| Some((m.id, m.estimated_size? as f64 / BYTES_PER_GB)))
                .collect(),
        }
    }
}

#[derive(Deserialize)]
pub(super) struct ModelListResponse {
    #[serde(default)]
    pub data: Vec<ModelEntry>,
}

#[derive(Deserialize)]
pub(super) struct ModelEntry {
    pub id: String,
}

#[derive(Serialize)]
pub(super) struct EmbeddingRequest<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<&'a str>,
    pub input: Vec<String>,
}

#[derive(Deserialize)]
pub(super) struct EmbeddingResponse {
    pub data: Vec<EmbeddingDatum>,
}

#[derive(Deserialize)]
pub(super) struct EmbeddingDatum {
    pub index: usize,
    pub embedding: Vec<f32>,
}

// Extraction output stays strict: it must match its schema or it is unparseable.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ExtractionDto {
    thread: String,
    intent: String,
    statements: Vec<StatementDto>,
    supersedes: Vec<i64>,
    corrects: Vec<CorrectionDto>,
    #[serde(default)]
    language: String,
    #[serde(default)]
    constraints: Vec<ConstraintDto>,
    #[serde(default)]
    retracted: Vec<i64>,
    #[serde(default)]
    decisions: Vec<String>,
    #[serde(default)]
    open_questions: Vec<String>,
    #[serde(default)]
    title: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct StatementDto {
    message: i64,
    text: String,
    #[serde(default)]
    language: String,
    #[serde(default)]
    about: String,
    #[serde(default)]
    same_as: String,
    #[serde(default)]
    preference: bool,
    #[serde(default)]
    term: bool,
    #[serde(default)]
    backstory: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CorrectionDto {
    fact: i64,
    statement: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConstraintDto {
    message: i64,
    text: String,
}

// A negative number names nothing, as one past the end does.
fn index(number: i64) -> usize {
    usize::try_from(number).unwrap_or(usize::MAX)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct VerdictDto {
    reason: String,
    spam_or_phishing: bool,
    assistant_instructions: bool,
}

/// Every field is required and nothing may follow the object. The error text is fixed: the content is the model's
/// output about someone's mail.
pub(super) fn parse_verdict(content: &str) -> Result<VerdictReply, ModelError> {
    let dto: VerdictDto = serde_json::from_str(content)
        .map_err(|_| ModelError::Failed("the model's verdict does not parse".into()))?;
    Ok(VerdictReply {
        spam_or_phishing: dto.spam_or_phishing,
        assistant_instructions: dto.assistant_instructions,
        reason: dto.reason,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProposalDto {
    reason: String,
    act: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    due: String,
}

/// The reason and the act are required, the act is one of the four, and nothing may follow the object. A title and a
/// day count for a task only; a title that is blank after cleaning, or a day that is not `YYYY-MM-DD`, is left out.
/// The error text is fixed: the content is the model's output about someone's mail.
pub(super) fn parse_proposal(content: &str) -> Result<MailProposal, ModelError> {
    let refused = || ModelError::Failed("the model's proposal does not parse".into());
    let dto: ProposalDto = serde_json::from_str(content).map_err(|_| refused())?;
    let act = ProposedAct::from_answer(&dto.act).ok_or_else(refused)?;
    let task = act == ProposedAct::Task;
    Ok(MailProposal {
        act,
        reason: dto.reason,
        title: task.then(|| task_title(&dto.title)).flatten(),
        due: task.then(|| dto.due.parse().ok()).flatten(),
        link: None,
        draft: None,
        note: None,
        text: None,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MattersDto {
    /// Only there to make the model look at each item before it writes the list.
    #[serde(rename = "checks")]
    _checks: Vec<MatterCheckDto>,
    matters: Vec<MatterDto>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MatterCheckDto {
    #[serde(rename = "item")]
    _item: i64,
    #[serde(rename = "open")]
    _open: String,
    #[serde(rename = "needs")]
    _needs: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MatterDto {
    items: Vec<i64>,
    /// Written before the texts, so they are in it (ADR 0005).
    #[serde(rename = "language")]
    _language: String,
    repeats: i64,
    news: String,
    context: String,
    title: String,
    waiting_for: String,
    options: Vec<MatterOptionDto>,
    recommended: i64,
    reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MatterOptionDto {
    label: String,
    consequence: String,
    act: String,
    days: i64,
}

/// The error text is fixed: the content is model output about the user's notes, Tasks and mail.
pub(super) fn parse_matters(content: &str) -> Result<Vec<DraftMatter>, ModelError> {
    let dto: MattersDto = serde_json::from_str(content)
        .map_err(|_| ModelError::Failed("the model's list of matters does not parse".into()))?;
    let option = |o: MatterOptionDto| DraftOption {
        label: o.label,
        consequence: o.consequence,
        act: o.act,
        days: o.days,
    };
    Ok(dto
        .matters
        .into_iter()
        .map(|m| DraftMatter {
            items: m.items,
            context: m.context,
            title: m.title,
            waiting_for: m.waiting_for,
            options: m.options.into_iter().map(option).collect(),
            recommended: m.recommended,
            reason: m.reason,
            repeats: m.repeats,
            news: m.news,
            earlier: String::new(),
        })
        .collect())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BriefDto {
    brief: String,
}

/// The field is required and nothing may follow the object. The error text is fixed: the content is model output
/// about the user's notes and mail.
pub(super) fn parse_round(content: &str) -> Result<BriefReply, ModelError> {
    let dto: BriefDto = serde_json::from_str(content)
        .map_err(|_| ModelError::Failed("the model's round reply does not parse".into()))?;
    Ok(BriefReply { brief: dto.brief })
}

pub(super) fn parse_extraction(content: &str) -> Result<ExtractionReply, ModelError> {
    let dto: ExtractionDto = serde_json::from_str(content).map_err(|_| ModelError::UnparseableExtraction)?;
    Ok(ExtractionReply {
        thread: dto.thread,
        intent: dto.intent,
        statements: dto
            .statements
            .into_iter()
            .map(|s| ExtractedStatement {
                message: index(s.message),
                text: s.text,
                language: s.language,
                about: s.about,
                same_as: s.same_as,
                preference: s.preference,
                term: s.term,
                backstory: s.backstory,
            })
            .collect(),
        supersedes: dto.supersedes.into_iter().map(index).collect(),
        corrects: dto
            .corrects
            .into_iter()
            .map(|c| Correction { fact: index(c.fact), statement: c.statement })
            .collect(),
        language: dto.language,
        constraints: dto
            .constraints
            .into_iter()
            .map(|c| ExtractedConstraint { message: index(c.message), text: c.text })
            .collect(),
        retracted: dto.retracted.into_iter().map(index).collect(),
        decisions: dto.decisions,
        open_questions: dto.open_questions,
        title: dto.title,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn required(schema: &Value) -> Vec<String> {
        schema["required"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect()
    }

    fn position(order: &[String], name: &str) -> usize {
        order.iter().position(|p| p == name).unwrap()
    }

    #[test]
    fn a_thinking_delta_under_both_the_old_and_the_new_key_reads_as_generated() {
        let delta: Delta = serde_json::from_str(r#"{"reasoning":"Hm","reasoning_content":"Hm"}"#).unwrap();
        assert!(delta.generated());
    }

    #[test]
    fn each_statement_names_its_own_language_before_its_text_so_a_batch_can_mix_languages() {
        let format = extraction_format();
        let order = required(&format["json_schema"]["schema"]["properties"]["statements"]["items"]);
        assert!(position(&order, "language") < position(&order, "text"));
    }

    #[test]
    fn the_round_schema_asks_for_one_brief() {
        let format = round_format();
        assert_eq!(format["json_schema"]["name"], "round_brief");
        assert_eq!(required(&format["json_schema"]["schema"]), ["brief"]);
    }

    #[test]
    fn the_reason_precedes_the_two_answers_in_the_verdict_schema() {
        let order = required(&verdict_format()["json_schema"]["schema"]);
        assert!(position(&order, "reason") < position(&order, "spamOrPhishing"));
        assert!(position(&order, "reason") < position(&order, "assistantInstructions"));
    }

    #[test]
    fn the_reason_precedes_the_act_in_the_proposal_schema_and_a_proposal_parses_only_with_one_of_the_four_acts()
     {
        let order = required(&proposal_format()["json_schema"]["schema"]);
        assert!(position(&order, "reason") < position(&order, "act"));
        let parsed =
            parse_proposal(r#"{"reason":"A receipt.","act":"archive","title":"","due":""}"#).unwrap();
        assert_eq!((parsed.act, parsed.reason.as_str()), (ProposedAct::Archive, "A receipt."));
        for refused in
            [r#"{"reason":"x","act":"delete"}"#, r#"{"reason":"x"}"#, r#"{"reason":"x","act":"keep","y":1}"#]
        {
            assert!(parse_proposal(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn a_task_proposal_carries_a_clean_title_and_a_day_and_another_act_carries_neither() {
        let task = parse_proposal(
            r#"{"reason":"Pay.","act":"task","title":"  Pay\nthe invoice ","due":"2026-12-15"}"#,
        )
        .unwrap();
        assert_eq!(task.title.as_deref(), Some("Pay the invoice"));
        assert_eq!(task.due, chrono::NaiveDate::from_ymd_opt(2026, 12, 15));
        let loose = parse_proposal(r#"{"reason":"x","act":"task","title":"","due":"next week"}"#).unwrap();
        assert_eq!((loose.title, loose.due), (None, None));
        let keep = parse_proposal(r#"{"reason":"x","act":"keep","title":"Pay","due":"2026-12-15"}"#).unwrap();
        assert_eq!((keep.title, keep.due), (None, None));
        assert!(parse_proposal(r#"{"reason":"x","act":"waiting_for"}"#).is_err());
        let order = required(&proposal_format()["json_schema"]["schema"]);
        assert!(position(&order, "act") < position(&order, "title"));
    }

    #[test]
    fn the_session_language_precedes_the_statements_it_used_to_govern() {
        let order = required(&extraction_format()["json_schema"]["schema"]);
        assert!(position(&order, "language") < position(&order, "statements"));
    }

    #[test]
    fn output_with_an_unknown_field_or_a_missing_required_one_does_not_parse() {
        assert!(matches!(
            parse_extraction(
                r#"{"thread":"","intent":"","statements":[],"supersedes":[],"corrects":[],"mood":"x"}"#
            ),
            Err(ModelError::UnparseableExtraction)
        ));
        assert!(matches!(parse_extraction(r#"{"thread":""}"#), Err(ModelError::UnparseableExtraction)));
    }

    #[test]
    fn a_statement_names_the_person_it_is_about_and_the_second_name_of_a_link() {
        let reply = parse_extraction(
            r#"{"thread":"","intent":"","statements":[{"message":0,"text":"Al is Alice.","about":"Al","sameAs":"Alice"},{"message":0,"text":"I bike."}],"supersedes":[],"corrects":[]}"#,
        )
        .unwrap();
        assert_eq!(
            (reply.statements[0].about.as_str(), reply.statements[0].same_as.as_str()),
            ("Al", "Alice")
        );
        assert_eq!(reply.statements[1].relation_name(), None);
    }

    #[test]
    fn a_negative_number_names_nothing() {
        let reply = parse_extraction(
            r#"{"thread":"t","intent":"i","statements":[],"supersedes":[-1],"corrects":[]}"#,
        )
        .unwrap();
        assert_eq!(reply.supersedes, [usize::MAX]);
    }
}

#[cfg(test)]
mod status_tests {
    use super::ModelStatusResponse;

    #[test]
    fn omlx_status_gives_sizes_in_gb() {
        let status: ModelStatusResponse = serde_json::from_str(
            r#"{"final_ceiling":15729501624,"models":[{"id":"gemma","estimated_size":16108266064},{"id":"new","estimated_size":null}]}"#,
        )
        .unwrap();
        let sizes = status.sizes();
        assert!((sizes.ceiling_gb.unwrap() - 14.65).abs() < 0.01);
        assert!((sizes.sizes["gemma"] - 15.0).abs() < 0.01);
        assert!(!sizes.sizes.contains_key("new"));
    }
}
