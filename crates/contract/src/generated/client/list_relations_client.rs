use super::super::wirespec::*;
use super::super::endpoint::list_relations;
use super::super::model::relation_summary::RelationSummary;

pub struct ListRelationsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_relations::ListRelations::Call for ListRelationsClient<'a, S, T> {
    async fn list_relations(&self) -> Result<list_relations::Response, WirespecError> {
        let request = list_relations::Request::new();
        let raw_request = list_relations::ListRelations::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_relations::ListRelations::from_raw_response(self.serialization, raw_response)
    }
}
