use std::sync::{Arc, Mutex};

use chrono::DateTime;
use pa_adapters::outbound::egress::Unrecorded;
use pa_adapters::outbound::model::{Engine, JsonEndpoint, ModelServer, ModelServerGateway};
use pa_application::port::outbound::{ModelError, ModelGateway};
use pa_application::testing::Logs;
use pa_domain::consolidation::ThreadSummaryPrompt;
use pa_domain::context::Context;
use pa_domain::extraction::ExtractionPrompt;
use pa_domain::mail::MailPrompt;
use pa_domain::matter::MatterPrompt;
use pa_domain::model::{AssistantMessage, Message, MessageId, Mode, UserMessage};
use pa_domain::round::RoundPrompt;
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

fn new_gateway(server: ModelServer) -> Result<ModelServerGateway, ModelError> {
    ModelServerGateway::new(server, Arc::new(Unrecorded))
}

async fn llama() -> (MockServer, ModelServerGateway) {
    let mock = MockServer::start().await;
    let gateway = new_gateway(server(Engine::LlamaCpp, &mock.uri())).unwrap();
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
                mode: Mode::Sparring.id(),
                attachments: Vec::new(),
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
                mode: Mode::Sparring.id(),
                attachments: Vec::new(),
            }),
        ],
        media: Default::default(),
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
async fn the_decode_rate_is_llama_servers_own_count_of_generated_tokens_over_the_time_it_spent_generating_them()
 {
    let (mock, gateway) = llama().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse(&[
            r#"{"choices":[{"delta":{"reasoning_content":"Hmm"}}]}"#,
            r#"{"choices":[{"delta":{"content":"Hi"}}]}"#,
            r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#,
            r#"{"choices":[],"usage":{"prompt_tokens":42,"completion_tokens":120},"timings":{"prompt_n":40,"prompt_ms":900.0,"predicted_n":120,"predicted_ms":4000.0}}"#,
            "[DONE]",
        ]))
        .mount(&mock)
        .await;

    let (result, pieces) = stream(&gateway).await;

    assert_eq!(pieces, ["Hi"]);
    assert_eq!(result.unwrap().decode_rate, Some(30.0));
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
async fn a_reply_logs_the_prompt_tokens_llama_server_processed_and_reused_and_its_prompt_time_and_no_text() {
    let (mock, gateway) = llama().await;
    Mock::given(path("/v1/chat/completions")).respond_with(whole("stub reply")).mount(&mock).await;
    let (logs, _guard) = Logs::capture();

    stream(&gateway).await.0.unwrap();

    assert_eq!(
        logs.lines(),
        ["model prompt server=llama-server call=reply reused_tokens=3400 processed_tokens=12 prompt_ms=85.5"]
    );
}

