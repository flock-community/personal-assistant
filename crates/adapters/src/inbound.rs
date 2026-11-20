//! Inbound adapters: the JSON API of `session.ws` and the reply stream, served by topcoat.

pub mod http;
pub mod origin;
pub mod stream;

use std::sync::Arc;

use pa_application::port::inbound::{
    Approvals, Assistant, Attachments, CalendarEvents, Erase, HarnessSettings, Mail, MailAssist, Models,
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
    pub voice_notes: Arc<dyn VoiceNotes>,
    pub transcription: Arc<dyn Transcription>,
    pub mail: Arc<dyn Mail>,
    pub mail_assist: Arc<dyn MailAssist>,
    pub harness: Arc<dyn HarnessSettings>,
    pub vault: Arc<dyn VaultSettings>,
    pub rounds: Arc<dyn Rounds>,
    pub attachments: Arc<dyn Attachments>,
    pub sync: Arc<dyn TaskSync>,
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
            voice_notes: services.voice_notes.clone(),
            transcription: services.transcription.clone(),
            mail: services.mail.clone(),
            mail_assist: services.mail_assist.clone(),
            harness: services.harness.clone(),
            vault: services.vault.clone(),
            rounds: services.rounds.clone(),
            attachments: services.attachments.clone(),
            sync: services.sync.clone(),
            streams,
        }
    }
}
