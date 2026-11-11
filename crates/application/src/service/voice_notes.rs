use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::model::{ClientGroupRef, UserMessage};

use super::SessionService;
use crate::port::inbound::{SendMessages, SendOutcome, Sessions, VoiceNote, VoiceNoteOutcome, VoiceNotes};
use crate::port::outbound::{StoreError, Transcriber, TranscriptionError};

/// Receives a voice note (ADR 0034): the transcript enters as a Braindump Message, exactly as a typed one does.
/// The audio is not stored and is dropped when the call returns.
pub struct VoiceNoteService {
    transcriber: Arc<dyn Transcriber>,
    sessions: Arc<SessionService>,
}

impl VoiceNoteService {
    pub fn new(transcriber: Arc<dyn Transcriber>, sessions: Arc<SessionService>) -> Self {
        Self { transcriber, sessions }
    }
}

#[async_trait]
impl VoiceNotes for VoiceNoteService {
    async fn receive(&self, note: VoiceNote) -> Result<VoiceNoteOutcome, StoreError> {
        let bytes = note.audio.len();
        let started = std::time::Instant::now();
        let text = match self.transcriber.transcribe(note.audio).await {
            Ok(text) => text.trim().to_string(),
            Err(error) => {
                tracing::warn!(cause = %error, bytes, "voice note not transcribed");
                return Ok(match error {
                    TranscriptionError::Unavailable(_) => VoiceNoteOutcome::Unavailable,
                    TranscriptionError::Failed(_) => VoiceNoteOutcome::Unreadable,
                });
            }
        };
        tracing::debug!(
            bytes,
            took_ms = started.elapsed().as_millis() as u64,
            silent = text.is_empty(),
            "voice note transcribed"
        );
        if text.is_empty() {
            return Ok(VoiceNoteOutcome::Silent);
        }
        let message =
            UserMessage { braindump: true, ..UserMessage::new(note.message_id, note.authored_at, text) };
        // A Session of its own: the server never chooses an existing Session for a capture (ADR 0011). The group ref
        // is the capture id, so a voice note that is sent again joins the Session its first arrival minted.
        let group = ClientGroupRef(format!("voice-note:{}", note.message_id));
        let command =
            SendMessages { session_id: None, client_group_ref: Some(group), messages: vec![message] };
        match self.sessions.send(command).await? {
            SendOutcome::Accepted { session_id, .. } => Ok(VoiceNoteOutcome::Stored { session_id }),
            SendOutcome::UnknownSession(id) | SendOutcome::ClosedSession(id) => {
                Err(StoreError(format!("session {id} minted for a voice note is not open")))
            }
        }
    }
}
