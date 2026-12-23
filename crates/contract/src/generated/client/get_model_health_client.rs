use super::super::wirespec::*;
use super::super::endpoint::get_model_health;
use super::super::model::model_health::ModelHealth;

pub struct GetModelHealthClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_model_health::GetModelHealth::Call for GetModelHealthClient<'a, S, T> {
    async fn get_model_health(&self) -> Result<get_model_health::Response, WirespecError> {
        let request = get_model_health::Request::new();
        let raw_request = get_model_health::GetModelHealth::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_model_health::GetModelHealth::from_raw_response(self.serialization, raw_response)
    }
}
