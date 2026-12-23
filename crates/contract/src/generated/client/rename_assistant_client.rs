use super::super::wirespec::*;
use super::super::endpoint::rename_assistant;
use super::super::model::assistant_name::AssistantName;
use super::super::model::problem::Problem;

pub struct RenameAssistantClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> rename_assistant::RenameAssistant::Call for RenameAssistantClient<'a, S, T> {
    async fn rename_assistant(&self, body: AssistantName) -> Result<rename_assistant::Response, WirespecError> {
        let request = rename_assistant::Request::new(body);
        let raw_request = rename_assistant::RenameAssistant::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        rename_assistant::RenameAssistant::from_raw_response(self.serialization, raw_response)
    }
}
