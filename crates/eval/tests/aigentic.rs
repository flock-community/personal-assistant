//! ADR 0087: the run an evaluation publishes, in the shape the platform's gateway takes (`RunDto` in its Wirespec).

use chrono::{DateTime, Utc};
use pa_domain::mail::MailPrompt;
use pa_eval::aigentic::{Config, Run, run_dto};
use serde_json::{Value, json};

fn dto(output: Option<Value>, expected: Value) -> Value {
    let started: DateTime<Utc> = "2026-12-21T09:00:00Z".parse().unwrap();
    run_dto(
        &Config { task: "Judge a mail", model: "qwen", response_schema: &json!({ "type": "object" }) },
        &Run {
            description: "V001 (phishing), pass 1".into(),
            prompt: &MailPrompt { instruction: "Say if it is spam.".into(), mail: "Subject: Hi".into() },
            started,
            finished: started + chrono::Duration::milliseconds(750),
            output,
            evaluation_set: "mail-verdict-cases",
            expected,
        },
    )
}

#[test]
fn an_answered_case_is_a_finished_run_with_its_expected_output() {
    let run = dto(Some(json!({ "spamOrPhishing": true })), json!({ "spamOrPhishing": false }));
    assert_eq!(
        run,
        json!({
            "startedAt": "2026-12-21T09:00:00.000Z",
            "finishedAt": "2026-12-21T09:00:00.750Z",
            "config": {
                "task": { "description": "Judge a mail", "instructions": [] },
                "modelIdentifier": "qwen",
                "systemPrompt": "Say if it is spam.",
                "tools": [],
                "responseJsonSchema": r#"{"type":"object"}"#,
            },
            "result": {
                "type": "FinishedResultDto",
                "description": "V001 (phishing), pass 1",
                "response": r#"{"spamOrPhishing":true}"#,
            },
            "messages": [
                {
                    "type": "SystemPromptMessageDto",
                    "createdAt": "2026-12-21T09:00:00.000Z",
                    "sender": "Agent",
                    "prompt": "Say if it is spam.",
                    "category": "SYSTEM_PROMPT",
                },
                {
                    "type": "TextMessageDto",
                    "createdAt": "2026-12-21T09:00:00.000Z",
                    "sender": "Agent",
                    "text": "Subject: Hi",
                    "category": "RUN_CONTEXT",
                },
                {
                    "type": "StructuredOutputMessageDto",
                    "createdAt": "2026-12-21T09:00:00.750Z",
                    "sender": "Model",
                    "response": r#"{"spamOrPhishing":true}"#,
                    "category": "EXECUTION",
                },
            ],
            "modelRequests": [],
            "evaluation": {
                "evaluationSet": "mail-verdict-cases",
                "expectedResponse": r#"{"spamOrPhishing":false}"#,
            },
        })
    );
}

#[test]
fn a_case_without_an_answer_is_a_fatal_run_without_output() {
    let run = dto(None, json!({ "spamOrPhishing": true }));
    assert_eq!(run["result"]["type"], "FatalResultDto");
    assert!(run["result"].get("response").is_none());
    assert_eq!(run["messages"].as_array().unwrap().len(), 2);
}

#[test]
fn a_case_without_a_label_is_published_without_an_expected_output() {
    assert!(dto(Some(json!({})), json!({})).get("evaluation").is_none());
}
