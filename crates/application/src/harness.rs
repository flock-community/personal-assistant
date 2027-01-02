//! Harness Settings (ADR 0036): the values of the configuration the user may change in the client, by their key in
//! `config.toml`. The user's overrides are stored apart from the configuration and laid over it at each start.

use chrono_tz::Tz;
use pa_domain::context::Place;

use crate::settings::{Settings, parse_hours};
use crate::transcription::{SPEECH_MODELS, speech_model};

/// Which Connectors the backend starts. A Connector starts only at a start of the backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectorSwitches {
    pub gmail: bool,
    pub web_search: bool,
}

/// Every Harness Setting.
#[derive(Clone, Debug, PartialEq)]
pub struct Harness {
    pub settings: Settings,
    pub enable_thinking: bool,
    pub connectors: ConnectorSwitches,
}

/// When a saved value takes effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applies {
    /// From the next model call or Context Assembly on.
    Live,
    /// At the next start of the backend.
    AtRestart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Switch,
    Count,
    Number,
    Text,
    Zone,
    /// One name of a fixed list, such as a Whisper model.
    Choice,
}

/// One Harness Setting: its key in `config.toml`, its kind, the range a value must fall in, and when it applies.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub key: &'static str,
    pub kind: Kind,
    pub min: f64,
    pub max: f64,
    pub applies: Applies,
}

const MAX_TOKENS: f64 = 1_048_576.0;

/// The largest upload any setting allows, in MiB; the HTTP body limit of uploads is this size (ADR 0059).
pub const MAX_UPLOAD_MB: f64 = 512.0;

const fn spec(key: &'static str, kind: Kind, min: f64, max: f64, applies: Applies) -> Spec {
    Spec { key, kind, min, max, applies }
}

const fn switch(key: &'static str, applies: Applies) -> Spec {
    spec(key, Kind::Switch, 0.0, 1.0, applies)
}

const fn tokens(key: &'static str, min: f64) -> Spec {
    spec(key, Kind::Count, min, MAX_TOKENS, Applies::Live)
}

