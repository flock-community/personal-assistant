//! The OpenAI-compatible wire format the model servers speak.

use pa_application::port::outbound::ModelError;
use pa_domain::extraction::{Correction, ExtractedConstraint, ExtractedStatement, ExtractionReply};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::ModelServer;

#[derive(Serialize)]
pub(super) struct ChatMessage<'a> {
    pub role: &'static str,
    pub content: &'a str,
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
    model: Option<&'a str>,
    messages: Vec<ChatMessage<'a>>,
    chat_template_kwargs: ChatTemplateKwargs,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_format: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stream: Option<bool>,
    // include_usage: the last event carries the token counts the meters show.
    #[serde(skip_serializing_if = "Option::is_none")]
    stream_options: Option<StreamOptions>,
}

impl<'a> ChatCompletionRequest<'a> {
    pub fn new(server: &'a ModelServer, messages: Vec<ChatMessage<'a>>, enable_thinking: bool) -> Self {
        Self {
            model: server.model.as_deref(),
            messages,
            chat_template_kwargs: ChatTemplateKwargs { enable_thinking },
            response_format: None,
            stream: None,
            stream_options: None,
        }
    }

    pub fn streamed(self) -> Self {
        Self { stream: Some(true), stream_options: Some(StreamOptions { include_usage: true }), ..self }
    }

    pub fn with_extraction_format(self) -> Self {
        Self { response_format: Some(extraction_format()), ..self }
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
}

#[derive(Deserialize)]
struct Choice {
    message: Option<ResponseMessage>,
}

#[derive(Deserialize)]
struct ResponseMessage {
    content: Option<String>,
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
#[serde(deny_unknown_fields)]
struct StatementDto {
    message: i64,
    text: String,
    #[serde(default)]
    language: String,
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
    fn each_statement_names_its_own_language_before_its_text_so_a_batch_can_mix_languages() {
        let format = extraction_format();
        let order = required(&format["json_schema"]["schema"]["properties"]["statements"]["items"]);
        assert!(position(&order, "language") < position(&order, "text"));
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
    fn a_negative_number_names_nothing() {
        let reply = parse_extraction(
            r#"{"thread":"t","intent":"i","statements":[],"supersedes":[-1],"corrects":[]}"#,
        )
        .unwrap();
        assert_eq!(reply.supersedes, [usize::MAX]);
    }
}
