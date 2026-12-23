use super::super::wirespec::*;
use super::super::endpoint::move_project;
use super::super::model::position::Position;
use super::super::model::project::Project;
use super::super::model::problem::Problem;

pub struct MoveProjectClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> move_project::MoveProject::Call for MoveProjectClient<'a, S, T> {
    async fn move_project(&self, id: String, body: Position) -> Result<move_project::Response, WirespecError> {
        let request = move_project::Request::new(id, body);
        let raw_request = move_project::MoveProject::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        move_project::MoveProject::from_raw_response(self.serialization, raw_response)
    }
}
