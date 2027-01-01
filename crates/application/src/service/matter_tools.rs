//! The Lookup the model reads the user's decisions with in a turn (ADR 0102).

use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::connector::{ConnectorTool, ToolKind};
use pa_domain::matter::{ItemKind, Matter, MatterState};
use pa_domain::vault::text;
use serde_json::Value;

use crate::port::outbound::{Connector, ConnectorError, MatterStore, StoreError};
use crate::settings::LiveSettings;

const NAME: &str = "decisions";
/// How many decisions one call returns at most.
const MAX_RESULTS: usize = 20;
const MAX_TEXT: usize = 300;

/// The Matters as a Lookup inside the Custody Boundary, like those of the Vault: no Approval and no Disclosure. What it
/// returns can hold text of a mail or a note, so it reaches the model as marked data. On offer while the chief of staff
/// is on.
pub struct MatterTools {
    store: Arc<dyn MatterStore>,
    settings: LiveSettings,
}

impl MatterTools {
    pub fn new(store: Arc<dyn MatterStore>, settings: LiveSettings) -> Self {
        Self { store, settings }
    }
}

/// What the user decided about the notes that `reading` names, one line each, newest first. Empty while the chief of
/// staff is off. A note does not change when the user decides, so what the model reads there can be out of date.
pub(super) fn decided_about_notes(
    store: &dyn MatterStore,
    settings: &LiveSettings,
    reading: &str,
) -> Result<String, StoreError> {
    let all = settings.get();
    if !all.chief_of_staff.enabled {
        return Ok(String::new());
    }
    let named = |matter: &Matter| {
        matter.sources.iter().any(|source| {
            source.kind == ItemKind::Note
                && source.target.as_deref().is_some_and(|path| reading.contains(path))
        })
    };
    let mut matters: Vec<Matter> = store
        .matters()?
        .into_iter()
        .filter(|matter| matter.state == MatterState::Answered && named(matter))
        .collect();
    matters.sort_by_key(|matter| std::cmp::Reverse(matter.closed_at));
    Ok(matters
        .iter()
        .take(MAX_RESULTS)
        .filter_map(|matter| {
            let day = matter.closed_at?.with_timezone(&all.place.zone).date_naive();
            let choice = text(&matter.choice()?, MAX_TEXT);
            Some(format!("[The user decided on {day}: {} {choice}]\n", matter.title))
        })
        .collect())
}

fn holds(matter: &Matter, words: &[String]) -> bool {
    let sources = matter.sources.iter().map(|source| source.label.as_str());
    let options = matter.options.iter().map(|option| option.label.as_str());
    let choice = matter.choice().unwrap_or_default();
    let all: Vec<&str> =
        [matter.title.as_str(), &matter.context, &choice].into_iter().chain(sources).chain(options).collect();
    let all = all.join(" ").to_lowercase();
    words.iter().all(|word| all.contains(word))
}

#[async_trait]
impl Connector for MatterTools {
    fn name(&self) -> &str {
        NAME
    }

    fn enabled(&self) -> bool {
        self.settings.get().chief_of_staff.enabled
    }

    fn within_custody(&self) -> bool {
        true
    }

    fn tools(&self) -> Vec<ConnectorTool> {
        vec![ConnectorTool {
            name: "search".into(),
            description: "Look up what the user decided in Decisions, the list of the chief of staff, newest first: the question, the day, what they chose and what came of it. It also lists the questions that are still open. Use it first, before the notes, for every question about what the user decided, chose, picked or agreed to, and for what waits for a decision. A note can still hold the question after the user answered it here. Use it also before you advise on something they may have decided already. It changes nothing: the user answers in Decisions.".into(),
            parameters_schema: r#"{"type":"object","properties":{"query":{"type":"string","description":"One or two words the decision is about, such as a name. Leave it out for the newest decisions."}}}"#.into(),
            kind: ToolKind::Lookup,
            choices: Vec::new(),
        }]
    }

    async fn call(&self, _tool: &str, raw: &str) -> Result<String, ConnectorError> {
        let arguments: Value = serde_json::from_str(if raw.trim().is_empty() { "{}" } else { raw })
            .map_err(|_| ConnectorError("The arguments are not a JSON object".into()))?;
        let words: Vec<String> = arguments["query"]
            .as_str()
            .unwrap_or_default()
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(String::from)
            .collect();
        let mut matters: Vec<Matter> = self
            .store
            .matters()
            .map_err(|_| ConnectorError("The decisions could not be read".into()))?
            .into_iter()
            .filter(|matter| matter.state == MatterState::Open || matter.choice().is_some())
            .collect();
        if matters.is_empty() {
            return Ok("The user has not decided anything there yet, and nothing is open.".into());
        }
        // Still open first, then the last closed.
        matters.sort_by_key(|matter| (matter.closed_at.is_some(), std::cmp::Reverse(matter.closed_at)));
        let found: Vec<&Matter> = matters.iter().filter(|matter| holds(matter, &words)).collect();
        let (note, shown) = if found.is_empty() {
            ("No decision holds all those words. These are the newest:\n", matters.iter().collect())
        } else {
            ("", found)
        };
        let zone = self.settings.get().place.zone;
        let lines: Vec<String> = shown
            .into_iter()
            .take(MAX_RESULTS)
            .map(|matter| {
                let from: Vec<&str> = matter.sources.iter().map(|source| source.label.as_str()).collect();
                let from = text(&from.join(", "), MAX_TEXT);
                let (Some(choice), Some(at)) = (matter.choice(), matter.closed_at) else {
                    return format!("- Still open: {} About: {from}.", matter.title);
                };
                let day = at.with_timezone(&zone).date_naive();
                let outcome = matter.outcome.as_deref().filter(|_| matter.state == MatterState::Answered);
                format!(
                    "- {day}: {} The user chose: {}. {} About: {from}.",
                    matter.title,
                    text(&choice, MAX_TEXT),
                    outcome.unwrap_or_default()
                )
            })
            .collect();
        Ok(format!("{note}{}", lines.join("\n")))
    }
}
