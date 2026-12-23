use super::super::wirespec::*;
use super::super::endpoint::save_modes;
use super::super::model::mode_catalog_input::ModeCatalogInput;
use super::super::model::mode_catalog::ModeCatalog;
use super::super::model::problem::Problem;

pub struct SaveModesClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> save_modes::SaveModes::Call for SaveModesClient<'a, S, T> {
    async fn save_modes(&self, body: ModeCatalogInput) -> Result<save_modes::Response, WirespecError> {
        let request = save_modes::Request::new(body);
        let raw_request = save_modes::SaveModes::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        save_modes::SaveModes::from_raw_response(self.serialization, raw_response)
    }
}
