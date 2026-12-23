use super::super::wirespec::*;
use super::super::endpoint::erase_everything;
use super::super::model::erase_everything_request::EraseEverythingRequest;
use super::super::model::erased_everything::ErasedEverything;
use super::super::model::problem::Problem;

pub struct EraseEverythingClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> erase_everything::EraseEverything::Call for EraseEverythingClient<'a, S, T> {
    async fn erase_everything(&self, body: EraseEverythingRequest) -> Result<erase_everything::Response, WirespecError> {
        let request = erase_everything::Request::new(body);
        let raw_request = erase_everything::EraseEverything::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        erase_everything::EraseEverything::from_raw_response(self.serialization, raw_response)
    }
}
