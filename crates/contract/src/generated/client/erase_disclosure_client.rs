use super::super::wirespec::*;
use super::super::endpoint::erase_disclosure;
use super::super::model::disclosure::Disclosure;
use super::super::model::problem::Problem;

pub struct EraseDisclosureClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> erase_disclosure::EraseDisclosure::Call for EraseDisclosureClient<'a, S, T> {
    async fn erase_disclosure(&self, id: String) -> Result<erase_disclosure::Response, WirespecError> {
        let request = erase_disclosure::Request::new(id);
        let raw_request = erase_disclosure::EraseDisclosure::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        erase_disclosure::EraseDisclosure::from_raw_response(self.serialization, raw_response)
    }
}
