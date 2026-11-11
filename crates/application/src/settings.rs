use std::sync::{Arc, RwLock};

use pa_domain::context::{Budget, OnboardingLength, Place};
use pa_domain::vault::VaultChoice;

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
    /// How many days ahead the calendar block reads (ADR 0023).
    pub calendar_days: u32,
    /// The assistant's name until the user gives another (ADR 0035).
    pub assistant_name: String,
    /// The Vault the configuration names (ADR 0037); one the user saves in the client takes its place.
    pub vault: Option<VaultChoice>,
}

impl Default for Settings {
    /// The values the Kotlin backend shipped in its application.yml.
    fn default() -> Self {
        Settings {
            budget: Budget {
                window: 16_000,
                reply: 2_000,
                framing: 950,
                preferences: 800,
                backstory: 600,
                thread: 800,
                recalled: 1_200,
                session_state: 800,
                min_turns: 8,
                drop_block: 8,
                part5_floor: 1_500,
                chunk: 2_000,
                connector_result: 1_500,
                calendar: 400,
                vault: 250,
            },
            onboarding: OnboardingLength { user_messages: 8, minutes: 15 },
            place: Place::new("Mykonos", "Europe/Athens").expect("a known time zone"),
            recall: RecallSettings { limit: 50, min_score: 0.0, max_distance: 0.55, window_turns: 4 },
            parts: ContextParts::ALL,
            calendar_days: 7,
            assistant_name: pa_domain::context::DEFAULT_ASSISTANT_NAME.into(),
            vault: None,
        }
    }
}

/// The settings the services read on each use, so a Harness Setting the user saves applies from the next turn on
/// (ADR 0036).
#[derive(Clone, Debug)]
pub struct LiveSettings(Arc<RwLock<Settings>>);

impl LiveSettings {
    pub fn new(settings: Settings) -> Self {
        Self(Arc::new(RwLock::new(settings)))
    }

    pub fn get(&self) -> Settings {
        self.0.read().expect("settings lock").clone()
    }

    pub fn set(&self, settings: Settings) {
        *self.0.write().expect("settings lock") = settings;
    }
}
