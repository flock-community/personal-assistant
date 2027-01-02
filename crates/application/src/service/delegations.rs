//! Delegations (ADR 0103): the one way to an external agent. The user approves a Brief, in a Session or in the Agents
//! view, the OutboundPort writes its Disclosure and calls the Connector here, and the agent works in the background. Its
//! answer is posted in the Session it was asked in.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use pa_domain::connector::{
    ApprovalChoice, ConnectorTool, ToolCall, ToolExchange, ToolKind, wrap_connector_content,
};
use pa_domain::delegation::{
    AGENTS, Agent, Delegation, DelegationState, HAND_OVER, MAX_STEP, MAX_STEPS, Step, StepKind,
    checked_brief, kept_result, plain_text,
};
use pa_domain::model::{ApprovalId, AssistantMessage, DelegationId, MessageId, SessionId};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::{MutexGuard, Notify};

use super::outbound::ButtonAct;
use super::{OutboundPort, Ports, kind as kind_of};
use crate::port::inbound::{DelegationProgress, DelegationRefusal, Delegations, DelegationsView};
use crate::port::outbound::{Acted, Agents, Connector, ConnectorError, StoreError, in_transaction};

/// How long an agent may work.
const LIMIT: Duration = Duration::from_secs(60 * 60);

/// The arguments of the call the user approves. `draft` is the draft the Agents view starts; the model cannot give it.
#[derive(Deserialize)]
struct HandOver {
    agent: String,
    folder: String,
    brief: String,
    draft: Option<String>,
}

/// Starts the approved Delegations, one at a time, and keeps what comes of them.
pub struct Delegator {
    pub(super) ports: Ports,
    /// Held while an agent works, so one works at a time and Erase Everything can wait for it.
    working: tokio::sync::Mutex<()>,
    /// The one that works now, and how it is told to stop.
    current: Mutex<Option<(DelegationId, Arc<Notify>)>>,
}

impl Delegator {
    pub fn new(ports: &Ports) -> Self {
        Self { ports: ports.clone(), working: tokio::sync::Mutex::new(()), current: Mutex::new(None) }
    }

    pub(super) fn agents(&self) -> &dyn Agents {
        &*self.ports.agents
    }

    fn find(&self, id: DelegationId) -> Result<Option<Delegation>, StoreError> {
        Ok(self.ports.delegations.delegations()?.into_iter().find(|d| d.id == id))
    }

    fn checked(&self, agent: &str, folder: &str, brief: &str) -> Result<(Agent, String), DelegationRefusal> {
        if !self.agents().on() {
            return Err(DelegationRefusal::Off);
        }
        let agent = Agent::from_id(agent).filter(|agent| self.agents().installed().contains(agent));
        let agent = agent.ok_or(DelegationRefusal::Agent)?;
        if !self.agents().folders().iter().any(|listed| listed == folder) {
            return Err(DelegationRefusal::Folder);
        }
        let brief = checked_brief(brief).ok_or(DelegationRefusal::Brief)?;
        Ok((agent, brief))
    }

    pub(super) fn draft(&self, brief: String, source: Option<&str>) -> Delegation {
        Delegation {
            id: DelegationId::mint(),
            session_id: None,
            source: source.map(Into::into),
            agent: None,
            folder: None,
            brief,
            state: DelegationState::Draft,
            branch: None,
            changes: None,
            result: None,
            created_at: self.ports.clock.now(),
            started_at: None,
            ended_at: None,
        }
    }

    /// Queues the approved work. Called by the Connector only, after the Disclosure.
    fn launch(self: &Arc<Self>, delegation: Delegation) -> Result<(), StoreError> {
        self.ports.delegations.save_delegation(&delegation)?;
        tracing::info!(delegation = %delegation.id, agent = delegation.agent.map(Agent::id), "a delegation was started");
        let delegator = self.clone();
        tokio::spawn(async move {
            if let Err(error) = delegator.run(delegation.id).await {
                tracing::warn!(error = kind_of(&error), "a delegation could not be kept");
            }
        });
        Ok(())
    }

