//! Runs the real Connector binary and speaks MCP to it over its stdin and stdout.

use std::process::Stdio;

use serde_json::{Value, json};
use tempfile::NamedTempFile;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

use super::google::FakeGoogle;
use super::imap::{ADDRESS, APP_PASSWORD, FakeImap, LOGIN};

pub const BINARY: &str = env!("CARGO_BIN_EXE_connector-gmail");

/// Nothing the Connector writes to stderr may carry a secret, a query or mail text, in any test.
pub const FORBIDDEN_IN_STDERR: [&str; 12] = [
    ADDRESS,
    APP_PASSWORD,
    LOGIN,
    "fake-refresh-token",
    "fake-access-token",
    "fake-client-secret",
    "newer_than",
    "INV-0001",
    "PKG-42",
    "LEAK-MARKER",
    "Label_1",
    "Paid",
];

pub struct ToolResult {
    pub text: String,
    pub is_error: bool,
}

impl ToolResult {
    pub fn json(&self) -> Value {
        assert!(!self.is_error, "the tool failed: {}", self.text);
        serde_json::from_str(&self.text).unwrap()
    }
}

pub struct ConnectorProcess {
    child: Child,
    stdin: ChildStdin,
    stdout: Lines<BufReader<ChildStdout>>,
    stderr: NamedTempFile,
    next_id: u64,
}

impl ConnectorProcess {
    pub async fn start(google: &FakeGoogle) -> Self {
        Self::start_at(&google.base_url()).await
    }

    /// With both base URLs at `base_url`.
    pub async fn start_at(base_url: &str) -> Self {
        Self::start_with(&[
            ("GMAIL_CLIENT_ID", "fake-client-id"),
            ("GMAIL_CLIENT_SECRET", "fake-client-secret"),
            ("GMAIL_REFRESH_TOKEN", "fake-refresh-token"),
            ("GMAIL_API_BASE_URL", base_url),
            ("GMAIL_OAUTH_BASE_URL", base_url),
        ])
        .await
    }

    pub async fn start_imap(imap: &FakeImap) -> Self {
        Self::start_with(&[
            ("GMAIL_ADDRESS", ADDRESS),
            ("GMAIL_APP_PASSWORD", APP_PASSWORD),
            ("GMAIL_IMAP_URL", &imap.url()),
        ])
        .await
    }

    /// The mail account `mail-work` at a plain IMAP server.
    pub async fn start_mail_account(imap: &FakeImap) -> Self {
        Self::start_with(&[
            ("MAIL_ACCOUNT", "mail-work"),
            ("MAIL_ADDRESS", ADDRESS),
            ("MAIL_PASSWORD", APP_PASSWORD),
            ("MAIL_IMAP_HOST", "imap.example.org"),
            ("MAIL_IMAP_URL", &imap.url()),
        ])
        .await
    }

    async fn start_with(environment: &[(&str, &str)]) -> Self {
        let stderr = NamedTempFile::new().unwrap();
        let mut child = Command::new(BINARY)
            .env_clear()
            .envs(environment.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(stderr.reopen().unwrap())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut process = Self { child, stdin, stdout, stderr, next_id: 1 };
        let init = process
            .request(
                "initialize",
                json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test-client", "version": "0" } }),
            )
            .await;
        assert_eq!(init["result"]["serverInfo"]["name"], "connector-gmail");
        process.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await;
        process
    }

    pub async fn list_tools(&mut self) -> Vec<Value> {
        self.request("tools/list", json!({})).await["result"]["tools"].as_array().unwrap().clone()
    }

    pub async fn call(&mut self, tool: &str, arguments: Value) -> ToolResult {
        let answer = self.request("tools/call", json!({ "name": tool, "arguments": arguments })).await;
        let result = &answer["result"];
        let text = result["content"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["type"] == "text")
            .filter_map(|c| c["text"].as_str())
            .collect();
        ToolResult { text, is_error: result["isError"].as_bool().unwrap_or(false) }
    }

    pub async fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).await;
        loop {
            let line = self.stdout.next_line().await.unwrap().expect("the Connector answers");
            let message: Value = serde_json::from_str(&line).unwrap();
            if message["id"] == id {
                return message;
            }
        }
    }

    pub async fn send(&mut self, message: Value) {
        let mut line = serde_json::to_vec(&message).unwrap();
        line.push(b'\n');
        self.stdin.write_all(&line).await.unwrap();
        self.stdin.flush().await.unwrap();
    }

    /// Ends the process by closing its input and checks what it wrote to stderr.
    pub async fn close(mut self) -> String {
        drop(self.stdin);
        let status = tokio::time::timeout(std::time::Duration::from_secs(5), self.child.wait()).await;
        assert!(matches!(status, Ok(Ok(s)) if s.success()), "the Connector ends when its input ends");
        let stderr = std::fs::read_to_string(self.stderr.path()).unwrap();
        let leaked: Vec<&str> = FORBIDDEN_IN_STDERR.into_iter().filter(|f| stderr.contains(f)).collect();
        assert!(leaked.is_empty(), "Connector stderr contained: {leaked:?}");
        stderr
    }
}
