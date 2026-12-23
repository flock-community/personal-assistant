use super::super::wirespec::*;
use super::super::endpoint::install_transcription;
use super::super::model::transcription_view::TranscriptionView;
use super::super::model::problem::Problem;

pub struct InstallTranscriptionClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> install_transcription::InstallTranscription::Call for InstallTranscriptionClient<'a, S, T> {
    async fn install_transcription(&self) -> Result<install_transcription::Response, WirespecError> {
        let request = install_transcription::Request::new();
        let raw_request = install_transcription::InstallTranscription::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        install_transcription::InstallTranscription::from_raw_response(self.serialization, raw_response)
    }
}
