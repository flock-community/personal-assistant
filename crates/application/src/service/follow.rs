//! The Delegations as a Decision source of the chief of staff (ADR 0106): what an agent finished, what it could not, and
//! an agent that is silent. An answer stops an agent or writes a draft. It never starts one.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use pa_domain::connector::{ConnectorTool, ToolKind};
use pa_domain::delegation::{AGENTS, Delegation, DelegationState, MAX_STEPS, checked_brief};
use pa_domain::follow::{FollowUp, Question, again_brief, more_brief, question, subject};
use pa_domain::matter::MatterAnswer;
use pa_domain::vault::text;

use super::Delegator;
use crate::port::outbound::{
    Connector, ConnectorError, DecisionError, DecisionSource, OpenDecision, StoreError,
};
use crate::settings::LiveSettings;

/// What the draft says it was proposed by.
const PROPOSER: &str = "the chief of staff";
/// How many pieces of work the progress names at most.
const MAX_LISTED: usize = 10;
const MAX_ANSWER: usize = 600;
const MAX_STEP: usize = 200;

pub struct FollowedAgents(pub Arc<Delegator>);

fn unread(_: StoreError) -> DecisionError {
    DecisionError::Failed("The work of the agents could not be read.".into())
}

impl FollowedAgents {
    fn question(&self, delegation: &Delegation) -> Result<Option<Question>, StoreError> {
        let mut last = None;
        if delegation.state == DelegationState::Working {
            let steps = self.0.ports.delegations.steps(delegation.id)?;
            // Later steps are not kept, so the last one does not say when it was last busy.
            if steps.len() >= MAX_STEPS {
                return Ok(None);
            }
            last = steps.last().map(|step| step.at);
        }
        Ok(question(delegation, last, self.0.ports.clock.now()))
    }

    fn last_step(&self, delegation: &Delegation) -> Result<Option<(DateTime<Utc>, String)>, StoreError> {
        Ok(self.0.ports.delegations.steps(delegation.id)?.pop().map(|step| (step.at, step.text)))
    }

    /// Whether there is work to tell about.
    fn any(&self) -> bool {
        self.0.agents().on()
            && self
                .0
                .ports
                .delegations
                .delegations()
                .is_ok_and(|all| all.iter().any(|d| d.state != DelegationState::Draft))
    }

    /// What each agent works on and what came of the last work, newest first, one line each, for the model.
    fn progress(&self) -> Result<String, StoreError> {
        let now = self.0.ports.clock.now();
        let mut lines = Vec::new();
        for delegation in self.0.ports.delegations.delegations()?.iter().rev().take(MAX_LISTED) {
            let minutes = |at: Option<DateTime<Utc>>| at.map_or(0, |at| (now - at).num_minutes().max(0));
            let state = match delegation.state {
                DelegationState::Draft => "a draft the user has not handed over".to_string(),
                DelegationState::Waiting => "waits for the work before it".to_string(),
                DelegationState::Working => {
                    let did = match self.last_step(delegation)? {
                        Some((at, step)) => {
                            format!("last step {} minutes ago: {}", minutes(Some(at)), text(&step, MAX_STEP))
                        }
                        None => "no step yet".into(),
                    };
                    format!("works for {} minutes, {did}", minutes(delegation.started_at))
                }
                state => {
                    let parts = [delegation.changes.as_deref(), delegation.result.as_deref()];
                    let came = parts.into_iter().flatten().collect::<Vec<_>>().join(" ");
                    let ago = minutes(delegation.ended_at);
                    format!("{} {ago} minutes ago. {}", state.name(), text(&came, MAX_ANSWER))
                }
            };
            let folder =
                delegation.folder.as_deref().and_then(|f| f.rsplit('/').next()).unwrap_or("no folder");
            lines.push(format!(
                "- {} in {folder}, \"{}\": {state}",
                delegation.agent_name(),
                subject(delegation)
            ));
        }
        Ok(if lines.is_empty() { "No work was handed to an agent.".into() } else { lines.join("\n") })
    }

