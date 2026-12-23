use super::super::wirespec::*;
use super::super::endpoint::erase_relation;
use super::super::model::erase_facts_request::EraseFactsRequest;
use super::super::model::erased_facts::ErasedFacts;
use super::super::model::problem::Problem;

pub struct EraseRelationClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> erase_relation::EraseRelation::Call for EraseRelationClient<'a, S, T> {
    async fn erase_relation(&self, id: String, body: EraseFactsRequest) -> Result<erase_relation::Response, WirespecError> {
        let request = erase_relation::Request::new(id, body);
        let raw_request = erase_relation::EraseRelation::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        erase_relation::EraseRelation::from_raw_response(self.serialization, raw_response)
    }
}
