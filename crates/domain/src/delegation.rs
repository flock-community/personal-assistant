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

/// How many steps of a Delegation are kept, and how many characters of each.
pub const MAX_STEPS: usize = 2_000;
pub const MAX_STEP: usize = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepKind {
    /// Text the agent wrote.
    Said,
    /// A tool it used, with the file or the command.
    Did,
}

impl StepKind {
    pub fn name(self) -> &'static str {
        match self {
            StepKind::Said => "said",
            StepKind::Did => "did",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [StepKind::Said, StepKind::Did].into_iter().find(|kind| kind.name() == name)
    }
}

/// One thing the agent said or did while it worked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub at: DateTime<Utc>,
    pub kind: StepKind,
    pub text: String,
}

/// `text` without the codes a program writes for a terminal, such as colours and notifications.
pub fn plain_text(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                // A colour or a movement: ends with a letter or one of @[\]^_`{|}~.
                Some('[') => while chars.next().is_some_and(|c| !('@'..='~').contains(&c)) {},
                // A command for the terminal, such as its title: ends with BEL or ESC \. One that does not end is cut at
                // the end of its line.
                Some(']' | 'P' | '_' | '^' | 'X') => {
                    while let Some(&c) = chars.peek() {
                        if c == '\n' {
                            break;
                        }
                        chars.next();
                        if c == '\u{7}' || (c == '\u{1b}' && chars.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\n' | '\t' => plain.push(c),
            c if c.is_control() => {}
            c => plain.push(c),
        }
    }
    plain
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

    /// The command that opens the agent's own session in a terminal, to go on there. The session has the id of the
    /// Delegation.
    pub fn resume_command(&self) -> Option<String> {
        let folder = self.folder.as_ref()?.replace('\'', r"'\''");
        let open = match self.agent? {
            // The session belongs to the working copy, which is gone, so Pi copies it to this folder.
            Agent::Pi => "pi --fork",
            Agent::Claude => "claude --resume",
        };
        Some(format!("cd '{folder}' && {open} {}", self.id))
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
            DelegationState::Stopped if self.started_at.is_none() => {
                format!("{name} did not start its work in {folder}.")
            }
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

    #[test]
    fn codes_for_a_terminal_are_taken_out_of_a_text() {
        assert_eq!(plain_text("\u{1b}]777;notify;Ready for input;\u{7}oMLX says no"), "oMLX says no");
        assert_eq!(plain_text("\u{1b}]0;title\u{1b}\\a\u{1b}[1;31mred\u{1b}[0m\r\n\tb"), "ared\n\tb");
        assert_eq!(plain_text("\u{1b}]777;no end\nnext"), "\nnext");
        assert_eq!(plain_text("é ok \u{1b}"), "é ok ");
    }

    #[test]
    fn a_session_is_opened_in_its_folder_whatever_the_name_of_the_folder() {
        let mut work = Delegation {
            id: DelegationId::mint(),
            session_id: None,
            source: None,
            agent: None,
            folder: None,
            brief: "Fix it".into(),
            state: DelegationState::Finished,
            branch: None,
            changes: None,
            result: None,
            created_at: Utc::now(),
            started_at: None,
            ended_at: None,
        };
        work.agent = Some(Agent::Claude);
        work.folder = Some("/code/it's".into());
        assert_eq!(
            work.resume_command().unwrap(),
            format!(r"cd '/code/it'\''s' && claude --resume {}", work.id)
        );
        work.agent = Some(Agent::Pi);
        assert!(work.resume_command().unwrap().contains("pi --fork"));
        work.agent = None;
        assert_eq!(work.resume_command(), None);
    }
}
