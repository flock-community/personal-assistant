use super::super::wirespec::*;
use super::super::endpoint::rename_relation;
use super::super::model::relation_name::RelationName;
use super::super::model::renamed_relation::RenamedRelation;
use super::super::model::problem::Problem;

pub struct RenameRelationClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> rename_relation::RenameRelation::Call for RenameRelationClient<'a, S, T> {
    async fn rename_relation(&self, id: String, body: RelationName) -> Result<rename_relation::Response, WirespecError> {
        let request = rename_relation::Request::new(id, body);
        let raw_request = rename_relation::RenameRelation::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        rename_relation::RenameRelation::from_raw_response(self.serialization, raw_response)
    }
}
