use super::super::wirespec::*;
use super::super::endpoint::get_assistant;
use super::super::model::assistant_name::AssistantName;

pub struct GetAssistantClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_assistant::GetAssistant::Call for GetAssistantClient<'a, S, T> {
    async fn get_assistant(&self) -> Result<get_assistant::Response, WirespecError> {
        let request = get_assistant::Request::new();
        let raw_request = get_assistant::GetAssistant::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_assistant::GetAssistant::from_raw_response(self.serialization, raw_response)
    }
}