#[tokio::test]
async fn a_streamed_reply_logs_the_prompt_tokens_of_its_last_events() {
    let (mock, gateway) = llama().await;
    Mock::given(path("/v1/chat/completions"))
        .respond_with(sse(&[
            r#"{"choices":[{"delta":{"content":"Hel"}}]}"#,
            r#"{"choices":[],"usage":{"prompt_tokens":42,"completion_tokens":2,"prompt_tokens_details":{"cached_tokens":40}}}"#,
            "[DONE]",
        ]))
        .mount(&mock)
        .await;
    let (logs, _guard) = Logs::capture();

    stream(&gateway).await.0.unwrap();

    assert_eq!(
        logs.lines(),
        ["model prompt server=llama-server call=reply prompt_tokens=42 reused_tokens=40"]
    );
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

fn mail_prompt() -> MailPrompt {
    MailPrompt {
        instruction: "Check".into(),
        mail: "Result of gmail get_message.\n<connector-data>x\n</connector-data>".into(),
    }
}

#[tokio::test]
async fn a_mail_summary_sends_the_instruction_as_system_and_the_mail_as_user() {
    let (mock, gateway) = llama().await;
    Mock::given(path("/v1/chat/completions"))
        .respond_with(whole("Anna asks for a viewing."))
        .mount(&mock)
        .await;

    let text = gateway.summarize_mail(&mail_prompt()).await.unwrap();

    assert_eq!(text, "Anna asks for a viewing.");
    let request = body(&mock.received_requests().await.unwrap()[0]);
    let prompt = mail_prompt();
    assert_eq!(roles(&request), [("system".into(), prompt.instruction), ("user".into(), prompt.mail)]);
    assert!(request.get("response_format").is_none());
}

#[tokio::test]
async fn a_mail_reply_sends_the_instruction_as_system_and_the_mail_as_user_without_a_schema() {
    let (mock, gateway) = llama().await;
    Mock::given(path("/v1/chat/completions")).respond_with(whole("Friday works for me.")).mount(&mock).await;

    let text = gateway.draft_mail_reply(&mail_prompt()).await.unwrap();

    assert_eq!(text, "Friday works for me.");
    let request = body(&mock.received_requests().await.unwrap()[0]);
    let prompt = mail_prompt();
    assert_eq!(roles(&request), [("system".into(), prompt.instruction), ("user".into(), prompt.mail)]);
    assert!(request.get("response_format").is_none());
}

#[tokio::test]
async fn a_mail_verdict_is_asked_under_the_verdict_schema_with_thinking_off() {
    let (mock, gateway) = llama().await;
    let answer = r#"{"reason":"A bulk offer.","spamOrPhishing":true,"assistantInstructions":false}"#;
    Mock::given(path("/v1/chat/completions")).respond_with(whole(answer)).mount(&mock).await;

    let verdict = gateway.check_mail(&mail_prompt()).await.unwrap();

    assert_eq!(
        (verdict.spam_or_phishing, verdict.assistant_instructions, verdict.reason.as_str()),
        (true, false, "A bulk offer.")
    );
    let request = body(&mock.received_requests().await.unwrap()[0]);
    assert_eq!(request["response_format"]["json_schema"]["name"], "verdict");
    assert_eq!(request["response_format"]["json_schema"]["strict"], true);
    assert_eq!(request["chat_template_kwargs"]["enable_thinking"], false);
}

#[tokio::test]
async fn a_verdict_that_is_off_schema_partial_or_not_json_is_a_failure_and_never_a_clean_verdict() {
    for answer in [
        "not json",
        r#"{"reason":"x"}"#,
        r#"{"reason":"x","spamOrPhishing":"#,
        r#"{"reason":"x","spamOrPhishing":false,"assistantInstructions":false,"extra":1}"#,
        r#"{"reason":"x","spamOrPhishing":false,"assistantInstructions":false} and more"#,
        r#"{"reason":"x","spamOrPhishing":null,"assistantInstructions":false}"#,
        r#"{"reason":"x","spamOrPhishing":true,"spamOrPhishing":false,"assistantInstructions":false}"#,
        "```json\n{\"reason\":\"x\",\"spamOrPhishing\":false,\"assistantInstructions\":false}\n```",
    ] {
        let (mock, gateway) = llama().await;
        Mock::given(path("/v1/chat/completions")).respond_with(whole(answer)).mount(&mock).await;

        let result = gateway.check_mail(&mail_prompt()).await;

        let Err(ModelError::Failed(reason)) = result else { panic!("not a failure: {answer}") };
        assert_eq!(reason, "the model's verdict does not parse");
    }
}

fn round_prompt() -> RoundPrompt {
    RoundPrompt { instruction: "Keep a brief.".into(), input: "Projects/House.md · Offer due Friday".into() }
}

#[tokio::test]
async fn a_round_is_asked_under_the_brief_schema_with_no_tools_and_thinking_off() {
    let (mock, gateway) = llama().await;
    Mock::given(path("/v1/chat/completions"))
        .respond_with(whole(r#"{"brief":"The offer is due Friday."}"#))
        .mount(&mock)
        .await;

    let reply = gateway.summarize_round(&round_prompt()).await.unwrap();

    assert_eq!(reply.brief, "The offer is due Friday.");
    let request = body(&mock.received_requests().await.unwrap()[0]);
    let prompt = round_prompt();
    assert_eq!(roles(&request), [("system".into(), prompt.instruction), ("user".into(), prompt.input)]);
    assert_eq!(request["response_format"]["json_schema"]["name"], "round_brief");
    assert_eq!(request["response_format"]["json_schema"]["strict"], true);
    assert_eq!(request["response_format"]["json_schema"]["schema"]["required"], json!(["brief"]));
    assert_eq!(request["chat_template_kwargs"]["enable_thinking"], false);
    assert!(request.get("tools").is_none());
}

#[tokio::test]
async fn a_round_reply_that_is_off_schema_or_not_json_is_a_failure() {
    for answer in [
        "not json",
        r#"{"summary":"x"}"#,
        r#"{"brief":"x","extra":1}"#,
        r#"{"brief":"x"} and more"#,
        r#"{"brief":3}"#,
    ] {
        let (mock, gateway) = llama().await;
        Mock::given(path("/v1/chat/completions")).respond_with(whole(answer)).mount(&mock).await;

        let Err(ModelError::Failed(reason)) = gateway.summarize_round(&round_prompt()).await else {
            panic!("not a failure: {answer}")
        };
        assert_eq!(reason, "the model's round reply does not parse");
    }
}

fn matter_prompt() -> MatterPrompt {
    MatterPrompt { instruction: "Find decisions.".into(), input: "1. task · Renew the passport".into() }
}

const MATTER: &str = r#"{"items":[1],"language":"English","repeats":0,"news":"","context":"It is late.","title":"Renew it?","waiting_for":"",
    "options":[{"label":"Yes","consequence":"It is done.","act":"complete_task","days":0},
               {"label":"Later","consequence":"It waits.","act":"postpone_task","days":7}],
    "recommended":1,"reason":"No trip is planned."}"#;

#[tokio::test]
async fn a_sweep_for_matters_is_asked_under_its_schema_with_no_tools() {
    let (mock, gateway) = llama().await;
    Mock::given(path("/v1/chat/completions"))
        .respond_with(whole(&format!(
            r#"{{"checks":[{{"item":1,"open":"renew it or not","needs":"choice"}}],"matters":[{MATTER}]}}"#
        )))
        .mount(&mock)
        .await;

    let matters = gateway.find_matters(&matter_prompt()).await.unwrap();

    assert_eq!((matters[0].items.as_slice(), matters[0].recommended), ([1].as_slice(), 1));
    assert_eq!((matters[0].options[1].act.as_str(), matters[0].options[1].days), ("postpone_task", 7));
    let request = body(&mock.received_requests().await.unwrap()[0]);
    assert_eq!(request["response_format"]["json_schema"]["strict"], true);
    assert_eq!(request["response_format"]["json_schema"]["schema"]["required"], json!(["checks", "matters"]));
    assert!(request.get("tools").is_none());
}

#[tokio::test]
async fn a_list_of_matters_that_is_off_schema_is_a_failure() {
    for answer in ["not json", r#"{"checks":[],"matters":[{"title":"x"}]}"#, r#"{"matters":[]}"#] {
        let (mock, gateway) = llama().await;
        Mock::given(path("/v1/chat/completions")).respond_with(whole(answer)).mount(&mock).await;

        let Err(ModelError::Failed(reason)) = gateway.find_matters(&matter_prompt()).await else {
            panic!("not a failure: {answer}")
        };
        assert_eq!(reason, "the model's list of matters does not parse");
    }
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

    let keyed =
        new_gateway(ModelServer { api_key: Some("s3cret".into()), ..server(Engine::LlamaCpp, &mock.uri()) })
            .unwrap();
    let empty =
        new_gateway(ModelServer { api_key: Some(" ".into()), ..server(Engine::LlamaCpp, &mock.uri()) })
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
    let gateway = new_gateway(ModelServer {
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
    let gateway = new_gateway(server(Engine::LlamaCpp, "http://127.0.0.1:9")).unwrap();
    let (result, _) = stream(&gateway).await;
    assert!(matches!(result, Err(ModelError::Failed(_))));
}

mod tool_calling {
    use pa_application::port::outbound::{ModelSwitch, ModelTurn, ServedModels};
    use pa_domain::connector::{ModelTool, ToolCall, ToolExchange};
    use pa_domain::model::ConnectorExchange;
    use pa_domain::notebook::PagePrompt;

    use super::*;

    fn tools() -> Vec<ModelTool> {
        vec![ModelTool {
            name: "stub_search".into(),
            description: "Search the mailbox.".into(),
            parameters_schema: r#"{"type":"object","properties":{"query":{"type":"string"}}}"#.into(),
        }]
    }

    async fn turn(gateway: &ModelServerGateway, exchanges: &[ToolExchange]) -> ModelTurn {
        gateway.stream_turn(&context(), &tools(), exchanges, &|_| {}).await.unwrap()
    }

    #[tokio::test]
    async fn a_call_streamed_in_pieces_is_put_together_and_the_tools_are_offered_as_functions() {
        let (mock, gateway) = llama().await;
        Mock::given(path("/v1/chat/completions"))
            .respond_with(sse(&[
                r#"{"choices":[{"index":0,"delta":{"role":"assistant","tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"stub_search","arguments":"{\"query\":"}}]}}]}"#,
                r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"visa\"}"}}]}}]}"#,
                r#"{"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}"#,
                "[DONE]",
            ]))
            .mount(&mock)
            .await;

        let ModelTurn::ToolRequest { call, ignored_calls } = turn(&gateway, &[]).await else {
            panic!("a call")
        };

        assert_eq!(
            call,
            ToolCall {
                id: "call_1".into(),
                name: "stub_search".into(),
                arguments: r#"{"query":"visa"}"#.into()
            }
        );
        assert_eq!(ignored_calls, 0);
        let request = body(&mock.received_requests().await.unwrap()[0]);
        assert_eq!(request["tools"][0]["type"], "function");
        assert_eq!(request["tools"][0]["function"]["name"], "stub_search");
        assert_eq!(request["tools"][0]["function"]["parameters"]["properties"]["query"]["type"], "string");
    }

    #[tokio::test]
    async fn of_two_calls_in_one_message_the_first_is_kept_and_the_other_counted() {
        let (mock, gateway) = llama().await;
        Mock::given(path("/v1/chat/completions"))
            .respond_with(sse(&[
                r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"stub_search","arguments":"{\"query\":\"one\"}"}},{"index":1,"id":"call_2","function":{"name":"stub_search","arguments":"{\"query\":\"two\"}"}}]}}]}"#,
                r#"{"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}"#,
                "[DONE]",
            ]))
            .mount(&mock)
            .await;

        let ModelTurn::ToolRequest { call, ignored_calls } = turn(&gateway, &[]).await else {
            panic!("a call")
        };

        assert_eq!((call.arguments.as_str(), ignored_calls), (r#"{"query":"one"}"#, 1));
    }

    #[tokio::test]
    async fn a_whole_response_with_a_call_is_a_call() {
        let (mock, gateway) = llama().await;
        Mock::given(path("/v1/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{ "message": { "role": "assistant", "content": null, "tool_calls": [
                    { "id": "c", "type": "function", "function": { "name": "stub_search", "arguments": "" } }
                ] } }]
            })))
            .mount(&mock)
            .await;

        let ModelTurn::ToolRequest { call, .. } = turn(&gateway, &[]).await else { panic!("a call") };

        assert_eq!((call.id.as_str(), call.arguments.as_str()), ("c", "{}"));
    }

    #[tokio::test]
    async fn exchanges_follow_the_conversation_as_a_call_and_the_tool_message_that_answers_it() {
        let (mock, gateway) = llama().await;
        Mock::given(path("/v1/chat/completions")).respond_with(whole("Found it.")).mount(&mock).await;
        let exchange = ToolExchange {
            call: ToolCall {
                id: "call_1".into(),
                name: "stub_search".into(),
                arguments: r#"{"query":"visa"}"#.into(),
            },
            result: "<connector-data>mail</connector-data>".into(),
            connector_content: true,
            links: Vec::new(),
        };
        let mut stored = context();
        stored.messages.insert(
            1,
            Message::Exchange(ConnectorExchange {
                id: MessageId::mint(),
                authored_at: DateTime::UNIX_EPOCH,
                exchange: exchange.clone(),
            }),
        );

        let reply =
            gateway.stream_turn(&stored, &tools(), std::slice::from_ref(&exchange), &|_| {}).await.unwrap();

        assert!(matches!(reply, ModelTurn::Reply(r) if r.text == "Found it."));
        let messages = body(&mock.received_requests().await.unwrap()[0])["messages"].clone();
        let roles: Vec<&str> =
            messages.as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "tool", "assistant", "user", "assistant", "tool"]);
        assert_eq!(messages[2]["content"], Value::Null);
        assert_eq!(messages[2]["tool_calls"][0]["function"]["arguments"], r#"{"query":"visa"}"#);
        assert_eq!(messages[3]["tool_call_id"], "call_1");
        assert_eq!(messages[3]["content"], "<connector-data>mail</connector-data>");
    }

    #[tokio::test]
    async fn a_notebook_page_is_written_from_its_instruction_and_input_with_thinking_off() {
        let (mock, gateway) = llama().await;
        Mock::given(path("/v1/chat/completions")).respond_with(whole("# Work")).mount(&mock).await;

        let page = gateway
            .write_page(&PagePrompt { instruction: "Write one page".into(), input: "Page: Work".into() })
            .await
            .unwrap();

        assert_eq!(page, "# Work");
        let request = body(&mock.received_requests().await.unwrap()[0]);
        assert_eq!(
            roles(&request),
            [("system", "Write one page"), ("user", "Page: Work")]
                .map(|(r, c)| (r.to_string(), c.to_string()))
        );
        assert_eq!(request["chat_template_kwargs"]["enable_thinking"], false);
    }

    fn models() -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(json!({ "object": "list", "data": [
            { "id": "qwen", "object": "model", "status": { "value": "loaded" } }, { "id": "embedder", "object": "model" }, { "id": "gemma", "object": "model" }
        ] }))
    }

    async fn lists_the_chat_models_and_the_next_request_names_the_switched_one(engine: Engine) {
        let mock = MockServer::start().await;
        let gateway = new_gateway(ModelServer {
            model: Some("qwen".into()),
            embedding_model: Some("embedder".into()),
            ..server(engine, &mock.uri())
        })
        .unwrap();
        Mock::given(method("GET")).and(path("/v1/models")).respond_with(models()).mount(&mock).await;
        Mock::given(path("/v1/chat/completions")).respond_with(whole("stub reply")).mount(&mock).await;
        let served =
            ServedModels { current: Some("qwen".into()), available: vec!["qwen".into(), "gemma".into()] };

        assert_eq!(gateway.models().await.unwrap(), served);
        assert!(matches!(gateway.switch_model("embedder").await.unwrap(), ModelSwitch::NotServed(_)));
        assert_eq!(
            gateway.switch_model("gemma").await.unwrap(),
            ModelSwitch::Switched(ServedModels { current: Some("gemma".into()), ..served })
        );
        stream(&gateway).await.0.unwrap();
        let requests = mock.received_requests().await.unwrap();
        let chat = requests.iter().find(|r| r.url.path() == "/v1/chat/completions").unwrap();
        assert_eq!(body(chat)["model"], "gemma");
    }

    #[tokio::test]
    async fn omlx_lists_its_chat_models_without_the_embedding_model_and_the_next_request_names_the_switched_one()
     {
        lists_the_chat_models_and_the_next_request_names_the_switched_one(Engine::Omlx).await;
    }

    #[tokio::test]
    async fn a_llama_server_router_lists_its_chat_models_and_the_next_request_names_the_switched_one() {
        lists_the_chat_models_and_the_next_request_names_the_switched_one(Engine::LlamaCpp).await;
    }

    #[tokio::test]
    async fn a_single_model_llama_server_serves_only_the_model_it_started_with_and_an_unreachable_server_fails()
     {
        let (mock, gateway) = llama().await;
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(
                    json!({ "object": "list", "data": [{ "id": "qwen", "object": "model" }] }),
                ),
            )
            .mount(&mock)
            .await;

        assert_eq!(gateway.models().await.unwrap().current.as_deref(), Some("qwen"));
        assert_eq!(gateway.switch_model("gemma").await.unwrap(), ModelSwitch::Fixed);
        assert!(matches!(gateway.switch_model("qwen").await.unwrap(), ModelSwitch::Switched(_)));

        let down = new_gateway(server(Engine::Omlx, "http://127.0.0.1:9")).unwrap();
        assert!(down.models().await.is_err());
    }
}

