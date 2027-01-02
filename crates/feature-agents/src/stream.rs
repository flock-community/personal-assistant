//! Reads what an agent writes while it works, one JSON value on each line: the steps it takes and its answer. A line that
//! is not understood is skipped, so a new kind of event does no harm.

use std::path::PathBuf;

use pa_application::port::outbound::OnStep;
use pa_domain::delegation::{Agent, StepKind, plain_text};
use serde_json::Value;

pub struct Follower {
    agent: Agent,
    /// The working copy, under each of its names. It is left out of the paths in the steps.
    copies: Vec<PathBuf>,
    answers: Vec<String>,
    /// What the agent said went wrong, until something after it went well.
    problem: Option<String>,
    heard: bool,
}

impl Follower {
    pub fn new(agent: Agent, copies: Vec<PathBuf>) -> Self {
        Self { agent, copies, answers: Vec::new(), problem: None, heard: false }
    }

    pub fn line(&mut self, line: &str, on_step: OnStep<'_>) {
        // An extension of Pi can write a notification for the terminal in front of an event.
        let Ok(event) = serde_json::from_str::<Value>(plain_text(line).trim()) else { return };
        self.heard = true;
        match self.agent {
            Agent::Pi => self.pi(&event, on_step),
            Agent::Claude => self.claude(&event, on_step),
        }
    }

    fn pi(&mut self, event: &Value, on_step: OnStep<'_>) {
        let message = &event["message"];
        match event["type"].as_str() {
            Some("message_end") if message["role"] == "assistant" => {
                let text = said(&message["content"], on_step);
                let failed = matches!(message["stopReason"].as_str(), Some("error" | "aborted"));
                self.problem =
                    failed.then(|| message["errorMessage"].as_str().unwrap_or("It was cut off.").to_string());
                // The last Message is the answer. The ones before it said what comes next.
                if !text.is_empty() {
                    self.answers = vec![text];
                }
            }
            Some("tool_execution_start") => {
                self.tool(event["toolName"].as_str().unwrap_or("a tool"), &event["args"], on_step);
            }
            _ => {}
        }
    }

    fn claude(&mut self, event: &Value, on_step: OnStep<'_>) {
        match (event["type"].as_str(), event["subtype"].as_str()) {
            (Some("assistant"), _) => {
                let content = &event["message"]["content"];
                said(content, on_step);
                for block in content.as_array().into_iter().flatten().filter(|b| b["type"] == "tool_use") {
                    self.tool(block["name"].as_str().unwrap_or("a tool"), &block["input"], on_step);
                }
            }
            (Some("system"), Some("permission_denied")) => {
                let tool = event["tool_name"].as_str().unwrap_or("a tool");
                on_step(StepKind::Did, &format!("Was not allowed to use {tool}"));
            }
            // Work in the background can start another turn, with a result of its own.
            (Some("result"), _) => {
                let text = event["result"].as_str().unwrap_or_default().to_string();
                if event["is_error"].as_bool().unwrap_or(false) {
                    self.problem = Some(text);
                } else {
                    self.problem = None;
                    self.answers.push(text);
                }
            }
            _ => {}
        }
    }

    fn tool(&self, name: &str, args: &Value, on_step: OnStep<'_>) {
        let label = match name.to_lowercase().as_str() {
            "read" => "Read",
            "write" => "Write",
            "edit" | "multiedit" | "notebookedit" => "Edit",
            "bash" => "Run",
            "grep" | "glob" | "find" => "Search",
            _ => name,
        };
        let about = [
            "command",
            "file_path",
            "notebook_path",
            "path",
            "pattern",
            "query",
            "url",
            "description",
            "skill",
        ]
        .iter()
        .find_map(|key| args[key].as_str())
        .unwrap_or_default();
        let mut about = about.to_string();
        for copy in &self.copies {
            about = about.replace(&format!("{}/", copy.display()), "");
        }
        on_step(StepKind::Did, format!("{label} {about}").trim());
    }

    /// The answer, or what the agent said went wrong, if it said anything.
    pub fn answer(self, ended_well: bool) -> Result<String, Option<String>> {
        match self.problem {
            Some(problem) => Err(Some(problem).filter(|text| !text.trim().is_empty())),
            None if ended_well && self.heard => Ok(self.answers.join("\n\n")),
            None => Err(None),
        }
    }
}

/// Tells each text in the content of a Message, and returns them together.
fn said(content: &Value, on_step: OnStep<'_>) -> String {
    let texts: Vec<&str> = content
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .filter(|text| !text.trim().is_empty())
        .collect();
    for text in &texts {
        on_step(StepKind::Said, text);
    }
    texts.join("\n\n")
}
