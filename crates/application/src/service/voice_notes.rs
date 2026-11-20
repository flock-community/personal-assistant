use std::sync::Arc;

use async_trait::async_trait;
use pa_domain::model::{ClientGroupRef, MessageId, SessionId, UserMessage};

use super::{ModeService, SessionService};
use crate::port::inbound::{
    SendMessages, SendOutcome, Sessions, VoiceNote, VoiceNoteContent, VoiceNoteOutcome, VoiceNotes,
};
use crate::port::outbound::{StoreError, Transcriber, TranscriptionError};

/// Receives a voice note (ADR 0034): the transcript enters as a Braindump Message, exactly as a typed one does.
/// The audio is not stored and is dropped when the call returns.
pub struct VoiceNoteService {
    transcriber: Arc<dyn Transcriber>,
    sessions: Arc<SessionService>,
    modes: Arc<ModeService>,
}

impl VoiceNoteService {
    pub fn new(
        transcriber: Arc<dyn Transcriber>,
        sessions: Arc<SessionService>,
        modes: Arc<ModeService>,
    ) -> Self {
        Self { transcriber, sessions, modes }
    }

    /// The Session that already holds this voice note's Message, if one does.
    fn stored_in(
        &self,
        group: &ClientGroupRef,
        message_id: MessageId,
    ) -> Result<Option<SessionId>, StoreError> {
        Ok(self
            .sessions
            .find_by_group_ref(group)?
            .filter(|session| session.user_messages().any(|m| m.id == message_id))
            .map(|session| session.id))
    }
}

#[async_trait]
impl VoiceNotes for VoiceNoteService {
    async fn receive(&self, note: VoiceNote) -> Result<VoiceNoteOutcome, StoreError> {
        // A Session of its own: the server never chooses an existing Session for a capture (ADR 0011). The group ref
        // is the capture id, so a voice note that is sent again joins the Session its first arrival minted.
        let group = ClientGroupRef(format!("voice-note:{}", note.message_id));
        // A voice note sent again because its acknowledgement was lost is acknowledged at once: it is not transcribed
        // a second time, and the Session it went into may since have been closed.
        if let Some(session_id) = self.stored_in(&group, note.message_id)? {
            return Ok(VoiceNoteOutcome::Stored { session_id });
        }
        let text = match note.content {
            // The phone transcribed it (ADR 0035): the laptop's transcriber is not asked.
            VoiceNoteContent::Transcript(text) => text.trim().to_string(),
            VoiceNoteContent::Audio(audio) => {
                let bytes = audio.len();
                let started = std::time::Instant::now();
                let text = match self.transcriber.transcribe(audio).await {
                    Ok(text) => text.trim().to_string(),
                    Err(error) => {
                        tracing::warn!(cause = %error, bytes, "voice note not transcribed");
                        return Ok(match error {
                            TranscriptionError::Unavailable(_) => VoiceNoteOutcome::Unavailable,
                            TranscriptionError::Failed(_) => VoiceNoteOutcome::Unreadable,
                            TranscriptionError::Off(why) => VoiceNoteOutcome::Off(why),
                        });
                    }
                };
                tracing::debug!(
                    bytes,
                    took_ms = started.elapsed().as_millis() as u64,
                    silent = text.is_empty(),
                    "voice note transcribed"
                );
                text
            }
        };
        if text.is_empty() {
            return Ok(VoiceNoteOutcome::Silent);
        }
        let message = UserMessage {
            mode: self.modes.current()?.voice_note_default,
            ..UserMessage::new(note.message_id, note.authored_at, text)
        };
        let command = SendMessages {
            attached: Default::default(),
            session_id: None,
            client_group_ref: Some(group.clone()),
            messages: vec![message],
        };
        match self.sessions.send(command).await? {
            SendOutcome::Accepted { session_id, .. } => Ok(VoiceNoteOutcome::Stored { session_id }),
            SendOutcome::UnknownSession(id) | SendOutcome::ClosedSession(id) => {
                // A second arrival that overtook the first while it was transcribed.
                match self.stored_in(&group, note.message_id)? {
                    Some(session_id) => Ok(VoiceNoteOutcome::Stored { session_id }),
                    None => Err(StoreError(format!("session {id} minted for a voice note is not open"))),
                }
            }
            SendOutcome::InvalidAttachments(_) => {
                Err(StoreError("a voice note carries no attachments".into()))
            }
        }
    }
}
