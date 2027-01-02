//! What the chief of staff asks about a Delegation (ADR 0106): about work that ended, and about an agent that is silent.
//! The questions and the Briefs that follow from the answers are made here, without a model; the service does the IO.

use chrono::{DateTime, Duration, Utc};

use crate::delegation::{Delegation, DelegationState};
use crate::vault::text;

/// An agent that said and did nothing for this long is asked about. A test run or a build can take some minutes.
pub const QUIET_MINUTES: i64 = 15;

const MAX_SUBJECT: usize = 90;
const MAX_CONTEXT: usize = 600;
/// How many characters of the earlier Brief and of the agent's answer go into the Brief of more work.
const MAX_EARLIER: usize = 8_000;
const MAX_ANSWERED: usize = 6_000;

/// What an option of a question does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowUp {
    /// Nothing more happens.
    Leave,
    /// A draft with the same Brief.
    Again,
    /// A draft that goes on with the work. It needs the user's words.
    More,
    Stop,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// The same for as long as it is the same question.
    pub key: String,
    pub title: String,
    pub context: String,
    /// What it does, its label and what follows from it.
    pub options: Vec<(FollowUp, &'static str, &'static str)>,
    pub recommended: Option<usize>,
    pub reason: &'static str,
    /// Since when it waits.
    pub since: DateTime<Utc>,
}

/// How the Brief of more work starts.
const GO_ON: &str = "Go on with earlier work: ";

const DRAFT: &str = "Puts a draft in Agents. Nothing is sent until you hand it over there.";
const MORE: &str = "Write below what it must do next. That becomes a draft in Agents, and nothing is sent until you hand it over there.";

