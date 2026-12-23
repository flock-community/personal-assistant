use super::super::wirespec::*;
use super::super::endpoint::remove_speech_model;
use super::super::model::transcription_view::TranscriptionView;
use super::super::model::problem::Problem;

pub struct RemoveSpeechModelClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> remove_speech_model::RemoveSpeechModel::Call for RemoveSpeechModelClient<'a, S, T> {
    async fn remove_speech_model(&self, name: String) -> Result<remove_speech_model::Response, WirespecError> {
        let request = remove_speech_model::Request::new(name);
        let raw_request = remove_speech_model::RemoveSpeechModel::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        remove_speech_model::RemoveSpeechModel::from_raw_response(self.serialization, raw_response)
    }
}
