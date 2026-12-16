//! Inbound adapters: the JSON API of `session.ws` and the reply stream, served by topcoat.

pub mod http;
pub mod origin;
pub mod stream;

use std::sync::Arc;

use pa_application::feature::{FeatureRegistry, Features};
use pa_application::port::inbound::{
    Approvals, Assistant, Attachments, CalendarAddresses, CalendarEvents, CalendarRefusal, Calendars, Erase,
    EventInput, HarnessSettings, Mail, MailActs, MailAssist, MailInboxRuns, MailInforms, MailRunActs, Models,
    Modes, Notebook, Relations, Rounds, Sessions, TaskSync, Tasks, Transcription, VaultSettings, VoiceNotes,
};

pub use stream::ReplyStreamHub;

/// What the inbound adapters read from the router's app context.
pub struct Inbound {
    pub sessions: Arc<dyn Sessions>,
    pub approvals: Arc<dyn Approvals>,
    pub assistant: Arc<dyn Assistant>,
    pub modes: Arc<dyn Modes>,
    pub erase: Arc<dyn Erase>,
    pub relations: Arc<dyn Relations>,
    pub tasks: Arc<dyn Tasks>,
    pub models: Arc<dyn Models>,
    pub notebook: Arc<dyn Notebook>,
    pub calendar: Arc<dyn CalendarEvents>,
    /// The Calendars and their Events (ADR 0076). None are listed until the composition root gives them.
    pub calendars: Arc<dyn Calendars>,
    /// The calendars the user adds by address to the ICS Extension (ADR 0076).
    pub calendar_addresses: Arc<dyn CalendarAddresses>,
    pub voice_notes: Arc<dyn VoiceNotes>,
    pub transcription: Arc<dyn Transcription>,
    pub mail: Arc<dyn Mail>,
    /// Archive and Move to inbox (ADR 0066).
    pub mail_acts: Arc<dyn MailActs>,
    pub mail_assist: Arc<dyn MailAssist>,
    /// The Mail Inbox Run and its report (ADR 0074).
    pub mail_inbox_runs: Arc<dyn MailInboxRuns>,
    /// Apply and Undo all of the report (ADR 0076).
    pub mail_run_acts: Arc<dyn MailRunActs>,
    /// Inform and its undo (ADR 0081).
    pub mail_informs: Arc<dyn MailInforms>,
    pub harness: Arc<dyn HarnessSettings>,
    pub vault: Arc<dyn VaultSettings>,
    pub rounds: Arc<dyn Rounds>,
    pub attachments: Arc<dyn Attachments>,
    pub sync: Arc<dyn TaskSync>,
    /// The Features page (ADR 0069). None are listed until the composition root gives them.
    pub features: Arc<dyn Features>,
    pub streams: Arc<ReplyStreamHub>,
}

impl Inbound {
    /// The inbound ports of the wired services.
    pub fn over(services: &pa_application::service::Services, streams: Arc<ReplyStreamHub>) -> Self {
        Self {
            sessions: services.sessions.clone(),
            approvals: services.approvals.clone(),
            assistant: services.assistant.clone(),
            modes: services.modes.clone(),
            erase: services.erase.clone(),
            relations: services.relations.clone(),
            tasks: services.tasks.clone(),
            models: services.models.clone(),
            notebook: services.notebook.clone(),
            calendar: services.calendar.clone(),
            calendars: Arc::new(NoCalendars),
            calendar_addresses: Arc::new(NoCalendars),
            voice_notes: services.voice_notes.clone(),
            transcription: services.transcription.clone(),
            mail: services.mail.clone(),
            mail_acts: services.mail_acts.clone(),
            mail_assist: services.mail_assist.clone(),
            mail_inbox_runs: services.mail_inbox_runs.clone(),
            mail_run_acts: services.mail_run_acts.clone(),
            mail_informs: services.mail_informs.clone(),
            harness: services.harness.clone(),
            vault: services.vault.clone(),
            rounds: services.rounds.clone(),
            attachments: services.attachments.clone(),
            sync: services.sync.clone(),
            features: Arc::new(FeatureRegistry::new(Vec::new())),
            streams,
        }
    }

    /// The Calendars of the store and the calendars added by address, as the composition root wires them.
    #[must_use]
    pub fn with_calendars(
        mut self,
        calendars: Arc<dyn Calendars>,
        addresses: Arc<dyn CalendarAddresses>,
    ) -> Self {
        self.calendars = calendars;
        self.calendar_addresses = addresses;
        self
    }

    /// The Features the build ships, as the composition root lists them.
    #[must_use]
    pub fn with_features(mut self, features: Arc<dyn Features>) -> Self {
        self.features = features;
        self
    }
}

/// No Calendars, until the composition root gives the store's.
struct NoCalendars;

#[async_trait::async_trait]
impl Calendars for NoCalendars {
    async fn zone(&self) -> chrono_tz::Tz {
        chrono_tz::UTC
    }

    fn calendars(
        &self,
    ) -> Result<Vec<pa_application::port::outbound::StoredCalendar>, pa_application::port::outbound::StoreError>
    {
        Ok(Vec::new())
    }

    fn create_calendar(
        &self,
        _: &str,
        _: Option<&str>,
    ) -> Result<pa_application::port::outbound::StoredCalendar, CalendarRefusal> {
        Err(CalendarRefusal::ReadOnly)
    }

    fn edit_calendar(
        &self,
        _: &str,
        _: &str,
        _: Option<&str>,
        _: Option<bool>,
    ) -> Result<pa_application::port::outbound::StoredCalendar, CalendarRefusal> {
        Err(CalendarRefusal::NotFound)
    }

    fn delete_calendar(
        &self,
        _: &str,
    ) -> Result<pa_application::port::outbound::StoredCalendar, CalendarRefusal> {
        Err(CalendarRefusal::NotFound)
    }

    async fn events(
        &self,
        _: Option<(chrono::NaiveDate, chrono::NaiveDate)>,
    ) -> Result<Vec<pa_application::port::outbound::ListedEvent>, pa_application::port::outbound::StoreError>
    {
        Ok(Vec::new())
    }

    async fn create_event(
        &self,
        _: &EventInput,
    ) -> Result<pa_application::port::outbound::ListedEvent, CalendarRefusal> {
        Err(CalendarRefusal::NotFound)
    }

    async fn edit_event(
        &self,
        _: &str,
        _: &EventInput,
    ) -> Result<pa_application::port::outbound::ListedEvent, CalendarRefusal> {
        Err(CalendarRefusal::NotFound)
    }

    fn delete_event(&self, _: &str) -> Result<pa_application::port::outbound::ListedEvent, CalendarRefusal> {
        Err(CalendarRefusal::NotFound)
    }
}

#[async_trait::async_trait]
impl CalendarAddresses for NoCalendars {
    fn list(&self) -> Result<Vec<(String, String)>, pa_application::port::outbound::StoreError> {
        Ok(Vec::new())
    }

    async fn add(&self, _: &str, _: &str) -> Result<(String, String), CalendarRefusal> {
        Err(CalendarRefusal::ReadOnly)
    }

    async fn remove(&self, _: &str) -> Result<(String, String), CalendarRefusal> {
        Err(CalendarRefusal::NotFound)
    }
}