    async fn run(&self, id: DelegationId) -> Result<(), StoreError> {
        let _working = self.working.lock().await;
        let stop = Arc::new(Notify::new());
        let (found, refused) = {
            // Under the lock `stop` takes, so a stop finds it waiting or working, and never in between.
            let mut current = self.current.lock().expect("the lock is not poisoned");
            let Some(mut found) = self.find(id)?.filter(|d| d.state == DelegationState::Waiting) else {
                return Ok(());
            };
            // The user can have changed the settings since they approved it: the work before it takes up to an hour.
            let agent = found.agent.map(Agent::id).unwrap_or_default();
            let refused =
                self.checked(agent, found.folder.as_deref().unwrap_or_default(), &found.brief).err();
            if refused.is_none() {
                found.state = DelegationState::Working;
                found.started_at = Some(self.ports.clock.now());
                self.ports.delegations.save_delegation(&found)?;
                *current = Some((id, stop.clone()));
            }
            (found, refused)
        };
        if let Some(refused) = refused {
            let why = match refused {
                DelegationRefusal::Off => "The agents were switched off before its turn came.",
                DelegationRefusal::Folder => "The folder was removed from the list before its turn came.",
                DelegationRefusal::Agent => "The agent was no longer on this computer when its turn came.",
                _ => "It could not start when its turn came.",
            };
            return self.end(found, DelegationState::Stopped, Some(why.into())).await;
        }
        let taken = AtomicUsize::new(0);
        let on_step = |kind: StepKind, text: &str| self.note(id, kind, text, &taken);
        let (state, result) = tokio::select! {
            worked = tokio::time::timeout(LIMIT, self.agents().work(&found, &on_step)) => match worked {
                Ok(Ok(answer)) => (DelegationState::Finished, kept_result(&plain_text(&answer))),
                Ok(Err(reason)) => (DelegationState::Failed, kept_result(&plain_text(&reason))),
                Err(_) => (DelegationState::Failed, Some("It worked for an hour and was stopped.".into())),
            },
            () = stop.notified() => (DelegationState::Stopped, None),
        };
        let ended = self.end(found, state, result).await;
        *self.current.lock().expect("the lock is not poisoned") = None;
        ended
    }

    /// Keeps a step, up to the limit. One that cannot be kept does not stop the work.
    fn note(&self, id: DelegationId, kind: StepKind, text: &str, taken: &AtomicUsize) {
        let text: String = plain_text(text).trim().chars().take(MAX_STEP).collect();
        if text.is_empty() {
            return;
        }
        let text = match taken.fetch_add(1, Ordering::Relaxed) + 1 {
            number if number < MAX_STEPS => text,
            MAX_STEPS => "It took more steps, which are not kept.".into(),
            _ => return,
        };
        let step = Step { at: self.ports.clock.now(), kind, text };
        if let Err(error) = self.ports.delegations.add_step(id, &step) {
            tracing::warn!(error = kind_of(&error), "a step of an agent could not be kept");
        }
    }

    /// Keeps how it ended, and posts it in the Session it was asked in. The answer is text the user did not write, so an
    /// exchange that counts as Connector content goes with it, and no Extraction runs over it (ADR 0020).
    async fn end(
        &self,
        mut delegation: Delegation,
        state: DelegationState,
        result: Option<String>,
    ) -> Result<(), StoreError> {
        let changes = self.agents().collect(&delegation).await;
        delegation.state = state;
        delegation.result = result;
        delegation.branch = changes.branch;
        delegation.changes = Some(changes.note).filter(|note| !note.is_empty());
        delegation.ended_at = Some(self.ports.clock.now());
        let ports = &self.ports;
        in_transaction(ports.transactions.as_ref(), || {
            ports.delegations.save_delegation(&delegation)?;
            let Some(session) = &delegation.session_id else { return Ok(()) };
            if ports.sessions.find(session)?.is_none() {
                return Ok(());
            }
            let reply = AssistantMessage {
                id: MessageId::mint(),
                authored_at: ports.clock.now(),
                text: delegation.report(),
                answers: Vec::new(),
                recalled: Vec::new(),
            };
            let exchange = ToolExchange {
                call: ToolCall {
                    id: format!("delegation-{}", delegation.id),
                    name: format!("{AGENTS}_{HAND_OVER}"),
                    arguments: "{}".into(),
                },
                result: wrap_connector_content(
                    AGENTS,
                    HAND_OVER,
                    "The answer of the agent is in the Message.",
                ),
                connector_content: true,
                links: Vec::new(),
            };
            ports.sessions.append_reply(session, &reply, &[exchange])?;
            ports.sessions.extraction_done(reply.id)
        })?;
        tracing::info!(delegation = %delegation.id, state = state.name(), "a delegation ended");
        Ok(())
    }

    /// Ends what was under way when the backend stopped. Nothing is started again: the agent may have done half of it.
    pub async fn recover(&self) -> Result<(), StoreError> {
        let _working = self.working.lock().await;
        for delegation in self.ports.delegations.delegations()? {
            if delegation.state.is_active() {
                self.end(delegation, DelegationState::Interrupted, None).await?;
            }
        }
        Ok(())
    }

