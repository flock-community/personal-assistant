use super::super::wirespec::*;
use super::super::endpoint::post_voice_note;
use super::super::model::message_id::MessageId;
use super::super::model::instant::Instant;
use super::super::model::voice_note_receipt::VoiceNoteReceipt;
use super::super::model::problem::Problem;

pub struct PostVoiceNoteClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> post_voice_note::PostVoiceNote::Call for PostVoiceNoteClient<'a, S, T> {
    async fn post_voice_note(&self, voice_note_id: MessageId, voice_note_authored_at: Instant, content_type: Option<String>, body: Vec<u8>) -> Result<post_voice_note::Response, WirespecError> {
        let request = post_voice_note::Request::new(voice_note_id, voice_note_authored_at, content_type, body);
        let raw_request = post_voice_note::PostVoiceNote::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        post_voice_note::PostVoiceNote::from_raw_response(self.serialization, raw_response)
    }
}
