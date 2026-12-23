use super::super::wirespec::*;
use super::super::endpoint::move_task;
use super::super::model::position::Position;
use super::super::model::task::Task;
use super::super::model::problem::Problem;

pub struct MoveTaskClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> move_task::MoveTask::Call for MoveTaskClient<'a, S, T> {
    async fn move_task(&self, id: String, body: Position) -> Result<move_task::Response, WirespecError> {
        let request = move_task::Request::new(id, body);
        let raw_request = move_task::MoveTask::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        move_task::MoveTask::from_raw_response(self.serialization, raw_response)
    }
}
