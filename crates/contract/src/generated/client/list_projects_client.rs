use super::super::wirespec::*;
use super::super::endpoint::list_projects;
use super::super::model::project::Project;

pub struct ListProjectsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_projects::ListProjects::Call for ListProjectsClient<'a, S, T> {
    async fn list_projects(&self) -> Result<list_projects::Response, WirespecError> {
        let request = list_projects::Request::new();
        let raw_request = list_projects::ListProjects::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_projects::ListProjects::from_raw_response(self.serialization, raw_response)
    }
}
