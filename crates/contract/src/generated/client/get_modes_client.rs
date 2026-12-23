use super::super::wirespec::*;
use super::super::endpoint::get_modes;
use super::super::model::mode_catalog::ModeCatalog;

pub struct GetModesClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_modes::GetModes::Call for GetModesClient<'a, S, T> {
    async fn get_modes(&self) -> Result<get_modes::Response, WirespecError> {
        let request = get_modes::Request::new();
        let raw_request = get_modes::GetModes::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_modes::GetModes::from_raw_response(self.serialization, raw_response)
    }
}
