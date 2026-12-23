use super::super::wirespec::*;
use super::super::endpoint::remove_relation_address;
use super::super::model::relation_summary::RelationSummary;
use super::super::model::problem::Problem;

pub struct RemoveRelationAddressClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> remove_relation_address::RemoveRelationAddress::Call for RemoveRelationAddressClient<'a, S, T> {
    async fn remove_relation_address(&self, id: String, address: String) -> Result<remove_relation_address::Response, WirespecError> {
        let request = remove_relation_address::Request::new(id, address);
        let raw_request = remove_relation_address::RemoveRelationAddress::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        remove_relation_address::RemoveRelationAddress::from_raw_response(self.serialization, raw_response)
    }
}
