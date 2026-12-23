use super::super::wirespec::*;
use super::super::endpoint::archive_project;
use super::super::model::project_archived::ProjectArchived;
use super::super::model::project::Project;
use super::super::model::problem::Problem;

pub struct ArchiveProjectClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> archive_project::ArchiveProject::Call for ArchiveProjectClient<'a, S, T> {
    async fn archive_project(&self, id: String, body: ProjectArchived) -> Result<archive_project::Response, WirespecError> {
        let request = archive_project::Request::new(id, body);
        let raw_request = archive_project::ArchiveProject::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        archive_project::ArchiveProject::from_raw_response(self.serialization, raw_response)
    }
}
