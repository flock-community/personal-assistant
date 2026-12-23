use super::super::wirespec::*;
use super::super::endpoint::create_subtask;
use super::super::model::task_change::TaskChange;
use super::super::model::subtask::Subtask;
use super::super::model::problem::Problem;

pub struct CreateSubtaskClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> create_subtask::CreateSubtask::Call for CreateSubtaskClient<'a, S, T> {
    async fn create_subtask(&self, id: String, body: TaskChange) -> Result<create_subtask::Response, WirespecError> {
        let request = create_subtask::Request::new(id, body);
        let raw_request = create_subtask::CreateSubtask::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        create_subtask::CreateSubtask::from_raw_response(self.serialization, raw_response)
    }
}
