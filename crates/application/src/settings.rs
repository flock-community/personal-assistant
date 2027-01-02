use std::sync::{Arc, RwLock};

use pa_domain::attachment::{AttachmentKind, MediaSupport};
use pa_domain::context::{Budget, OnboardingLength, Place};
use pa_domain::vault::VaultChoice;
use serde::Deserialize;

use crate::transcription::TranscriptionSettings;

/// How many Facts Recall hands to Context Assembly, the full-text score a keyword match needs (ADR 0015), the cosine
/// distance a vector match may not exceed (ADR 0017), and how many of the user's last turns before the batch form
/// the window query. With `choose`, the chat model picks from the `candidates` best matches the Facts the
/// reply needs (ADR 0097).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecallSettings {
    pub limit: usize,
    pub min_score: f64,
    pub max_distance: f64,
    pub window_turns: usize,
    pub choose: bool,
    pub candidates: usize,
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

/// How many rows of one kind mail assist keeps, and for how many days after the last update (ADR 0038).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct KindLimit {
    pub cap: u32,
    pub ttl_days: u32,
}

/// The mail-assist limits and the timing of its background task (ADR 0038). The prefetch is off until the user
/// switches it on.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct MailAssistSettings {
    /// The user's switch on the Features page (ADR 0069). Off, nothing new is summarised, checked or drafted; what is
    /// stored stays until the sweeper deletes it.
    pub enabled: bool,
    pub summary: KindLimit,
    pub verdict: KindLimit,
    pub draft: KindLimit,
    pub wake_minutes: u32,
    pub sweep_every_hours: u32,
    pub prefetch: bool,
    pub prefetch_every_hours: u32,
    pub prefetch_max_mails: u32,
    /// Whether the client summarises and checks a mail when the user opens it. Only the client reads it.
    pub summarize_on_open: bool,
}

/// The Mail Inbox Run (ADR 0074): off until the user switches it on. `max_mails` is the most open rows its report
/// holds.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct MailInboxRunSettings {
    pub enabled: bool,
    pub max_mails: u32,
    /// The hours of the day, in the place's zone, at which a run starts: 1 to 24 different hours, 0 to 23.
    pub hours: Vec<u32>,
    /// Whether the summary of a run reads the user's Notebook pages and Vault notes about the mails (ADR 0079). Off
    /// until the user switches it on.
    pub use_notes: bool,
}

/// The hours a Mail Inbox Run may start at: 1 to 24 different hours of the day, 0 to 23.
pub fn check_hours(hours: &[u32]) -> Result<(), &'static str> {
    let distinct: std::collections::HashSet<_> = hours.iter().collect();
    if hours.is_empty() || hours.len() > 24 || distinct.len() != hours.len() || hours.iter().any(|h| *h > 23)
    {
        return Err("must be 1 to 24 different hours, each 0 to 23");
    }
    Ok(())
}

/// The hours of `"8, 13"`, checked by [`check_hours`].
pub fn parse_hours(text: &str) -> Result<Vec<u32>, &'static str> {
    let hours: Vec<u32> = text
        .split(',')
        .map(|part| part.trim().parse::<u32>())
        .collect::<Result<_, _>>()
        .map_err(|_| "must be hours such as 8, 13")?;
    check_hours(&hours)?;
    Ok(hours)
}

/// The sources a Round reads (ADR 0040). The mail source is off until the user switches it on: it sends a fixed
/// inbox query to the mail provider in the background.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct RoundSources {
    pub vault: bool,
    pub note_tasks: bool,
    pub calendar: bool,
    pub mail: bool,
}

/// When a Round runs (ADR 0040). Rounds are off until the user switches them on. The quiet hours run from
/// `quiet_start` up to `quiet_end`, in the place's zone, and may cross midnight.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct RoundSettings {
    pub enabled: bool,
    /// The switch of the built-in task Latest developments, apart from `enabled`, which starts and stops every task.
    pub developments: bool,
    pub interval_minutes: u32,
    pub idle_minutes: u32,
    pub quiet_start: u32,
    pub quiet_end: u32,
    pub lookback_hours: u32,
    pub max_round_seconds: u32,
    pub sources: RoundSources,
}

/// What the user may send with a Message and what reaches the model (ADR 0059). `vision` and `video` say whether the
/// model in use takes images and videos: the model server does not tell. The sizes are in MiB.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct AttachmentSettings {
    pub vision: bool,
    pub video: bool,
    pub max_per_message: u32,
    pub max_file_mb: u32,
    pub max_video_mb: u32,
    /// The most tokens of one Document's text the model reads.
    pub document_tokens: usize,
}

impl AttachmentSettings {
    pub fn support(&self) -> MediaSupport {
        MediaSupport { images: self.vision, video: self.video }
    }

