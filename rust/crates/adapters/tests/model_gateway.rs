use std::sync::Mutex;

use chrono::DateTime;
use pa_adapters::outbound::model::{Engine, ModelServer, ModelServerGateway};
use pa_application::port::outbound::{ModelError, ModelGateway};
use pa_domain::consolidation::ThreadSummaryPrompt;
use pa_domain::context::Context;
use pa_domain::extraction::ExtractionPrompt;
use pa_domain::model::{AssistantMessage, Message, MessageId, UserMessage};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

fn server(engine: Engine, url: &str) -> ModelServer {
    ModelServer {
        engine,
        base_url: url.into(),
        embedding_base_url: url.into(),
        model: None,
        embedding_model: None,
        api_key: None,
        enable_thinking: false,
    }
}

async fn llama() -> (MockServer, ModelServerGateway) {
    let mock = MockServer::start().await;
    let gateway = ModelServerGateway::new(server(Engine::LlamaCpp, &mock.uri())).unwrap();
    (mock, gateway)
}

fn context() -> Context {
    let at = DateTime::UNIX_EPOCH;
    Context {
        system: "framing".into(),
        messages: vec![
            Message::User(UserMessage {
                id: MessageId::mint(),
                authored_at: at,
                text: "one".into(),
                braindump: false,
            }),
            Message::Assistant(AssistantMessage {
                id: MessageId::mint(),
                authored_at: at,
                text: "ok".into(),
                answers: vec![],
                recalled: vec![],
            }),
            Message::User(UserMessage {
                id: MessageId::mint(),
                authored_at: at,
                text: "two".into(),
                braindump: false,
            }),
        ],
    }
}

fn roles(request: &Value) -> Vec<(String, String)> {
    request["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["role"].as_str().unwrap().to_string(), m["content"].as_str().unwrap().to_string()))
        .collect()
}

fn body(request: &Request) -> Value {
    serde_json::from_slice(&request.body).unwrap()
}

fn sse(events: &[&str]) -> ResponseTemplate {
    let text: String = events.iter().map(|e| format!("data: {e}\n\n")).collect();
    ResponseTemplate::new(200).set_body_raw(text, "text/event-stream")
}

fn whole(content: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "choices": [{ "message": { "role": "assistant", "content": content } }],
        "timings": { "cache_n": 3400, "prompt_n": 12, "prompt_ms": 85.5 }
    }))
}

async fn stream(
    gateway: &ModelServerGateway,
) -> (Result<pa_application::port::outbound::StreamedReply, ModelError>, Vec<String>) {
    let pieces = Mutex::new(Vec::new());
    let result =
        gateway.stream_reply(&context(), &|piece| pieces.lock().unwrap().push(piece.to_string())).await;
    (result, pieces.into_inner().unwrap())
}

#[tokio::test]
async fn a_reply_sends_the_conversation_to_llama_server_with_thinking_off_and_streams_each_piece_in_order() {
    let (mock, gateway) = llama().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse(&[
            r#"{"choices":[{"delta":{"content":"Hel"}}]}"#,
            r#"{"choices":[{"delta":{"content":"lo"}}]}"#,
            r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#,
            r#"{"choices":[],"usage":{"prompt_tokens":42,"completion_tokens":2}}"#,
            "[DONE]",
        ]))
        .mount(&mock)
        .await;

    let (result, pieces) = stream(&gateway).await;

    let reply = result.unwrap();
    assert_eq!(pieces, ["Hel", "lo"]);
    assert_eq!(
        (reply.text.as_str(), reply.prompt_tokens, reply.completion_tokens),
        ("Hello", Some(42), Some(2))
    );
    let request = body(&mock.received_requests().await.unwrap()[0]);
    assert_eq!(
        roles(&request),
        [("system", "framing"), ("user", "one"), ("assistant", "ok"), ("user", "two")]
            .map(|(r, c)| (r.to_string(), c.to_string()))
    );
    assert_eq!(request["chat_template_kwargs"]["enable_thinking"], false);
    assert_eq!(request["stream"], true);
    assert_eq!(request["stream_options"]["include_usage"], true);
    assert!(request.get("model").is_none());
}

