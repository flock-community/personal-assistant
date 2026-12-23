use super::super::wirespec::*;
use super::super::endpoint::find_facts;
use super::super::model::find_facts_request::FindFactsRequest;
use super::super::model::erasable_fact::ErasableFact;
use super::super::model::problem::Problem;

pub struct FindFactsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> find_facts::FindFacts::Call for FindFactsClient<'a, S, T> {
    async fn find_facts(&self, body: FindFactsRequest) -> Result<find_facts::Response, WirespecError> {
        let request = find_facts::Request::new(body);
        let raw_request = find_facts::FindFacts::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        find_facts::FindFacts::from_raw_response(self.serialization, raw_response)
    }
}