    pub(super) fn stop(&self, id: DelegationId) -> Result<Option<Delegation>, StoreError> {
        let current = self.current.lock().expect("the lock is not poisoned");
        let Some(mut found) = self.find(id)? else { return Ok(None) };
        match (&*current, found.state) {
            (Some((working, stop)), DelegationState::Working) if *working == id => stop.notify_one(),
            (_, DelegationState::Waiting) => {
                found.state = DelegationState::Stopped;
                found.ended_at = Some(self.ports.clock.now());
                self.ports.delegations.save_delegation(&found)?;
            }
            _ => {}
        }
        Ok(Some(found))
    }

    /// Stops them all and keeps another from starting, for Erase Everything (ADR 0041).
    pub async fn hold(&self) -> Result<MutexGuard<'_, ()>, StoreError> {
        // Those that wait first, so none starts when the one that works ends.
        let mut active = self.ports.delegations.delegations()?;
        active.retain(|d| d.state.is_active());
        active.sort_by_key(|d| d.state == DelegationState::Working);
        for delegation in active {
            self.stop(delegation.id)?;
        }
        Ok(self.working.lock().await)
    }
}

/// The agents as a Connector, so the Approval, the Disclosure and the Blocked Calls of ADR 0020 hold for them.
pub struct AgentsConnector(pub Arc<Delegator>);

fn refused(text: impl Into<String>) -> ConnectorError {
    ConnectorError(text.into())
}

impl AgentsConnector {
    /// The call as it would be made, or why not as a sentence for the model.
    fn read(&self, arguments: &str) -> Result<(Agent, HandOver), ConnectorError> {
        let agents = self.0.agents();
        let asked: HandOver = serde_json::from_str(arguments)
            .map_err(|_| refused("Give an agent, a folder and a brief, each as text."))?;
        match self.0.checked(&asked.agent, &asked.folder, &asked.brief) {
            Ok((agent, brief)) => Ok((agent, HandOver { brief, ..asked })),
            Err(DelegationRefusal::Agent) => {
                let ids: Vec<_> = agents.installed().into_iter().map(Agent::id).collect();
                Err(refused(format!("The agent is one of: {}.", ids.join(", "))))
            }
            Err(DelegationRefusal::Folder) => {
                Err(refused(format!("The folder is one of: {}.", agents.folders().join(", "))))
            }
            Err(DelegationRefusal::Brief) => Err(refused("The brief is empty or too long.")),
            Err(_) => Err(refused("Agents are switched off.")),
        }
    }
}

#[async_trait]
impl Connector for AgentsConnector {
    fn name(&self) -> &str {
        AGENTS
    }

    fn tools(&self) -> Vec<ConnectorTool> {
        let agents = self.0.agents();
        let ids: Vec<_> = agents.installed().into_iter().map(Agent::id).collect();
        vec![ConnectorTool {
            name: HAND_OVER.into(),
            description: "Hands a piece of work in one of the user's code folders to a coding agent, which works on it \
                          in the background on a git branch of its own. Use it when the user asks to hand work to an \
                          agent, or to have code written or changed. The agent knows nothing of this conversation and \
                          cannot ask anything, so the brief says what to do, why, and how to tell that it is done. Leave \
                          out everything about the user that the work does not need. The user reads the brief before it \
                          is sent."
                .into(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "agent": { "type": "string", "enum": ids },
                    "folder": { "type": "string", "enum": agents.folders() },
                    "brief": { "type": "string", "description": "The whole task, in plain sentences." }
                },
                "required": ["agent", "folder", "brief"],
                "additionalProperties": false
            })
            .to_string(),
            kind: ToolKind::OutwardAct,
            choices: vec![ApprovalChoice::Once],
        }]
    }

    fn enabled(&self) -> bool {
        let agents = self.0.agents();
        agents.on() && !agents.folders().is_empty() && !agents.installed().is_empty()
    }

    /// Refuses a call that cannot be made before the user is asked. The card shows the Brief itself.
    fn preview(&self, _: &str, arguments: &str) -> Result<Option<String>, ConnectorError> {
        let (_, asked) = self.read(arguments)?;
        match asked.draft {
            Some(_) => Err(refused("Give an agent, a folder and a brief only.")),
            None => Ok(None),
        }
    }

    async fn call(&self, _: &str, _: &str) -> Result<String, ConnectorError> {
        Err(refused("An agent is started through the OutboundPort only."))
    }

    async fn act_in(
        &self,
        session: Option<&SessionId>,
        _: &str,
        arguments: &str,
    ) -> Option<Result<Acted, ConnectorError>> {
        Some(self.start(session, arguments))
    }
}