#[tokio::test]
async fn a_server_that_ignores_stream_and_answers_with_one_body_gives_one_piece() {
    let (mock, gateway) = llama().await;
    Mock::given(path("/v1/chat/completions")).respond_with(whole("stub reply")).mount(&mock).await;

    let (result, pieces) = stream(&gateway).await;

    assert_eq!(result.unwrap().text, "stub reply");
    assert_eq!(pieces, ["stub reply"]);
}

#[tokio::test]
async fn a_stream_the_model_server_cuts_off_is_a_failed_reply() {
    let (mock, gateway) = llama().await;
    Mock::given(path("/v1/chat/completions"))
        .respond_with(sse(&[r#"{"choices":[{"delta":{"content":"Hel"}}]}"#]))
        .mount(&mock)
        .await;

    let (result, _) = stream(&gateway).await;
    let Err(ModelError::Failed(reason)) = result else { panic!("not a failure") };
    assert_eq!(reason, "llama-server ended the stream before the reply was finished");
}

#[tokio::test]
async fn an_error_event_mid_stream_fails_without_quoting_it() {
    let (mock, gateway) = llama().await;
    Mock::given(path("/v1/chat/completions"))
        .respond_with(sse(&[
            r#"{"choices":[{"delta":{"content":"Hel"}}]}"#,
            r#"{"error":{"message":"the prompt was: secret"}}"#,
        ]))
        .mount(&mock)
        .await;

    let (result, _) = stream(&gateway).await;
    let Err(ModelError::Failed(reason)) = result else { panic!("not a failure") };
    assert!(!reason.contains("secret"));
}

#[tokio::test]
async fn a_failed_status_names_the_status_only() {
    let (mock, gateway) = llama().await;
    Mock::given(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(500).set_body_string("the prompt was: secret"))
        .mount(&mock)
        .await;

    let (result, _) = stream(&gateway).await;
    let Err(ModelError::Failed(reason)) = result else { panic!("not a failure") };
    assert_eq!(reason, "llama-server replied 500");
}

fn extraction_prompt() -> ExtractionPrompt {
    ExtractionPrompt {
        conversation: context(),
        reply: "the reply".into(),
        instruction: "extract".into(),
        known_facts: vec![],
    }
}

#[tokio::test]
async fn an_extraction_continues_the_conversation_with_the_reply_and_the_instruction_under_the_schema() {
    let (mock, gateway) = llama().await;
    let answer = r#"{"thread":"Boats","intent":"i","title":"t","language":"English","statements":[{"message":0,"language":"English","text":"I own a canoe.","preference":false,"term":false,"backstory":false}],"supersedes":[],"corrects":[],"constraints":[],"retracted":[],"decisions":[],"openQuestions":["When?"]}"#;
    Mock::given(path("/v1/chat/completions")).respond_with(whole(answer)).mount(&mock).await;

    let reply = gateway.extract(&extraction_prompt()).await.unwrap();

    assert_eq!(reply.thread, "Boats");
    assert_eq!(reply.statements[0].text, "I own a canoe.");
    assert_eq!(reply.open_questions, ["When?"]);
    let request = body(&mock.received_requests().await.unwrap()[0]);
    let roles = roles(&request);
    assert_eq!(roles[roles.len() - 2], ("assistant".to_string(), "the reply".to_string()));
    assert_eq!(roles[roles.len() - 1], ("user".to_string(), "extract".to_string()));
    assert_eq!(request["response_format"]["json_schema"]["name"], "extraction");
    assert_eq!(request["chat_template_kwargs"]["enable_thinking"], false);
    assert!(request.get("stream").is_none());
}

#[tokio::test]
async fn extraction_output_that_does_not_parse_is_unparseable() {
    let (mock, gateway) = llama().await;
    Mock::given(path("/v1/chat/completions")).respond_with(whole("not json")).mount(&mock).await;

    assert!(matches!(gateway.extract(&extraction_prompt()).await, Err(ModelError::UnparseableExtraction)));
}

#[tokio::test]
async fn a_summary_sends_the_instruction_as_system_and_the_facts_as_user() {
    let (mock, gateway) = llama().await;
    Mock::given(path("/v1/chat/completions")).respond_with(whole("The move is in March.")).mount(&mock).await;

    let text = gateway
        .summarize(&ThreadSummaryPrompt { instruction: "Write".into(), facts: "Thread: Move".into() })
        .await
        .unwrap();

    assert_eq!(text, "The move is in March.");
    let request = body(&mock.received_requests().await.unwrap()[0]);
    assert_eq!(roles(&request), [("system".into(), "Write".into()), ("user".into(), "Thread: Move".into())]);
}

async fn embedding_server(mock: &MockServer) {
    // Out of order, as the OpenAI API allows: the gateway sorts by index.
    Mock::given(method("POST"))
        .and(path("/v1/embeddings"))
        .respond_with(|request: &Request| {
            let inputs = body(request)["input"].as_array().unwrap().len();
            let data: Vec<Value> = (0..inputs)
                .rev()
                .map(|i| json!({ "index": i, "embedding": if i == 0 { [0.0, 1.0] } else { [1.0, 0.0] } }))
                .collect();
            ResponseTemplate::new(200).set_body_json(json!({ "data": data }))
        })
        .mount(mock)
        .await;
}

#[tokio::test]
async fn statements_are_embedded_as_they_are_in_order_by_the_embedding_server() {
    let (mock, gateway) = llama().await;
    embedding_server(&mock).await;

    let vectors =
        gateway.embed_statements(&["I bike to work.".into(), "Anouk lives in Lisbon.".into()]).await.unwrap();

    assert_eq!(vectors, [vec![0.0, 1.0], vec![1.0, 0.0]]);
    let request = body(&mock.received_requests().await.unwrap()[0]);
    assert_eq!(request["input"], json!(["I bike to work.", "Anouk lives in Lisbon."]));
    assert!(request.get("model").is_none());
}

#[tokio::test]
async fn a_recall_query_is_embedded_with_the_retrieval_instruction() {
    let (mock, gateway) = llama().await;
    embedding_server(&mock).await;

    gateway.embed_query("How do I get to work?").await.unwrap();

    let input = body(&mock.received_requests().await.unwrap()[0])["input"][0].as_str().unwrap().to_string();
    assert!(input.starts_with("Instruct: "));
    assert!(input.ends_with("\nQuery:How do I get to work?"));
}

#[tokio::test]
async fn a_configured_key_is_sent_as_an_authorization_bearer_header_and_an_empty_key_sends_none() {
    let mock = MockServer::start().await;
    Mock::given(path("/v1/chat/completions"))
        .and(header("authorization", "Bearer s3cret"))
        .respond_with(whole("authorized"))
        .mount(&mock)
        .await;
    Mock::given(path("/v1/chat/completions")).respond_with(whole("anonymous")).mount(&mock).await;
    let prompt = ThreadSummaryPrompt { instruction: "i".into(), facts: "f".into() };

    let keyed = ModelServerGateway::new(ModelServer {
        api_key: Some("s3cret".into()),
        ..server(Engine::LlamaCpp, &mock.uri())
    })
    .unwrap();
    let empty = ModelServerGateway::new(ModelServer {
        api_key: Some(" ".into()),
        ..server(Engine::LlamaCpp, &mock.uri())
    })
    .unwrap();

    assert_eq!(keyed.summarize(&prompt).await.unwrap(), "authorized");
    assert_eq!(empty.summarize(&prompt).await.unwrap(), "anonymous");
    let requests = mock.received_requests().await.unwrap();
    assert!(requests[1].headers.get("authorization").is_none());
}

#[tokio::test]
async fn omlx_names_its_models_and_a_warning_header_is_a_failure() {
    let mock = MockServer::start().await;
    Mock::given(path("/v1/chat/completions"))
        .respond_with(whole("{}").insert_header("warning", "199 - schema not enforced"))
        .mount(&mock)
        .await;
    embedding_server(&mock).await;
    let gateway = ModelServerGateway::new(ModelServer {
        model: Some("chat-model".into()),
        embedding_model: Some("embedding-model".into()),
        ..server(Engine::Omlx, &mock.uri())
    })
    .unwrap();

    assert!(matches!(gateway.extract(&extraction_prompt()).await, Err(ModelError::Failed(_))));
    gateway.embed_query("q").await.unwrap();

    let requests = mock.received_requests().await.unwrap();
    assert_eq!(body(&requests[0])["model"], "chat-model");
    assert_eq!(body(&requests[1])["model"], "embedding-model");
}

#[tokio::test]
async fn an_unreachable_server_is_a_failure() {
    let gateway = ModelServerGateway::new(server(Engine::LlamaCpp, "http://127.0.0.1:9")).unwrap();
    let (result, _) = stream(&gateway).await;
    assert!(matches!(result, Err(ModelError::Failed(_))));
}
