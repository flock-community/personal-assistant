use super::super::wirespec::*;
use super::super::endpoint::edit_project;
use super::super::model::project_draft::ProjectDraft;
use super::super::model::project::Project;
use super::super::model::problem::Problem;

pub struct EditProjectClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> edit_project::EditProject::Call for EditProjectClient<'a, S, T> {
    async fn edit_project(&self, id: String, body: ProjectDraft) -> Result<edit_project::Response, WirespecError> {
        let request = edit_project::Request::new(id, body);
        let raw_request = edit_project::EditProject::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        edit_project::EditProject::from_raw_response(self.serialization, raw_response)
    }
}
