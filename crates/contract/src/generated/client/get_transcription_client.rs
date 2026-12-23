use super::super::wirespec::*;
use super::super::endpoint::get_transcription;
use super::super::model::transcription_view::TranscriptionView;

pub struct GetTranscriptionClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_transcription::GetTranscription::Call for GetTranscriptionClient<'a, S, T> {
    async fn get_transcription(&self) -> Result<get_transcription::Response, WirespecError> {
        let request = get_transcription::Request::new();
        let raw_request = get_transcription::GetTranscription::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_transcription::GetTranscription::from_raw_response(self.serialization, raw_response)
    }
}
