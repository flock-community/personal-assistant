//! Publishes the runs of an evaluation to an Aigentic platform (ADR 0087), which scores them per field and compares
//! them across models and prompts. Only a suite whose cases are all invented may use it: `replay` reads Personal Data.

use chrono::{DateTime, SecondsFormat, Utc};
use pa_adapters::outbound::aigentic::AigenticGateway;
use pa_domain::mail::MailPrompt;
use serde_json::{Value, json};

/// The config version a run belongs to. The platform starts a new version when any of these changes, so nothing that
/// differs per run, such as the commit, belongs here.
pub struct Config<'a> {
    pub task: &'a str,
    pub model: &'a str,
    pub response_schema: &'a Value,
}

pub struct Run<'a> {
    /// Says which case, pass and commit the run was.
    pub description: String,
    pub prompt: &'a MailPrompt,
    pub started: DateTime<Utc>,
    pub finished: DateTime<Utc>,
    /// The model's JSON, or None when the call failed or its reply did not parse.
    pub output: Option<Value>,
    pub evaluation_set: &'a str,
    /// Only the labelled fields. Empty: the run is published without an expected output.
    pub expected: Value,
}

/// The gateway's `RunDto`. The input is the one RUN_CONTEXT message, by which the platform recognises the same case in
/// every pass and version. `modelRequests` is empty: the model gateway keeps no token counts.
pub fn run_dto(config: &Config<'_>, run: &Run<'_>) -> Value {
    let at = |time: DateTime<Utc>| time.to_rfc3339_opts(SecondsFormat::Millis, true);
    let (started, finished) = (at(run.started), at(run.finished));
    let mut messages = vec![
        json!({
            "type": "SystemPromptMessageDto",
            "createdAt": started,
            "sender": "Agent",
            "prompt": run.prompt.instruction,
            "category": "SYSTEM_PROMPT",
        }),
        json!({
            "type": "TextMessageDto",
            "createdAt": started,
            "sender": "Agent",
            "text": run.prompt.mail,
            "category": "RUN_CONTEXT",
        }),
    ];
    let result = match &run.output {
        Some(output) => {
            messages.push(json!({
                "type": "StructuredOutputMessageDto",
                "createdAt": finished,
                "sender": "Model",
                "response": output.to_string(),
                "category": "EXECUTION",
            }));
            json!({
                "type": "FinishedResultDto",
                "description": run.description,
                "response": output.to_string(),
            })
        }
        None => json!({
            "type": "FatalResultDto",
            "message": format!("{}: no answer, or a reply that does not parse", run.description),
        }),
    };
    let mut dto = json!({
        "startedAt": started,
        "finishedAt": finished,
        "config": {
            "task": { "description": config.task, "instructions": [] },
            "modelIdentifier": config.model,
            "systemPrompt": run.prompt.instruction,
            "tools": [],
            "responseJsonSchema": config.response_schema.to_string(),
        },
        "result": result,
        "messages": messages,
        "modelRequests": [],
    });
    if run.expected.as_object().is_some_and(|fields| !fields.is_empty()) {
        dto["evaluation"] = json!({
            "evaluationSet": run.evaluation_set,
            "expectedResponse": run.expected.to_string(),
        });
    }
    dto
}

/// Publishes the runs in order and stops at the first failure, which says how many arrived.
pub async fn publish(gateway: &AigenticGateway, runs: &[Value]) -> anyhow::Result<()> {
    for (published, run) in runs.iter().enumerate() {
        if let Err(error) = gateway.publish(run).await {
            anyhow::bail!("published {published} of {} runs, then: {error}", runs.len());
        }
    }
    println!("Published {} runs to the Aigentic platform", runs.len());
    Ok(())
}