/// In the order of `config.example.toml`.
pub const SPECS: [Spec; 81] = [
    switch("inference.enable_thinking", Applies::Live),
    spec("place.location", Kind::Text, 1.0, 100.0, Applies::Live),
    spec("place.zone", Kind::Zone, 0.0, 0.0, Applies::AtRestart),
    spec("onboarding.user_messages", Kind::Count, 1.0, 100.0, Applies::Live),
    spec("onboarding.minutes", Kind::Count, 1.0, 1_440.0, Applies::Live),
    tokens("context.window", 1_024.0),
    tokens("context.reply", 1.0),
    tokens("context.framing", 0.0),
    tokens("context.preferences", 0.0),
    tokens("context.backstory", 0.0),
    tokens("context.thread", 0.0),
    tokens("context.recalled", 0.0),
    tokens("context.session_state", 0.0),
    spec("context.min_turns", Kind::Count, 0.0, 1_000.0, Applies::Live),
    spec("context.drop_block", Kind::Count, 1.0, 1_000.0, Applies::Live),
    tokens("context.part5_floor", 0.0),
    tokens("context.chunk", 1.0),
    tokens("context.calendar", 0.0),
    tokens("context.vault", 0.0),
    tokens("context.connector_result", 1.0),
    spec("context.recall.limit", Kind::Count, 1.0, 1_000.0, Applies::Live),
    spec("context.recall.min_score", Kind::Number, 0.0, 1_000.0, Applies::Live),
    spec("context.recall.max_distance", Kind::Number, 0.0, 2.0, Applies::Live),
    spec("context.recall.window_turns", Kind::Count, 0.0, 100.0, Applies::Live),
    switch("context.recall.choose", Applies::Live),
    spec("context.recall.candidates", Kind::Count, 1.0, 100.0, Applies::Live),
    switch("context.parts.backstory", Applies::Live),
    switch("context.parts.recalled", Applies::Live),
    switch("context.parts.session_state", Applies::Live),
    switch("context.parts.thread_summaries", Applies::Live),
    switch("calendar.enabled", Applies::Live),
    spec("calendar.days", Kind::Count, 1.0, 60.0, Applies::Live),
    switch("calendar.create_events", Applies::Live),
    switch("calendar.change_events", Applies::Live),
    switch("calendar.delete_events", Applies::Live),
    switch("vault.enabled", Applies::Live),
    switch("mail_assist.enabled", Applies::Live),
    spec("mail_assist.summary.cap", Kind::Count, 1.0, 10_000.0, Applies::Live),
    spec("mail_assist.summary.ttl_days", Kind::Count, 1.0, 365.0, Applies::Live),
    spec("mail_assist.verdict.cap", Kind::Count, 1.0, 10_000.0, Applies::Live),
    spec("mail_assist.verdict.ttl_days", Kind::Count, 1.0, 365.0, Applies::Live),
    spec("mail_assist.draft.cap", Kind::Count, 1.0, 10_000.0, Applies::Live),
    spec("mail_assist.draft.ttl_days", Kind::Count, 1.0, 365.0, Applies::Live),
    spec("mail_assist.wake_minutes", Kind::Count, 1.0, 1_440.0, Applies::Live),
    spec("mail_assist.sweep_every_hours", Kind::Count, 1.0, 168.0, Applies::Live),
    switch("mail_assist.prefetch", Applies::Live),
    switch("mail_assist.summarize_on_open", Applies::Live),
    spec("mail_assist.prefetch_every_hours", Kind::Count, 1.0, 168.0, Applies::Live),
    spec("mail_assist.prefetch_max_mails", Kind::Count, 1.0, 200.0, Applies::Live),
    switch("mail_inbox_run.enabled", Applies::Live),
    spec("mail_inbox_run.max_mails", Kind::Count, 1.0, 200.0, Applies::Live),
    spec("mail_inbox_run.hours", Kind::Text, 1.0, 100.0, Applies::Live),
    switch("mail_inbox_run.use_notes", Applies::Live),
    switch("rounds.enabled", Applies::Live),
    switch("rounds.developments", Applies::Live),
    spec("rounds.interval_minutes", Kind::Count, 15.0, 1_440.0, Applies::Live),
    spec("rounds.idle_minutes", Kind::Count, 0.0, 1_440.0, Applies::Live),
    spec("rounds.quiet_start", Kind::Count, 0.0, 23.0, Applies::Live),
    spec("rounds.quiet_end", Kind::Count, 0.0, 23.0, Applies::Live),
    spec("rounds.lookback_hours", Kind::Count, 1.0, 720.0, Applies::Live),
    spec("rounds.max_round_seconds", Kind::Count, 10.0, 1_800.0, Applies::Live),
    switch("rounds.sources.vault", Applies::Live),
    switch("rounds.sources.note_tasks", Applies::Live),
    switch("rounds.sources.calendar", Applies::Live),
    switch("rounds.sources.mail", Applies::Live),
    switch("attachments.vision", Applies::Live),
    switch("attachments.video", Applies::Live),
    spec("attachments.max_per_message", Kind::Count, 1.0, 50.0, Applies::Live),
    spec("attachments.max_file_mb", Kind::Count, 1.0, MAX_UPLOAD_MB, Applies::Live),
    spec("attachments.max_video_mb", Kind::Count, 1.0, MAX_UPLOAD_MB, Applies::Live),
    tokens("attachments.document_tokens", 0.0),
    switch("transcription.enabled", Applies::Live),
    spec("transcription.model", Kind::Choice, 0.0, 0.0, Applies::Live),
    spec("transcription.idle_minutes", Kind::Count, 0.0, 1_440.0, Applies::Live),
    switch("approvals.auto_mode", Applies::Live),
    switch("chief_of_staff.enabled", Applies::Live),
    spec("chief_of_staff.interval_minutes", Kind::Count, 15.0, 1_440.0, Applies::Live),
    spec("chief_of_staff.max_open", Kind::Count, 1.0, 20.0, Applies::Live),
    switch("chief_of_staff.mail", Applies::Live),
    switch("connectors.gmail.enabled", Applies::AtRestart),
    switch("connectors.web_search.enabled", Applies::AtRestart),
];

pub fn spec_of(key: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|spec| spec.key == key)
}

fn keys() -> impl Iterator<Item = &'static Spec> {
    SPECS.iter()
}

/// A value the user gave that the harness cannot run with. `reason` is fixed text and the limits; never the value.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{key}: {reason}")]
pub struct InvalidSetting {
    pub key: String,
    pub reason: String,
}

impl InvalidSetting {
    fn new(key: &str, reason: impl Into<String>) -> Self {
        Self { key: key.into(), reason: reason.into() }
    }
}

