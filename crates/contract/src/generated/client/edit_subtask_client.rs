use super::super::wirespec::*;
use super::super::endpoint::edit_subtask;
use super::super::model::task_change::TaskChange;
use super::super::model::subtask::Subtask;
use super::super::model::problem::Problem;

pub struct EditSubtaskClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> edit_subtask::EditSubtask::Call for EditSubtaskClient<'a, S, T> {
    async fn edit_subtask(&self, id: String, body: TaskChange) -> Result<edit_subtask::Response, WirespecError> {
        let request = edit_subtask::Request::new(id, body);
        let raw_request = edit_subtask::EditSubtask::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        edit_subtask::EditSubtask::from_raw_response(self.serialization, raw_response)
    }
}