    fn draft(&self, from: &Delegation, brief: &str) -> Result<String, DecisionError> {
        let brief = checked_brief(brief)
            .ok_or_else(|| DecisionError::Failed("The text is too long to hand over.".into()))?;
        let draft = Delegation {
            agent: from.agent,
            folder: from.folder.clone(),
            ..self.0.draft(brief, Some(PROPOSER))
        };
        self.0.ports.delegations.save_delegation(&draft).map_err(unread)?;
        Ok("Put a draft in Agents. Read it there and hand it over; nothing was sent yet.".into())
    }
}

#[async_trait]
impl DecisionSource for FollowedAgents {
    fn id(&self) -> &str {
        AGENTS
    }

    fn name(&self) -> &str {
        "Agents"
    }

    async fn open(&self) -> Result<Vec<OpenDecision>, DecisionError> {
        let mut open = Vec::new();
        for delegation in self.0.ports.delegations.delegations().map_err(unread)? {
            let Some(asked) = self.question(&delegation).map_err(unread)? else { continue };
            open.push(OpenDecision {
                key: asked.key,
                title: asked.title,
                context: asked.context,
                options: asked
                    .options
                    .iter()
                    .map(|(_, label, then)| (label.to_string(), then.to_string()))
                    .collect(),
                recommended: asked.recommended,
                reason: asked.reason.into(),
                link: Some("#/agents".into()),
                since: asked.since,
            });
        }
        Ok(open)
    }

    async fn answer(&self, key: &str, answer: &MatterAnswer) -> Result<String, DecisionError> {
        for delegation in self.0.ports.delegations.delegations().map_err(unread)? {
            let Some(asked) = self.question(&delegation).map_err(unread)?.filter(|asked| asked.key == key)
            else {
                continue;
            };
            let words = answer.text.as_deref();
            let act = match answer.option {
                Some(index) => asked.options.get(index).map(|(act, _, _)| *act).ok_or(DecisionError::Gone)?,
                None if delegation.state.is_active() => {
                    return Err(DecisionError::Failed(
                        "An agent cannot get a message while it works. Choose one of the options.".into(),
                    ));
                }
                // Words alone say what comes next.
                None => FollowUp::More,
            };
            return match (act, words) {
                (FollowUp::Leave, _) => Ok("Nothing else changed.".into()),
                (FollowUp::Stop, _) => {
                    self.0.stop(delegation.id).map_err(unread)?;
                    Ok(format!("Stopped {}.", delegation.agent_name()))
                }
                (FollowUp::Again, _) => self.draft(&delegation, &again_brief(&delegation, words)),
                (FollowUp::More, Some(words)) => self.draft(&delegation, &more_brief(&delegation, words)),
                (FollowUp::More, None) => {
                    Err(DecisionError::Failed("Write what the agent must do next.".into()))
                }
            };
        }
        Err(DecisionError::Gone)
    }
}

/// How the work of the agents goes, as a Lookup inside the Custody Boundary like that of the Matters: no Approval and no
/// Disclosure, and what it returns reaches the model as marked data. On offer while the chief of staff is on and there
/// is work to tell about.
pub struct AgentProgress {
    agents: Arc<FollowedAgents>,
    settings: LiveSettings,
}

impl AgentProgress {
    pub fn new(agents: Arc<FollowedAgents>, settings: LiveSettings) -> Self {
        Self { agents, settings }
    }
}

#[async_trait]
impl Connector for AgentProgress {
    fn name(&self) -> &str {
        "delegations"
    }

    fn enabled(&self) -> bool {
        self.settings.get().chief_of_staff.enabled && self.agents.any()
    }

    fn within_custody(&self) -> bool {
        true
    }

    fn tools(&self) -> Vec<ConnectorTool> {
        vec![ConnectorTool {
            name: "progress".into(),
            description: "Look up how the work is going that the user handed to coding agents: what each one does now, when it last did something, and what came of the work that ended, newest first. Use it for every question about the progress or the result of an agent. It changes nothing.".into(),
            parameters_schema: r#"{"type":"object","properties":{}}"#.into(),
            kind: ToolKind::Lookup,
            choices: Vec::new(),
        }]
    }

    async fn call(&self, _tool: &str, _raw: &str) -> Result<String, ConnectorError> {
        self.agents.progress().map_err(|_| ConnectorError("The work of the agents could not be read".into()))
    }
}
