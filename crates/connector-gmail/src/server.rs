//! The MCP server over stdio: one JSON-RPC message per line. The tool allow-list (ADR 0022) is here: a tool that is
//! not listed does not exist for the client.

use std::time::Instant;

use serde::Serialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};

use crate::gmail::{
    InboxChange, Label, LabelChange, MAX_LABEL_NAMES, MessageDetail, MessageSummary, SearchPage, SpamChange,
};
use crate::{Failure, invalid};

const PROTOCOL_VERSIONS: [&str; 4] = ["2025-06-18", "2025-03-26", "2024-11-05", "2024-10-07"];
const DEFAULT_RESULTS: i64 = 10;
const MAX_RESULTS: i64 = 25;
const MAX_QUERY_CHARS: usize = 500;

const SEARCH_MESSAGES: &str = "search_messages";
const GET_MESSAGE: &str = "get_message";
const LIST_LABELS: &str = "list_labels";
const MODIFY_LABELS: &str = "modify_labels";
const ARCHIVE_MESSAGE: &str = "archive_message";
const UNARCHIVE_MESSAGE: &str = "unarchive_message";
const LABEL_ASSISTANT: &str = "label_assistant";
const REPORT_SPAM: &str = "report_spam";
const UNREPORT_SPAM: &str = "unreport_spam";

fn not_offered<T>() -> Result<T, Failure> {
    Err(invalid("This mail account does not offer that"))
}

/// The user's mailbox behind the nine tools: the Gmail API with a refresh token, IMAP with an app password (ADR 0089),
/// or a mail account at another IMAP server. There is one method for each tool, so no way can do more than another.
/// Every mail account searches and reads; it refuses each tool it has no method for, so another account changes no label.
#[allow(async_fn_in_trait)]
pub trait Mailbox {
    async fn search(&self, query: &str, max_results: u32) -> Result<Vec<MessageSummary>, Failure> {
        Ok(self.search_page(query, max_results, None).await?.messages)
    }

    async fn search_page(
        &self,
        query: &str,
        max_results: u32,
        page_token: Option<&str>,
    ) -> Result<SearchPage, Failure>;

    async fn get(&self, id: &str) -> Result<MessageDetail, Failure>;

    async fn list_labels(&self) -> Result<Vec<Label>, Failure> {
        not_offered()
    }

    async fn modify_labels(
        &self,
        _message_id: &str,
        _add: &[String],
        _remove: &[String],
    ) -> Result<LabelChange, Failure> {
        not_offered()
    }

    async fn label_assistant(&self, _message_id: &str) -> Result<LabelChange, Failure> {
        not_offered()
    }

    async fn archive(&self, _message_id: &str) -> Result<InboxChange, Failure> {
        not_offered()
    }

    async fn unarchive(&self, _message_id: &str) -> Result<InboxChange, Failure> {
        not_offered()
    }

    async fn report_spam(&self, _message_id: &str) -> Result<SpamChange, Failure> {
        not_offered()
    }

    async fn unreport_spam(&self, _message_id: &str) -> Result<SpamChange, Failure> {
        not_offered()
    }
}