    /// The largest upload of this kind, in bytes.
    pub fn max_bytes(&self, kind: AttachmentKind) -> u64 {
        let mb = if kind == AttachmentKind::Video { self.max_video_mb } else { self.max_file_mb };
        u64::from(mb) * 1024 * 1024
    }
}

impl Default for AttachmentSettings {
    fn default() -> Self {
        Settings::default().attachments
    }
}

impl Default for MailAssistSettings {
    fn default() -> Self {
        Settings::default().mail_assist
    }
}

impl Default for MailInboxRunSettings {
    fn default() -> Self {
        Settings::default().mail_inbox_run
    }
}

impl Default for RoundSources {
    fn default() -> Self {
        Settings::default().rounds.sources
    }
}

impl Default for RoundSettings {
    fn default() -> Self {
        Settings::default().rounds
    }
}

/// The chief of staff (ADR 0102). Off until the user switches it on. It keeps the quiet hours, the idle time and the time
/// limit of `RoundSettings`.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ChiefOfStaffSettings {
    pub enabled: bool,
    pub interval_minutes: u32,
    /// How many decisions found by the assistant are open at once.
    pub max_open: u32,
    /// Reads the newest inbox mails, with the fixed query of a Round.
    pub mail: bool,
}

impl Default for ChiefOfStaffSettings {
    fn default() -> Self {
        Self { enabled: false, interval_minutes: 60, max_open: 5, mail: false }
    }
}

/// Auto mode (ADR 0086): a Project or Task the model creates in a turn with Connector content asks no Approval.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ApprovalSettings {
    pub auto_mode: bool,
}

/// Which changes the assistant may make to the Events of the user's Local Calendars (ADR 0095).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalendarWrites {
    pub create: bool,
    pub change: bool,
    pub delete: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub budget: Budget,
    pub onboarding: OnboardingLength,
    pub place: Place,
    pub recall: RecallSettings,
    pub parts: ContextParts,
    /// The user's switch of the calendar on the Features page (ADR 0069). Off, nothing reads the calendar.
    pub calendar_enabled: bool,
    /// How many days ahead the calendar block reads (ADR 0023).
    pub calendar_days: u32,
    pub calendar_writes: CalendarWrites,
    pub mail_assist: MailAssistSettings,
    pub mail_inbox_run: MailInboxRunSettings,
    pub rounds: RoundSettings,
    /// The assistant's name until the user gives another (ADR 0055).
    pub assistant_name: String,
    /// The Vault the configuration names (ADR 0037); one the user saves in the client takes its place.
    pub vault: Option<VaultChoice>,
    /// The user's switch of the Vault on the Features page (ADR 0069). Off, no Vault is in use; the choice stays.
    pub vault_enabled: bool,
    pub attachments: AttachmentSettings,
    /// Whether and how the backend transcribes a voice note (ADR 0068).
    pub transcription: TranscriptionSettings,
    pub approvals: ApprovalSettings,
    pub chief_of_staff: ChiefOfStaffSettings,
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
            recall: RecallSettings {
                limit: 50,
                min_score: 0.0,
                max_distance: 0.55,
                window_turns: 4,
                choose: true,
                candidates: 20,
            },
            parts: ContextParts::ALL,
            calendar_enabled: true,
            calendar_days: 7,
            calendar_writes: CalendarWrites { create: true, change: true, delete: true },
            mail_assist: MailAssistSettings {
                enabled: true,
                summary: KindLimit { cap: 500, ttl_days: 14 },
                verdict: KindLimit { cap: 2000, ttl_days: 30 },
                draft: KindLimit { cap: 100, ttl_days: 60 },
                wake_minutes: 15,
                sweep_every_hours: 6,
                prefetch: false,
                prefetch_every_hours: 1,
                prefetch_max_mails: 25,
                summarize_on_open: false,
            },
            mail_inbox_run: MailInboxRunSettings {
                enabled: false,
                max_mails: 20,
                hours: vec![8],
                use_notes: false,
            },
            rounds: RoundSettings {
                enabled: false,
                developments: true,
                interval_minutes: 60,
                idle_minutes: 5,
                quiet_start: 22,
                quiet_end: 8,
                lookback_hours: 24,
                max_round_seconds: 120,
                sources: RoundSources { vault: true, note_tasks: true, calendar: true, mail: false },
            },
            assistant_name: pa_domain::context::DEFAULT_ASSISTANT_NAME.into(),
            vault: None,
            vault_enabled: true,
            attachments: AttachmentSettings {
                vision: true,
                video: false,
                max_per_message: 10,
                max_file_mb: 25,
                max_video_mb: 200,
                document_tokens: 4_000,
            },
            transcription: TranscriptionSettings::default(),
            approvals: ApprovalSettings::default(),
            chief_of_staff: ChiefOfStaffSettings::default(),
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
