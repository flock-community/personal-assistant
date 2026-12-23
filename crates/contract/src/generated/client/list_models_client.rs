use super::super::wirespec::*;
use super::super::endpoint::list_models;
use super::super::model::model_list::ModelList;
use super::super::model::problem::Problem;

pub struct ListModelsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_models::ListModels::Call for ListModelsClient<'a, S, T> {
    async fn list_models(&self) -> Result<list_models::Response, WirespecError> {
        let request = list_models::Request::new();
        let raw_request = list_models::ListModels::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_models::ListModels::from_raw_response(self.serialization, raw_response)
    }
}
