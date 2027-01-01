//! A Delegation (ADR 0103): work the user hands to an external agent, such as a coding agent, under a Brief they approved.
//! The agent gets the Brief and one folder, and what it changed comes back as a git branch for the user to look at.

use chrono::{DateTime, Utc};

use crate::model::{DelegationId, SessionId};

/// The Connector the Approval and the Disclosure of a Delegation name, and its one tool.
pub const AGENTS: &str = "agents";
pub const HAND_OVER: &str = "hand_over";

/// How many characters a Brief may have. The user reads all of it before they approve it.
pub const MAX_BRIEF: usize = 20_000;

/// How many characters of an agent's answer are kept.
pub const MAX_RESULT: usize = 20_000;

/// The agents the assistant knows how to start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Agent {
    Pi,
    Claude,
}

impl Agent {
    pub const ALL: [Agent; 2] = [Agent::Pi, Agent::Claude];

    pub fn id(self) -> &'static str {
        match self {
            Agent::Pi => "pi",
            Agent::Claude => "claude",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Agent::Pi => "Pi",
            Agent::Claude => "Claude Code",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|agent| agent.id() == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelegationState {
    /// Written, and not approved: nothing was sent.
    Draft,
    /// Approved, behind another Delegation.
    Waiting,
    Working,
    Finished,
    Failed,
    Stopped,
    /// The backend stopped while the agent worked.
    Interrupted,
}

impl DelegationState {
    const ALL: [DelegationState; 7] = [
        DelegationState::Draft,
        DelegationState::Waiting,
        DelegationState::Working,
        DelegationState::Finished,
        DelegationState::Failed,
        DelegationState::Stopped,
        DelegationState::Interrupted,
    ];

    pub fn name(self) -> &'static str {
        match self {
            DelegationState::Draft => "draft",
            DelegationState::Waiting => "waiting",
            DelegationState::Working => "working",
            DelegationState::Finished => "finished",
            DelegationState::Failed => "failed",
            DelegationState::Stopped => "stopped",
            DelegationState::Interrupted => "interrupted",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.name() == name)
    }

    pub fn is_active(self) -> bool {
        matches!(self, DelegationState::Waiting | DelegationState::Working)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delegation {
    pub id: DelegationId,
    /// The Session it was asked in, where its result is posted. None for one from the Agents view.
    pub session_id: Option<SessionId>,
    /// What proposed the draft, such as a Matter, in that part's own words. None when the user or the model wrote it.
    pub source: Option<String>,
    /// None while a draft has none.
    pub agent: Option<Agent>,
    pub folder: Option<String>,
    pub brief: String,
    pub state: DelegationState,
    /// The branch with what the agent changed. None when it changed nothing.
    pub branch: Option<String>,
    /// What was done with the changes, in one sentence.
    pub changes: Option<String>,
    /// What the agent answered, or why it failed.
    pub result: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub ended_at: Option<DateTime<Utc>>,
}

impl Delegation {
    pub fn agent_name(&self) -> &'static str {
        self.agent.map_or("The agent", Agent::name)
    }

    /// The branch the agent works on.
    pub fn work_branch(&self) -> String {
        format!("assistant/{}", &self.id.to_string()[..8])
    }

    /// The Message its end posts in the Session: how it ended, where the changes are and what the agent answered.
    pub fn report(&self) -> String {
        let name = self.agent_name();
        let folder = self.folder.as_deref().and_then(|f| f.rsplit('/').next()).unwrap_or("the folder");
        let ended = match self.state {
            DelegationState::Finished => format!("{name} finished its work in {folder}."),
            DelegationState::Stopped => format!("{name} was stopped while it worked in {folder}."),
            DelegationState::Interrupted => {
                format!("The assistant restarted while {name} worked in {folder}, so that work stopped.")
            }
            _ => format!("{name} could not finish its work in {folder}."),
        };
        let parts = [Some(ended), self.changes.clone(), self.result.clone()];
        parts.into_iter().flatten().collect::<Vec<_>>().join("\n\n")
    }
}

/// The Brief without the white space around it, or None when it is blank or too long.
pub fn checked_brief(brief: &str) -> Option<String> {
    let brief = brief.trim();
    (!brief.is_empty() && brief.chars().count() <= MAX_BRIEF).then(|| brief.to_string())
}

/// The answer as it is kept: at most [`MAX_RESULT`] characters, and the cut is named.
pub fn kept_result(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let mut kept: String = text.chars().take(MAX_RESULT).collect();
    if kept.len() < text.len() {
        kept.push_str("\n\n(The rest of the answer was left out.)");
    }
    Some(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_brief_is_trimmed_and_refused_when_blank_or_too_long() {
        assert_eq!(checked_brief("  Fix it \n"), Some("Fix it".into()));
        assert_eq!(checked_brief(" \n "), None);
        assert!(checked_brief(&"é".repeat(MAX_BRIEF)).is_some());
        assert_eq!(checked_brief(&"é".repeat(MAX_BRIEF + 1)), None);
    }

    #[test]
    fn a_long_answer_is_cut_and_says_so() {
        assert_eq!(kept_result(" "), None);
        assert_eq!(kept_result(" ok "), Some("ok".into()));
        let kept = kept_result(&"é".repeat(MAX_RESULT + 5)).unwrap();
        assert!(kept.ends_with("left out.)") && kept.starts_with("éé"));
    }

    #[test]
    fn every_state_and_agent_is_found_by_its_name() {
        for state in DelegationState::ALL {
            assert_eq!(DelegationState::from_name(state.name()), Some(state));
        }
        for agent in Agent::ALL {
            assert_eq!(Agent::from_id(agent.id()), Some(agent));
        }
    }
}
