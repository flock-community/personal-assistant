use super::super::wirespec::*;
use super::super::endpoint::add_relation_address;
use super::super::model::relation_summary::RelationSummary;
use super::super::model::problem::Problem;

pub struct AddRelationAddressClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> add_relation_address::AddRelationAddress::Call for AddRelationAddressClient<'a, S, T> {
    async fn add_relation_address(&self, id: String, address: String) -> Result<add_relation_address::Response, WirespecError> {
        let request = add_relation_address::Request::new(id, address);
        let raw_request = add_relation_address::AddRelationAddress::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        add_relation_address::AddRelationAddress::from_raw_response(self.serialization, raw_response)
    }
}
