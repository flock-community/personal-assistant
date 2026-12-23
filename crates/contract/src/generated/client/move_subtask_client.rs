use super::super::wirespec::*;
use super::super::endpoint::move_subtask;
use super::super::model::position::Position;
use super::super::model::subtask::Subtask;
use super::super::model::problem::Problem;

pub struct MoveSubtaskClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> move_subtask::MoveSubtask::Call for MoveSubtaskClient<'a, S, T> {
    async fn move_subtask(&self, id: String, body: Position) -> Result<move_subtask::Response, WirespecError> {
        let request = move_subtask::Request::new(id, body);
        let raw_request = move_subtask::MoveSubtask::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        move_subtask::MoveSubtask::from_raw_response(self.serialization, raw_response)
    }
}
