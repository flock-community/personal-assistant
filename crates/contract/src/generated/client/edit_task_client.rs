use super::super::wirespec::*;
use super::super::endpoint::edit_task;
use super::super::model::task_change::TaskChange;
use super::super::model::task::Task;
use super::super::model::problem::Problem;

pub struct EditTaskClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> edit_task::EditTask::Call for EditTaskClient<'a, S, T> {
    async fn edit_task(&self, id: String, body: TaskChange) -> Result<edit_task::Response, WirespecError> {
        let request = edit_task::Request::new(id, body);
        let raw_request = edit_task::EditTask::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        edit_task::EditTask::from_raw_response(self.serialization, raw_response)
    }
}