enum Slot<'a> {
    Switch(&'a mut bool),
    Size(&'a mut usize),
    Small(&'a mut u32),
    Number(&'a mut f64),
    Location(&'a mut String),
    Hours(&'a mut Vec<u32>),
    Zone(&'a mut Place),
    SpeechModel(&'a mut String),
}

impl Harness {
    /// The harness of `settings` with thinking off and no Connector.
    pub fn over(settings: Settings) -> Self {
        Self {
            settings,
            enable_thinking: false,
            connectors: ConnectorSwitches { gmail: false, web_search: false },
        }
    }

    fn slot(&mut self, key: &str) -> Option<Slot<'_>> {
        let s = &mut self.settings;
        let b = &mut s.budget;
        Some(match key {
            "inference.enable_thinking" => Slot::Switch(&mut self.enable_thinking),
            "place.location" => Slot::Location(&mut s.place.location),
            "place.zone" => Slot::Zone(&mut s.place),
            "onboarding.user_messages" => Slot::Small(&mut s.onboarding.user_messages),
            "onboarding.minutes" => Slot::Small(&mut s.onboarding.minutes),
            "context.window" => Slot::Size(&mut b.window),
            "context.reply" => Slot::Size(&mut b.reply),
            "context.framing" => Slot::Size(&mut b.framing),
            "context.preferences" => Slot::Size(&mut b.preferences),
            "context.backstory" => Slot::Size(&mut b.backstory),
            "context.thread" => Slot::Size(&mut b.thread),
            "context.recalled" => Slot::Size(&mut b.recalled),
            "context.session_state" => Slot::Size(&mut b.session_state),
            "context.min_turns" => Slot::Size(&mut b.min_turns),
            "context.drop_block" => Slot::Size(&mut b.drop_block),
            "context.part5_floor" => Slot::Size(&mut b.part5_floor),
            "context.chunk" => Slot::Size(&mut b.chunk),
            "context.calendar" => Slot::Size(&mut b.calendar),
            "context.vault" => Slot::Size(&mut b.vault),
            "context.connector_result" => Slot::Size(&mut b.connector_result),
            "context.recall.limit" => Slot::Size(&mut s.recall.limit),
            "context.recall.min_score" => Slot::Number(&mut s.recall.min_score),
            "context.recall.max_distance" => Slot::Number(&mut s.recall.max_distance),
            "context.recall.window_turns" => Slot::Size(&mut s.recall.window_turns),
            "context.recall.choose" => Slot::Switch(&mut s.recall.choose),
            "context.recall.candidates" => Slot::Size(&mut s.recall.candidates),
            "context.parts.backstory" => Slot::Switch(&mut s.parts.backstory),
            "context.parts.recalled" => Slot::Switch(&mut s.parts.recalled),
            "context.parts.session_state" => Slot::Switch(&mut s.parts.session_state),
            "context.parts.thread_summaries" => Slot::Switch(&mut s.parts.thread_summaries),
            "calendar.enabled" => Slot::Switch(&mut s.calendar_enabled),
            "calendar.days" => Slot::Small(&mut s.calendar_days),
            "calendar.create_events" => Slot::Switch(&mut s.calendar_writes.create),
            "calendar.change_events" => Slot::Switch(&mut s.calendar_writes.change),
            "calendar.delete_events" => Slot::Switch(&mut s.calendar_writes.delete),
            "vault.enabled" => Slot::Switch(&mut s.vault_enabled),
            "mail_assist.enabled" => Slot::Switch(&mut s.mail_assist.enabled),
            "mail_assist.summary.cap" => Slot::Small(&mut s.mail_assist.summary.cap),
            "mail_assist.summary.ttl_days" => Slot::Small(&mut s.mail_assist.summary.ttl_days),
            "mail_assist.verdict.cap" => Slot::Small(&mut s.mail_assist.verdict.cap),
            "mail_assist.verdict.ttl_days" => Slot::Small(&mut s.mail_assist.verdict.ttl_days),
            "mail_assist.draft.cap" => Slot::Small(&mut s.mail_assist.draft.cap),
            "mail_assist.draft.ttl_days" => Slot::Small(&mut s.mail_assist.draft.ttl_days),
            "mail_assist.wake_minutes" => Slot::Small(&mut s.mail_assist.wake_minutes),
            "mail_assist.sweep_every_hours" => Slot::Small(&mut s.mail_assist.sweep_every_hours),
            "mail_assist.prefetch" => Slot::Switch(&mut s.mail_assist.prefetch),
            "mail_assist.summarize_on_open" => Slot::Switch(&mut s.mail_assist.summarize_on_open),
            "mail_assist.prefetch_every_hours" => Slot::Small(&mut s.mail_assist.prefetch_every_hours),
            "mail_assist.prefetch_max_mails" => Slot::Small(&mut s.mail_assist.prefetch_max_mails),
            "mail_inbox_run.enabled" => Slot::Switch(&mut s.mail_inbox_run.enabled),
            "mail_inbox_run.max_mails" => Slot::Small(&mut s.mail_inbox_run.max_mails),
            "mail_inbox_run.hours" => Slot::Hours(&mut s.mail_inbox_run.hours),
            "mail_inbox_run.use_notes" => Slot::Switch(&mut s.mail_inbox_run.use_notes),
            "rounds.enabled" => Slot::Switch(&mut s.rounds.enabled),
            "rounds.developments" => Slot::Switch(&mut s.rounds.developments),
            "rounds.interval_minutes" => Slot::Small(&mut s.rounds.interval_minutes),
            "rounds.idle_minutes" => Slot::Small(&mut s.rounds.idle_minutes),
            "rounds.quiet_start" => Slot::Small(&mut s.rounds.quiet_start),
            "rounds.quiet_end" => Slot::Small(&mut s.rounds.quiet_end),
            "rounds.lookback_hours" => Slot::Small(&mut s.rounds.lookback_hours),
            "rounds.max_round_seconds" => Slot::Small(&mut s.rounds.max_round_seconds),
            "rounds.sources.vault" => Slot::Switch(&mut s.rounds.sources.vault),
            "rounds.sources.note_tasks" => Slot::Switch(&mut s.rounds.sources.note_tasks),
            "rounds.sources.calendar" => Slot::Switch(&mut s.rounds.sources.calendar),
            "rounds.sources.mail" => Slot::Switch(&mut s.rounds.sources.mail),
            "attachments.vision" => Slot::Switch(&mut s.attachments.vision),
            "attachments.video" => Slot::Switch(&mut s.attachments.video),
            "attachments.max_per_message" => Slot::Small(&mut s.attachments.max_per_message),
            "attachments.max_file_mb" => Slot::Small(&mut s.attachments.max_file_mb),
            "attachments.max_video_mb" => Slot::Small(&mut s.attachments.max_video_mb),
            "attachments.document_tokens" => Slot::Size(&mut s.attachments.document_tokens),
            "transcription.enabled" => Slot::Switch(&mut s.transcription.enabled),
            "transcription.model" => Slot::SpeechModel(&mut s.transcription.model),
            "transcription.idle_minutes" => Slot::Small(&mut s.transcription.idle_minutes),
            "approvals.auto_mode" => Slot::Switch(&mut s.approvals.auto_mode),
            "chief_of_staff.enabled" => Slot::Switch(&mut s.chief_of_staff.enabled),
            "chief_of_staff.interval_minutes" => Slot::Small(&mut s.chief_of_staff.interval_minutes),
            "chief_of_staff.max_open" => Slot::Small(&mut s.chief_of_staff.max_open),
            "chief_of_staff.mail" => Slot::Switch(&mut s.chief_of_staff.mail),
            "connectors.gmail.enabled" => Slot::Switch(&mut self.connectors.gmail),
            "connectors.web_search.enabled" => Slot::Switch(&mut self.connectors.web_search),
            _ => return None,
        })
    }

    /// The value of `key` as text: `true`/`false`, a decimal number, the place name or the IANA zone name.
    pub fn get(&self, key: &str) -> Option<String> {
        let mut copy = self.clone();
        Some(match copy.slot(key)? {
            Slot::Switch(v) => v.to_string(),
            Slot::Size(v) => v.to_string(),
            Slot::Small(v) => v.to_string(),
            Slot::Number(v) => v.to_string(),
            Slot::Location(v) => v.clone(),
            Slot::Hours(v) => v.iter().map(u32::to_string).collect::<Vec<_>>().join(", "),
            Slot::Zone(place) => place.zone.name().to_string(),
            Slot::SpeechModel(v) => v.clone(),
        })
    }

    /// Every key and its value, in the order of [`SPECS`].
    pub fn values(&self) -> Vec<(&'static str, String)> {
        keys().filter_map(|spec| self.get(spec.key).map(|value| (spec.key, value))).collect()
    }

    /// Sets one value, in its range. The whole harness is checked by [`Harness::validated`].
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), InvalidSetting> {
        let spec =
            spec_of(key).ok_or_else(|| InvalidSetting::new(key, "not a setting the client can change"))?;
        let range = || format!("must be from {} to {}", spec.min, spec.max);
        let number = |parsed: Option<f64>| match parsed {
            Some(n) if n.is_finite() && n >= spec.min && n <= spec.max => Ok(n),
            Some(_) => Err(InvalidSetting::new(key, range())),
            None => Err(InvalidSetting::new(key, "must be a number")),
        };
        let whole = |text: &str| number(text.trim().parse::<u64>().ok().map(|n| n as f64));
        match self.slot(key).expect("every spec has a slot") {
            Slot::Switch(v) => {
                *v = value.parse().map_err(|_| InvalidSetting::new(key, "must be true or false"))?;
            }
            Slot::Size(v) => *v = whole(value)? as usize,
            Slot::Small(v) => *v = whole(value)? as u32,
            Slot::Number(v) => *v = number(value.trim().parse::<f64>().ok())?,
            Slot::Location(v) => {
                let trimmed = value.trim();
                let length = trimmed.chars().count() as f64;
                if length < spec.min || length > spec.max || trimmed.chars().any(char::is_control) {
                    return Err(InvalidSetting::new(key, "must be 1 to 100 characters on one line"));
                }
                *v = trimmed.to_string();
            }
            Slot::Hours(v) => *v = parse_hours(value).map_err(|reason| InvalidSetting::new(key, reason))?,
            Slot::Zone(place) => {
                place.zone = value.trim().parse::<Tz>().map_err(|_| {
                    InvalidSetting::new(key, "must be an IANA time zone, such as Europe/Athens")
                })?;
            }
            Slot::SpeechModel(v) => {
                let model = speech_model(value.trim()).ok_or_else(|| {
                    let names: Vec<&str> = SPEECH_MODELS.iter().map(|model| model.name).collect();
                    InvalidSetting::new(key, format!("must be one of {}", names.join(", ")))
                })?;
                *v = model.name.to_string();
            }
        }
        Ok(())
    }

    /// The harness when its budgets leave room for the current Message and each fits the window.
    pub fn validated(self) -> Result<Self, InvalidSetting> {
        let b = self.settings.budget;
        let parts = [
            ("context.reply", b.reply),
            ("context.framing", b.framing),
            ("context.preferences", b.preferences),
            ("context.backstory", b.backstory),
            ("context.thread", b.thread),
            ("context.recalled", b.recalled),
            ("context.session_state", b.session_state),
            ("context.part5_floor", b.part5_floor),
            ("context.chunk", b.chunk),
            ("context.calendar", b.calendar),
            ("context.vault", b.vault),
            ("context.connector_result", b.connector_result),
            ("attachments.document_tokens", self.settings.attachments.document_tokens),
        ];
        if let Some((key, _)) = parts.iter().find(|(_, tokens)| *tokens > b.window) {
            return Err(InvalidSetting::new(key, "must not exceed context.window"));
        }
        b.checked().map_err(|e| InvalidSetting::new("context.window", e.to_string()))?;
        Ok(self)
    }

    /// The keys whose values differ between the two.
    pub fn differing(&self, other: &Harness) -> Vec<&'static str> {
        keys().filter(|spec| self.get(spec.key) != other.get(spec.key)).map(|spec| spec.key).collect()
    }

    /// What to store: each value that differs from `defaults`.
    pub fn overrides_over(&self, defaults: &Harness) -> Vec<(String, String)> {
        self.differing(defaults)
            .into_iter()
            .filter_map(|key| self.get(key).map(|value| (key.to_string(), value)))
            .collect()
    }

    /// `defaults` with the stored overrides laid over them. An override this version does not know, or one that no
    /// longer fits with the others, is left out and logged by key.
    pub fn with_overrides(defaults: &Harness, overrides: &[(String, String)]) -> Harness {
        let mut harness = defaults.clone();
        for (key, value) in overrides {
            let mut next = harness.clone();
            match next.set(key, value).and_then(|()| next.validated()) {
                Ok(valid) => harness = valid,
                Err(e) => tracing::warn!(key = %e.key, "a stored Harness Setting was left out"),
            }
        }
        harness
    }

    /// `self` with the values that apply at a restart taken from `running`: what the services run with now.
    pub fn live_over(&self, running: &Harness) -> Harness {
        let mut live = self.clone();
        for spec in keys().filter(|spec| spec.applies == Applies::AtRestart) {
            if let Some(value) = running.get(spec.key) {
                live.set(spec.key, &value).expect("a running value is valid");
            }
        }
        live
    }
}
