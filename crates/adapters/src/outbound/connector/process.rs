use std::collections::HashMap;
use std::process::Stdio;
use std::time::Duration;

use pa_application::port::outbound::ConnectorError;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

const PROTOCOL_VERSION: &str = "2025-06-18";

struct Running {
    child: Child,
    stdin: ChildStdin,
    stdout: Lines<BufReader<ChildStdout>>,
    next_id: u64,
    environment: u64,
}

/// What a Connector answered to one tool call: its text content, and whether it reported an error.
pub struct ToolResult {
    pub text: String,
    pub is_error: bool,
}

/// The Connector child process and the MCP client that speaks to it over its stdin and stdout. It starts at the
/// first call. A process that died is started again by the call that finds it dead, and one that does not answer in
/// time is stopped, so the next call starts a fresh one. The process gets only the given environment: no secret
/// reaches it by inheritance. Logs name the outcome and the duration, never arguments or content.
pub struct ConnectorProcess {
    command: Vec<String>,
    /// Numbered, so a process that started with an earlier one is replaced by the next call.
    environment: std::sync::Mutex<(u64, HashMap<String, String>)>,
    call_timeout: Duration,
    running: Mutex<Option<Running>>,
}

fn failed(text: &str) -> ConnectorError {
    ConnectorError(text.into())
}

impl ConnectorProcess {
    pub fn new(command: Vec<String>, environment: HashMap<String, String>, call_timeout: Duration) -> Self {
        Self {
            command,
            environment: std::sync::Mutex::new((0, environment)),
            call_timeout,
            running: Mutex::new(None),
        }
    }

    /// Calls the tool with the JSON object `arguments`.
    pub async fn call_tool(&self, tool: &str, arguments: Value) -> Result<ToolResult, ConnectorError> {
        let mut running = self.running.lock().await;
        let alive = match running.as_mut() {
            Some(current) => {
                current.environment == self.environment.lock().expect("the lock is not poisoned").0
                    && matches!(current.child.try_wait(), Ok(None))
            }
            None => false,
        };
        if !alive {
            let restart = running.is_some();
            if let Some(mut dead) = running.take() {
                let _ = dead.child.start_kill();
            }
            *running = Some(self.start().await?);
            tracing::info!(restart, "connector process started");
        }
        let current = running.as_mut().expect("started above");
        let params = json!({ "name": tool, "arguments": arguments });
        match tokio::time::timeout(self.call_timeout, request(current, "tools/call", params)).await {
            Ok(Ok(result)) => Ok(ToolResult {
                text: result["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|c| c["type"] == "text")
                    .filter_map(|c| c["text"].as_str())
                    .collect(),
                is_error: result["isError"].as_bool().unwrap_or(false),
            }),
            Ok(Err(e)) => {
                if let Some(mut broken) = running.take() {
                    let _ = broken.child.start_kill();
                }
                Err(e)
            }
            Err(_) => {
                // A Connector that does not answer is stopped, so the next call starts a fresh one.
                if let Some(mut hung) = running.take() {
                    let _ = hung.child.start_kill();
                }
                Err(failed("The Connector did not answer in time"))
            }
        }
    }

    /// Uses `environment` from the next call on. A call under way ends with the one it started with. It does not wait,
    /// so nothing can come between the change and its caller.
    pub fn use_environment(&self, environment: HashMap<String, String>) {
        {
            let mut current = self.environment.lock().expect("the lock is not poisoned");
            *current = (current.0 + 1, environment);
        }
        if let Ok(mut running) = self.running.try_lock()
            && let Some(mut idle) = running.take()
        {
            let _ = idle.child.start_kill();
        }
    }

    #[cfg(test)]
    pub(super) async fn runs(&self) -> bool {
        self.running.lock().await.is_some()
    }

    /// Stops the process.
    pub async fn stop(&self) {
        if let Some(mut current) = self.running.lock().await.take() {
            let _ = current.child.kill().await;
        }
    }

    async fn start(&self) -> Result<Running, ConnectorError> {
        let (program, args) =
            self.command.split_first().ok_or_else(|| failed("No Connector command is set"))?;
        let (number, environment) = self.environment.lock().expect("the lock is not poisoned").clone();
        let mut child = spawn(program, args, &environment)?;
        let stdin = child.stdin.take().ok_or_else(|| failed("The Connector process has no input"))?;
        let stdout = child.stdout.take().ok_or_else(|| failed("The Connector process has no output"))?;
        let mut running =
            Running { child, stdin, stdout: BufReader::new(stdout).lines(), next_id: 1, environment: number };
        let handshake = async {
            let params = json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": { "name": "personal-assistant", "version": env!("CARGO_PKG_VERSION") },
            });
            request(&mut running, "initialize", params).await?;
            send(&mut running, &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await
        };
        match tokio::time::timeout(Duration::from_secs(30), handshake).await {
            Ok(Ok(())) => Ok(running),
            _ => {
                let _ = running.child.start_kill();
                Err(failed("The Connector process did not answer its handshake"))
            }
        }
    }
}

/// The lines a Connector program writes to its stdout.
pub(super) type Output = Lines<BufReader<ChildStdout>>;

/// Starts a Connector program with only `environment`. It is killed when the handle is dropped.
pub(super) fn spawn(
    program: &str,
    args: &[String],
    environment: &HashMap<String, String>,
) -> Result<Child, ConnectorError> {
    Command::new(program)
        .args(args)
        .env_clear()
        .envs(environment)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| failed("The Connector process did not start"))
}

async fn send(running: &mut Running, message: &Value) -> Result<(), ConnectorError> {
    let mut line = serde_json::to_vec(message).expect("a message serialises");
    line.push(b'\n');
    running.stdin.write_all(&line).await.map_err(|_| failed("The Connector did not take the request"))?;
    running.stdin.flush().await.map_err(|_| failed("The Connector did not take the request"))
}

/// Sends one JSON-RPC request and reads lines until its response. Notifications are skipped, and a ping from the
/// Connector is answered.
async fn request(running: &mut Running, method: &str, params: Value) -> Result<Value, ConnectorError> {
    let id = running.next_id;
    running.next_id += 1;
    send(running, &json!({ "id": id, "jsonrpc": "2.0", "method": method, "params": params })).await?;
    loop {
        let line = running
            .stdout
            .next_line()
            .await
            .map_err(|_| failed("The Connector did not answer"))?
            .ok_or_else(|| failed("The Connector process ended"))?;
        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
        if message.get("method").and_then(Value::as_str) == Some("ping")
            && let Some(ping) = message.get("id")
        {
            send(running, &json!({ "jsonrpc": "2.0", "id": ping, "result": {} })).await?;
            continue;
        }
        if message.get("id").and_then(Value::as_u64) != Some(id) || message.get("method").is_some() {
            continue;
        }
        if message.get("error").is_some() {
            return Err(failed("The Connector refused the request"));
        }
        return Ok(message.get("result").cloned().unwrap_or(Value::Null));
    }
}
