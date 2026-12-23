use super::super::wirespec::*;
use super::super::endpoint::relation_facts;
use super::super::model::erasable_fact::ErasableFact;
use super::super::model::problem::Problem;

pub struct RelationFactsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> relation_facts::RelationFacts::Call for RelationFactsClient<'a, S, T> {
    async fn relation_facts(&self, id: String) -> Result<relation_facts::Response, WirespecError> {
        let request = relation_facts::Request::new(id);
        let raw_request = relation_facts::RelationFacts::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        relation_facts::RelationFacts::from_raw_response(self.serialization, raw_response)
    }
}