fn tools() -> Value {
    json!([
        {
            "name": SEARCH_MESSAGES,
            "description": "Search the user's Gmail with Gmail search syntax. Returns id, thread_id, from, subject, date and snippet per hit.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Gmail search query, for example: from:anna newer_than:7d" },
                    "max_results": {
                        "type": "integer",
                        "description": format!("Number of hits, 1 to {MAX_RESULTS}. Default {DEFAULT_RESULTS}.")
                    }
                },
                "required": ["query"]
            }
        },
        {
            "name": GET_MESSAGE,
            "description": "Read one Gmail message by id. Returns its headers and plain-text body.",
            "inputSchema": {
                "type": "object",
                "properties": { "id": { "type": "string", "description": "Message id from search_messages" } },
                "required": ["id"]
            }
        },
        {
            "name": LIST_LABELS,
            "description": "List the user's Gmail labels. Returns id, name and type (system or user) per label.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": MODIFY_LABELS,
            "description": "Apply and remove existing Gmail labels on one message, by label name. User labels, STARRED, IMPORTANT and UNREAD are allowed. Cannot create labels, archive or delete.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "message_id": { "type": "string", "description": "Message id from search_messages" },
                    "add": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": format!("Names of labels to apply, at most {MAX_LABEL_NAMES}")
                    },
                    "remove": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": format!("Names of labels to remove, at most {MAX_LABEL_NAMES}")
                    }
                },
                "required": ["message_id"]
            }
        },
        {
            "name": ARCHIVE_MESSAGE,
            "description": "Archive one Gmail message: remove it from the inbox. It stays in All Mail. Changes nothing else.",
            "inputSchema": {
                "type": "object",
                "properties": { "message_id": { "type": "string", "description": "Message id from search_messages" } },
                "required": ["message_id"]
            }
        },
        {
            "name": UNARCHIVE_MESSAGE,
            "description": "Move one archived Gmail message back to the inbox. Changes nothing else.",
            "inputSchema": {
                "type": "object",
                "properties": { "message_id": { "type": "string", "description": "Message id from search_messages" } },
                "required": ["message_id"]
            }
        },
        {
            "name": LABEL_ASSISTANT,
            "description": "Apply the Gmail label \"Assistant\" to one message, and create the label when it does not exist. Takes no label name. Changes nothing else.",
            "inputSchema": {
                "type": "object",
                "properties": { "message_id": { "type": "string", "description": "Message id from search_messages" } },
                "required": ["message_id"]
            }
        },
        {
            "name": REPORT_SPAM,
            "description": "Move one Gmail message to Spam: take it out of the inbox. Gmail deletes mail in Spam after 30 days. Changes nothing else.",
            "inputSchema": {
                "type": "object",
                "properties": { "message_id": { "type": "string", "description": "Message id from search_messages" } },
                "required": ["message_id"]
            }
        },
        {
            "name": UNREPORT_SPAM,
            "description": "Move one Gmail message in Spam back to the inbox. Changes nothing else.",
            "inputSchema": {
                "type": "object",
                "properties": { "message_id": { "type": "string", "description": "Message id from search_messages" } },
                "required": ["message_id"]
            }
        }
    ])
}

/// Serves MCP on `input` and `output` until `input` ends. Requests are answered one at a time, in order.
pub async fn serve(
    gmail: &impl Mailbox,
    input: impl AsyncBufRead + Unpin,
    mut output: impl AsyncWrite + Unpin,
) -> std::io::Result<()> {
    let mut lines = input.lines();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        if let Some(answer) = answer(gmail, &line).await {
            let mut bytes = serde_json::to_vec(&answer).expect("an answer serialises");
            bytes.push(b'\n');
            output.write_all(&bytes).await?;
            output.flush().await?;
        }
    }
    Ok(())
}

async fn answer(gmail: &impl Mailbox, line: &str) -> Option<Value> {
    let Ok(message) = serde_json::from_str::<Value>(line) else {
        return Some(error(Value::Null, -32700, "Parse error"));
    };
    let id = message.get("id").cloned()?;
    let method = message.get("method").and_then(Value::as_str)?;
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
        "initialize" => result(id, initialize(&params)),
        "ping" => result(id, json!({})),
        "tools/list" => result(id, json!({ "tools": tools() })),
        "tools/call" => match params.get("name").and_then(Value::as_str) {
            Some(name) => {
                let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
                result(id, call(gmail, name, &arguments).await)
            }
            None => error(id, -32602, "Invalid params"),
        },
        _ => error(id, -32601, "Method not found"),
    })
}

fn initialize(params: &Value) -> Value {
    let requested = params.get("protocolVersion").and_then(Value::as_str);
    let version = requested.filter(|v| PROTOCOL_VERSIONS.contains(v)).unwrap_or(PROTOCOL_VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "connector-gmail", "version": env!("CARGO_PKG_VERSION") },
    })
}

