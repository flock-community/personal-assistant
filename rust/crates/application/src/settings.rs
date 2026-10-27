use pa_domain::context::{Budget, OnboardingLength, Place};

/// How many Facts Recall hands to Context Assembly, the full-text score a keyword match needs (ADR 0015), the cosine
/// distance a vector match may not exceed (ADR 0017), and how many of the user's last turns before the batch form
/// the window query.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecallSettings {
    pub limit: usize,
    pub min_score: f64,
    pub max_distance: f64,
    pub window_turns: usize,
}

/// The parts of Context Assembly that can be switched off: the Backstory in part 2, part 4 (recalled Facts), part 6
/// (session state) and the Thread summaries of part 3. All are on in use; an evaluation switches one off to compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContextParts {
    pub backstory: bool,
    pub recalled: bool,
    pub session_state: bool,
    pub thread_summaries: bool,
}

impl ContextParts {
    pub const ALL: ContextParts =
        ContextParts { backstory: true, recalled: true, session_state: true, thread_summaries: true };
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub budget: Budget,
    pub onboarding: OnboardingLength,
    pub place: Place,
    pub recall: RecallSettings,
    pub parts: ContextParts,
}