impl AgentsConnector {
    fn start(&self, session: Option<&SessionId>, arguments: &str) -> Result<Acted, ConnectorError> {
        let (agent, asked) = self.read(arguments)?;
        let failed = |_: StoreError| refused("The work could not be stored, so nothing was started.");
        let base = match (session, &asked.draft) {
            (None, Some(draft)) => {
                let drafts = self.0.ports.delegations.delegations().map_err(failed)?;
                let found = drafts.into_iter().find(|d| d.id.to_string() == *draft);
                found
                    .filter(|d| d.state == DelegationState::Draft)
                    .ok_or_else(|| refused("That draft was started or deleted."))?
            }
            (_, None) => self.0.draft(String::new(), None),
            (Some(_), Some(_)) => return Err(refused("Give an agent, a folder and a brief only.")),
        };
        let delegation = Delegation {
            session_id: session.cloned(),
            agent: Some(agent),
            folder: Some(asked.folder),
            brief: asked.brief,
            state: DelegationState::Waiting,
            ..base
        };
        self.0.launch(delegation).map_err(failed)?;
        Ok(Acted {
            content: format!(
                "{} got the brief and works in the background. Its answer comes in this Session later, as a Message of \
                 its own. The user can follow it in the Agents view. Tell the user that it started, not what it found.",
                agent.name()
            ),
            destination: None,
        })
    }
}

pub struct DelegationService {
    delegator: Arc<Delegator>,
    outbound: Arc<OutboundPort>,
}

impl DelegationService {
    pub fn new(delegator: Arc<Delegator>, outbound: Arc<OutboundPort>) -> Self {
        Self { delegator, outbound }
    }

    pub async fn recover(&self) -> Result<(), StoreError> {
        self.delegator.recover().await
    }
}

#[async_trait]
impl Delegations for DelegationService {
    async fn view(&self) -> Result<DelegationsView, StoreError> {
        let agents = self.delegator.agents();
        let mut delegations = self.delegator.ports.delegations.delegations()?;
        delegations.reverse();
        Ok(DelegationsView {
            on: agents.on(),
            agents: agents.installed(),
            folders: agents.folders(),
            delegations,
        })
    }

    async fn progress(&self, id: DelegationId) -> Result<Option<DelegationProgress>, StoreError> {
        let Some(found) = self.delegator.find(id)? else { return Ok(None) };
        let steps = self.delegator.ports.delegations.steps(id)?;
        let ended = !steps.is_empty() && !found.state.is_active();
        Ok(Some(DelegationProgress { resume: found.resume_command().filter(|_| ended), steps }))
    }

    async fn propose(
        &self,
        brief: &str,
        source: Option<&str>,
    ) -> Result<Result<Delegation, DelegationRefusal>, StoreError> {
        if !self.delegator.agents().on() {
            return Ok(Err(DelegationRefusal::Off));
        }
        let Some(brief) = checked_brief(brief) else { return Ok(Err(DelegationRefusal::Brief)) };
        let draft = self.delegator.draft(brief, source);
        self.delegator.ports.delegations.save_delegation(&draft)?;
        Ok(Ok(draft))
    }

    async fn start(
        &self,
        id: DelegationId,
        agent: &str,
        folder: &str,
        brief: &str,
    ) -> Result<Result<Delegation, DelegationRefusal>, StoreError> {
        match self.delegator.find(id)? {
            None => return Ok(Err(DelegationRefusal::NotFound)),
            Some(found) if found.state != DelegationState::Draft => {
                return Ok(Err(DelegationRefusal::NotADraft));
            }
            Some(_) => {}
        }
        let (agent, brief) = match self.delegator.checked(agent, folder, brief) {
            Ok(checked) => checked,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let arguments =
            json!({ "agent": agent.id(), "brief": brief, "draft": id.to_string(), "folder": folder })
                .to_string();
        let (approval, once) = (ApprovalId::mint(), ApprovalChoice::Once);
        let sent =
            self.outbound.send_button_act(AGENTS, HAND_OVER, &arguments, &arguments, approval, once).await?;
        if sent != ButtonAct::Sent {
            return Ok(Err(DelegationRefusal::NotADraft));
        }
        Ok(self.delegator.find(id)?.ok_or(DelegationRefusal::NotFound))
    }

    async fn stop(&self, id: DelegationId) -> Result<Result<Delegation, DelegationRefusal>, StoreError> {
        Ok(self.delegator.stop(id)?.ok_or(DelegationRefusal::NotFound))
    }

    async fn delete(&self, id: DelegationId) -> Result<Result<(), DelegationRefusal>, StoreError> {
        match self.delegator.find(id)? {
            None => Ok(Err(DelegationRefusal::NotFound)),
            Some(found) if found.state.is_active() => Ok(Err(DelegationRefusal::Active)),
            Some(_) => self.delegator.ports.delegations.delete_delegation(id).map(Ok),
        }
    }
}