fn result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn text_result(text: String, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

/// Logs the tool name, the outcome and the duration to stderr. Never the arguments or the mail.
async fn call(gmail: &impl Mailbox, name: &str, arguments: &Value) -> Value {
    let started = Instant::now();
    let outcome = match name {
        SEARCH_MESSAGES => search(gmail, arguments).await,
        GET_MESSAGE => get_message(gmail, arguments).await,
        LIST_LABELS => to_json(gmail.list_labels().await),
        MODIFY_LABELS => modify_labels(gmail, arguments).await,
        ARCHIVE_MESSAGE => inbox(gmail, arguments, false).await,
        UNARCHIVE_MESSAGE => inbox(gmail, arguments, true).await,
        LABEL_ASSISTANT => label_assistant(gmail, arguments).await,
        REPORT_SPAM => spam(gmail, arguments, true).await,
        UNREPORT_SPAM => spam(gmail, arguments, false).await,
        unknown => return text_result(format!("Tool {unknown} not found"), true),
    };
    eprintln!("tool={name} ok={} ms={}", outcome.is_ok(), started.elapsed().as_millis());
    match outcome {
        Ok(text) => text_result(text, false),
        Err(failure) => text_result(failure.to_string(), true),
    }
}

fn to_json(value: Result<impl Serialize, Failure>) -> Result<String, Failure> {
    Ok(serde_json::to_string(&value?).expect("a result serialises"))
}

async fn search(gmail: &impl Mailbox, arguments: &Value) -> Result<String, Failure> {
    let query = string_argument(arguments, "query")?;
    if query.trim().is_empty() {
        return Err(invalid("query must not be blank"));
    }
    if query.chars().count() > MAX_QUERY_CHARS {
        return Err(invalid(format!("query must be at most {MAX_QUERY_CHARS} characters")));
    }
    let max_results = max_results_argument(arguments)?.clamp(1, MAX_RESULTS) as u32;
    // The model does not know page_token: its schema does not list it, and without it the answer is the bare list.
    match arguments.get("page_token") {
        None | Some(Value::Null) => to_json(gmail.search(&query, max_results).await),
        Some(Value::String(token)) => to_json(gmail.search_page(&query, max_results, Some(token)).await),
        Some(_) => Err(invalid("page_token must be a string")),
    }
}

async fn get_message(gmail: &impl Mailbox, arguments: &Value) -> Result<String, Failure> {
    to_json(gmail.get(&string_argument(arguments, "id")?).await)
}

async fn modify_labels(gmail: &impl Mailbox, arguments: &Value) -> Result<String, Failure> {
    let message_id = string_argument(arguments, "message_id")?;
    let add = string_list_argument(arguments, "add")?;
    let remove = string_list_argument(arguments, "remove")?;
    to_json(gmail.modify_labels(&message_id, &add, &remove).await)
}

/// Reads `message_id` only: any other argument, a label name included, is ignored.
async fn label_assistant(gmail: &impl Mailbox, arguments: &Value) -> Result<String, Failure> {
    to_json(gmail.label_assistant(&string_argument(arguments, "message_id")?).await)
}

/// Reads `message_id` only: any other argument is ignored.
async fn inbox(gmail: &impl Mailbox, arguments: &Value, in_inbox: bool) -> Result<String, Failure> {
    let message_id = string_argument(arguments, "message_id")?;
    if in_inbox {
        to_json(gmail.unarchive(&message_id).await)
    } else {
        to_json(gmail.archive(&message_id).await)
    }
}

/// Reads `message_id` only: any other argument is ignored.
async fn spam(gmail: &impl Mailbox, arguments: &Value, report: bool) -> Result<String, Failure> {
    let message_id = string_argument(arguments, "message_id")?;
    if report {
        to_json(gmail.report_spam(&message_id).await)
    } else {
        to_json(gmail.unreport_spam(&message_id).await)
    }
}

fn string_argument(arguments: &Value, name: &str) -> Result<String, Failure> {
    arguments
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| invalid(format!("{name} must be a string")))
}

fn string_list_argument(arguments: &Value, name: &str) -> Result<Vec<String>, Failure> {
    let refused = || invalid(format!("{name} must be a list of strings"));
    match arguments.get(name) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => {
            items.iter().map(|item| item.as_str().map(str::to_string).ok_or_else(refused)).collect()
        }
        Some(_) => Err(refused()),
    }
}

/// An integer, or a string that spells one, in the 32-bit range.
fn max_results_argument(arguments: &Value) -> Result<i64, Failure> {
    let value = match arguments.get("max_results") {
        None | Some(Value::Null) => return Ok(DEFAULT_RESULTS),
        Some(Value::Number(n)) => n.as_i64(),
        Some(Value::String(s)) => s.parse::<i64>().ok(),
        Some(_) => None,
    };
    value
        .and_then(|v| i32::try_from(v).ok())
        .map(i64::from)
        .ok_or_else(|| invalid("max_results must be an integer"))
}
