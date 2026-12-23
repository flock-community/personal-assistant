use super::super::wirespec::*;
use super::super::endpoint::delete_project;
use super::super::model::project::Project;
use super::super::model::problem::Problem;

pub struct DeleteProjectClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> delete_project::DeleteProject::Call for DeleteProjectClient<'a, S, T> {
    async fn delete_project(&self, id: String) -> Result<delete_project::Response, WirespecError> {
        let request = delete_project::Request::new(id);
        let raw_request = delete_project::DeleteProject::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        delete_project::DeleteProject::from_raw_response(self.serialization, raw_response)
    }
}
