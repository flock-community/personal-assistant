use super::super::wirespec::*;
use super::super::endpoint::list_subtasks;
use super::super::model::subtask::Subtask;

pub struct ListSubtasksClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_subtasks::ListSubtasks::Call for ListSubtasksClient<'a, S, T> {
    async fn list_subtasks(&self) -> Result<list_subtasks::Response, WirespecError> {
        let request = list_subtasks::Request::new();
        let raw_request = list_subtasks::ListSubtasks::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_subtasks::ListSubtasks::from_raw_response(self.serialization, raw_response)
    }
}
