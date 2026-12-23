use super::super::wirespec::*;
use super::super::endpoint::create_project;
use super::super::model::project_draft::ProjectDraft;
use super::super::model::project::Project;
use super::super::model::problem::Problem;

pub struct CreateProjectClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> create_project::CreateProject::Call for CreateProjectClient<'a, S, T> {
    async fn create_project(&self, body: ProjectDraft) -> Result<create_project::Response, WirespecError> {
        let request = create_project::Request::new(body);
        let raw_request = create_project::CreateProject::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        create_project::CreateProject::from_raw_response(self.serialization, raw_response)
    }
}
