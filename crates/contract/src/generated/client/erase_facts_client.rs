use super::super::wirespec::*;
use super::super::endpoint::erase_facts;
use super::super::model::erase_facts_request::EraseFactsRequest;
use super::super::model::erased_facts::ErasedFacts;
use super::super::model::problem::Problem;

pub struct EraseFactsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> erase_facts::EraseFacts::Call for EraseFactsClient<'a, S, T> {
    async fn erase_facts(&self, body: EraseFactsRequest) -> Result<erase_facts::Response, WirespecError> {
        let request = erase_facts::Request::new(body);
        let raw_request = erase_facts::EraseFacts::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        erase_facts::EraseFacts::from_raw_response(self.serialization, raw_response)
    }
}