/// What is asked about the Delegation now, or None. `last_step` is when its agent last said or did something.
pub fn question(
    delegation: &Delegation,
    last_step: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Option<Question> {
    let name = delegation.agent_name();
    let subject = subject(delegation);
    let result = delegation.result.as_deref().unwrap_or_default();
    let ended = |title: String, context: String, options, recommended, reason| {
        Some(Question {
            key: delegation.id.to_string(),
            title,
            context,
            options,
            recommended,
            reason,
            since: delegation.ended_at.unwrap_or(delegation.created_at),
        })
    };
    let context = |answer: String| {
        // The sentence marks the branch as code, for a Message. A Matter is plain text.
        let changes = delegation.changes.as_deref().unwrap_or_default().replace('`', "");
        format!("{changes} {answer}").trim().to_string()
    };
    let again =
        vec![(FollowUp::Again, "Try again", DRAFT), (FollowUp::Leave, "Leave it", "Nothing more happens.")];
    match delegation.state {
        DelegationState::Finished => {
            let done =
                (FollowUp::Leave, "It is done", "Nothing more happens. What it changed stays where it is.");
            if asks(result) {
                ended(
                    format!("{name} finished with a question: {subject}"),
                    context(tail(result, MAX_CONTEXT)),
                    vec![(FollowUp::More, "Answer it", MORE), done],
                    Some(0),
                    "Its answer ends with a question.",
                )
            } else {
                ended(
                    format!("{name} finished: {subject}"),
                    context(text(result, MAX_CONTEXT)),
                    vec![done, (FollowUp::More, "Give it more work", MORE)],
                    None,
                    "",
                )
            }
        }
        DelegationState::Failed => ended(
            format!("{name} could not finish: {subject}"),
            context(text(result, MAX_CONTEXT)),
            again,
            None,
            "",
        ),
        DelegationState::Interrupted => ended(
            format!("{name} was cut off: {subject}"),
            context("The assistant restarted while it worked.".into()),
            again,
            Some(0),
            "It did not stop because of the work itself.",
        ),
        // Stopped with a reason, its turn came and it could not start. Without one, the user stopped it.
        DelegationState::Stopped if delegation.started_at.is_none() && !result.is_empty() => {
            ended(format!("{name} did not start: {subject}"), text(result, MAX_CONTEXT), again, None, "")
        }
        DelegationState::Working => {
            let since = last_step.or(delegation.started_at)?;
            if now - since < Duration::minutes(QUIET_MINUTES) {
                return None;
            }
            Some(Question {
                key: format!("{}:quiet:{}", delegation.id, since.timestamp()),
                title: format!("{name} may be stuck: {subject}"),
                context: format!(
                    "It said and did nothing for {QUIET_MINUTES} minutes. A long build or test also looks like this. It is stopped after an hour of work."
                ),
                options: vec![
                    (FollowUp::Leave, "Let it work", "It goes on."),
                    (FollowUp::Stop, "Stop it", "It stops, and what it changed is kept on its branch."),
                ],
                recommended: None,
                reason: "",
                since,
            })
        }
        DelegationState::Stopped | DelegationState::Draft | DelegationState::Waiting => None,
    }
}

/// The first line of the Brief, by which the user knows the work.
pub fn subject(delegation: &Delegation) -> String {
    text(delegation.brief.trim().lines().next().unwrap_or_default(), MAX_SUBJECT)
}

/// Whether the answer ends with a question.
fn asks(answer: &str) -> bool {
    let end = answer.trim_end_matches(|c: char| c.is_whitespace() || "*_`\"')”’".contains(c));
    end.ends_with(['?', '？'])
}

/// The last `max` characters, on one line.
fn tail(answer: &str, max: usize) -> String {
    let line = answer.split_whitespace().collect::<Vec<_>>().join(" ");
    let length = line.chars().count();
    if length <= max {
        return line;
    }
    format!("…{}", line.chars().skip(length - max + 1).collect::<String>())
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    format!("{}…", text.chars().take(max - 1).collect::<String>())
}

/// The same Brief once more, with what the user adds.
pub fn again_brief(delegation: &Delegation, words: Option<&str>) -> String {
    let parts = [Some(delegation.brief.clone()), words.map(String::from), on_branch(delegation)];
    parts.into_iter().flatten().collect::<Vec<_>>().join("\n\n")
}

/// A Brief that goes on with the work. A new run knows nothing of the one before it, so it holds what was asked, what the
/// agent answered and where the changes are.
pub fn more_brief(delegation: &Delegation, words: &str) -> String {
    let subject = subject(delegation);
    let parts = [
        // The first line names the work, so it names the work that it goes on with, once.
        Some(format!("{GO_ON}{}", subject.strip_prefix(GO_ON).unwrap_or(&subject))),
        Some(words.to_string()),
        on_branch(delegation),
        Some(format!("What was asked then:\n{}", cut(&delegation.brief, MAX_EARLIER))),
        delegation.result.as_deref().map(|result| {
            let length = result.chars().count();
            // The end, because that is where a question is.
            let kept: String = result.chars().skip(length.saturating_sub(MAX_ANSWERED)).collect();
            format!("What the agent answered then:\n{kept}")
        }),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join("\n\n")
}

fn on_branch(delegation: &Delegation) -> Option<String> {
    let branch = delegation.branch.as_ref()?;
    Some(format!(
        "The changes of the earlier work are on the git branch {branch}. Merge that branch into yours first."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delegation::{Agent, MAX_BRIEF, checked_brief};
    use crate::model::DelegationId;

    fn at(minute: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + minute * 60, 0).unwrap()
    }

    fn work(state: DelegationState, result: Option<&str>) -> Delegation {
        Delegation {
            id: DelegationId::mint(),
            session_id: None,
            source: None,
            agent: Some(Agent::Claude),
            folder: Some("/code/site".into()),
            brief: "Add a dark theme.\nRun the tests.".into(),
            state,
            branch: Some("assistant/1".into()),
            changes: None,
            result: result.map(Into::into),
            created_at: at(0),
            started_at: Some(at(1)),
            ended_at: None,
        }
    }

    fn acts(question: &Question) -> Vec<FollowUp> {
        question.options.iter().map(|(act, _, _)| *act).collect()
    }

    #[test]
    fn finished_work_is_asked_about_and_a_question_at_its_end_comes_first() {
        let done =
            question(&work(DelegationState::Finished, Some("The theme is there.")), None, at(9)).unwrap();
        assert_eq!(done.title, "Claude Code finished: Add a dark theme.");
        assert_eq!((acts(&done), done.recommended), (vec![FollowUp::Leave, FollowUp::More], None));

        let long = format!("{}\n\n**Should the menu be dark too?**\n", "word ".repeat(500));
        let asks = question(&work(DelegationState::Finished, Some(&long)), None, at(9)).unwrap();
        assert!(asks.title.contains("with a question"));
        assert!(asks.context.ends_with("menu be dark too?**"), "{}", asks.context);
        assert_eq!((acts(&asks)[0], asks.recommended), (FollowUp::More, Some(0)));
    }

    #[test]
    fn what_went_wrong_can_be_tried_again_and_what_the_user_stopped_is_left_alone() {
        for state in [DelegationState::Failed, DelegationState::Interrupted] {
            assert_eq!(
                acts(&question(&work(state, Some("No memory.")), None, at(9)).unwrap())[0],
                FollowUp::Again
            );
        }
        assert_eq!(question(&work(DelegationState::Stopped, None), None, at(9)), None);
        let unstarted = Delegation {
            started_at: None,
            ..work(DelegationState::Stopped, Some("The folder was removed."))
        };
        assert!(question(&unstarted, None, at(9)).unwrap().title.contains("did not start"));
        for state in [DelegationState::Draft, DelegationState::Waiting] {
            assert_eq!(question(&work(state, None), None, at(999)), None);
        }
    }

    #[test]
    fn a_silent_agent_is_asked_about_once_for_each_silence() {
        let working = work(DelegationState::Working, None);
        assert_eq!(question(&working, None, at(15)), None);
        let first = question(&working, None, at(16)).unwrap();
        assert_eq!(question(&working, None, at(30)).unwrap().key, first.key);
        assert_eq!(question(&working, Some(at(20)), at(30)), None, "it did something");
        assert_ne!(question(&working, Some(at(20)), at(35)).unwrap().key, first.key);
    }

    #[test]
    fn a_follow_up_brief_holds_the_earlier_work_and_stays_within_the_limit() {
        let mut done = work(DelegationState::Finished, Some("Done. Menu too?"));
        let more = more_brief(&done, "Yes, the menu too.");
        for part in ["Yes, the menu too.", "assistant/1", "Run the tests.", "Menu too?"] {
            assert!(more.contains(part), "{more}");
        }
        assert!(
            more.starts_with("Go on with earlier work: Add a dark theme.\n\nYes"),
            "the next question names it by this line"
        );
        let next = more_brief(&Delegation { brief: more.clone(), ..done.clone() }, "No.");
        assert!(next.starts_with("Go on with earlier work: Add a dark theme.\n\nNo."), "{next}");
        assert_eq!(again_brief(&Delegation { branch: None, ..done.clone() }, None), done.brief);

        (done.brief, done.result) = ("é".repeat(MAX_BRIEF), Some("é".repeat(MAX_BRIEF)));
        assert!(checked_brief(&more_brief(&done, &"é".repeat(2_000))).is_some());
    }
}
