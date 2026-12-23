use super::super::wirespec::*;
use super::super::endpoint::switch_model;
use super::super::model::model_choice::ModelChoice;
use super::super::model::model_list::ModelList;
use super::super::model::problem::Problem;

pub struct SwitchModelClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> switch_model::SwitchModel::Call for SwitchModelClient<'a, S, T> {
    async fn switch_model(&self, body: ModelChoice) -> Result<switch_model::Response, WirespecError> {
        let request = switch_model::Request::new(body);
        let raw_request = switch_model::SwitchModel::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        switch_model::SwitchModel::from_raw_response(self.serialization, raw_response)
    }
}