#[tokio::test]
async fn a_json_endpoint_posts_the_body_with_the_key_and_returns_the_answer_as_it_came() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/decide"))
        .and(header("authorization", "Bearer secret"))
        .and(wiremock::matchers::body_json(json!({"state": "s", "question": "q"})))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"p_yes":0.25}"#))
        .mount(&mock)
        .await;
    let endpoint = JsonEndpoint::new(format!("{}/decide", mock.uri()), Some("secret")).unwrap();

    let body = endpoint.post(&json!({"state": "s", "question": "q"})).await.unwrap();

    assert_eq!(body, r#"{"p_yes":0.25}"#);
}

#[tokio::test]
async fn a_json_endpoint_fails_on_another_status_and_names_only_the_status() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(500).set_body_string("model output"))
        .mount(&mock)
        .await;
    let endpoint = JsonEndpoint::new(mock.uri(), None).unwrap();

    let failure = endpoint.post(&json!({})).await.unwrap_err();

    assert!(matches!(&failure, ModelError::Failed(text) if text == "HTTP 500"), "{failure}");
}

#[tokio::test]
async fn thinking_switched_on_while_running_is_asked_for_from_the_next_reply_on() {
    let (mock, gateway) = llama().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse(&[r#"{"choices":[{"delta":{"content":"ok"},"finish_reason":"stop"}]}"#, "[DONE]"]))
        .mount(&mock)
        .await;

    gateway.set_thinking(true);
    stream(&gateway).await.0.unwrap();

    let request = body(&mock.received_requests().await.unwrap()[0]);
    assert_eq!(request["chat_template_kwargs"]["enable_thinking"], true);
}

mod attachments {
    use std::sync::Arc;

    use pa_domain::attachment::{Attachment, AttachmentKind};
    use pa_domain::model::AttachmentId;

    use super::*;

    fn attachment(kind: AttachmentKind, media_type: &str) -> Attachment {
        Attachment {
            id: AttachmentId::mint(),
            name: "f".into(),
            media_type: media_type.into(),
            size: 3,
            kind,
            text: None,
            page_images: 0,
        }
    }

    async fn sent(context: &Context) -> Value {
        let (mock, gateway) = llama().await;
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(whole("A cat."))
            .mount(&mock)
            .await;
        gateway.stream_reply(context, &|_| {}).await.unwrap();
        body(&mock.received_requests().await.unwrap()[0])
    }

    #[tokio::test]
    async fn an_image_and_a_video_follow_the_text_as_data_urls() {
        let image = attachment(AttachmentKind::Image, "image/png");
        let video = attachment(AttachmentKind::Video, "video/mp4");
        let mut context = context();
        let Message::User(last) = context.messages.last_mut().unwrap() else { panic!("a user Message") };
        last.attachments = vec![image.clone(), video.clone()];
        context.media.insert(image.id, Arc::new(vec![b"png".to_vec()]));
        context.media.insert(video.id, Arc::new(vec![b"mp4".to_vec()]));

        let request = sent(&context).await;

        assert_eq!(
            request["messages"][3]["content"],
            json!([
                { "type": "text", "text": "two" },
                { "type": "image_url", "image_url": { "url": "data:image/png;base64,cG5n" } },
                { "type": "video_url", "video_url": { "url": "data:video/mp4;base64,bXA0" } },
            ])
        );
        assert_eq!(request["messages"][1]["content"], "one");
    }

    #[tokio::test]
    async fn the_pages_of_a_document_follow_the_text_under_their_own_type() {
        let document =
            Attachment { page_images: 2, ..attachment(AttachmentKind::Document, "application/pdf") };
        let mut context = context();
        let Message::User(last) = context.messages.last_mut().unwrap() else { panic!("a user Message") };
        last.attachments = vec![document.clone()];
        let files = vec![b"\x89PNG\r\n\x1a\n".to_vec(), b"\xff\xd8\xff".to_vec()];
        context.media.insert(document.id, Arc::new(files));

        let request = sent(&context).await;

        assert_eq!(
            request["messages"][3]["content"],
            json!([
                { "type": "text", "text": "two" },
                { "type": "image_url", "image_url": { "url": "data:image/png;base64,iVBORw0KGgo=" } },
                { "type": "image_url", "image_url": { "url": "data:image/jpeg;base64,/9j/" } },
            ])
        );
    }

    #[tokio::test]
    async fn an_attachment_without_bytes_in_the_context_leaves_the_text_alone() {
        let mut context = context();
        let Message::User(last) = context.messages.last_mut().unwrap() else { panic!("a user Message") };
        last.attachments = vec![attachment(AttachmentKind::Image, "image/png")];

        let request = sent(&context).await;

        assert_eq!(request["messages"][3]["content"], "two");
    }
}
