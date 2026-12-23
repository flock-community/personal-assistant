use super::super::wirespec::*;
use super::super::endpoint::post_transcription;
use super::super::model::transcript::Transcript;
use super::super::model::problem::Problem;

pub struct PostTranscriptionClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> post_transcription::PostTranscription::Call for PostTranscriptionClient<'a, S, T> {
    async fn post_transcription(&self, content_type: Option<String>, body: Vec<u8>) -> Result<post_transcription::Response, WirespecError> {
        let request = post_transcription::Request::new(content_type, body);
        let raw_request = post_transcription::PostTranscription::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        post_transcription::PostTranscription::from_raw_response(self.serialization, raw_response)
    }
}
