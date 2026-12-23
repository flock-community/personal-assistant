use super::super::wirespec::*;
use super::super::endpoint::set_subtask_done;
use super::super::model::task_done::TaskDone;
use super::super::model::subtask::Subtask;
use super::super::model::problem::Problem;

pub struct SetSubtaskDoneClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> set_subtask_done::SetSubtaskDone::Call for SetSubtaskDoneClient<'a, S, T> {
    async fn set_subtask_done(&self, id: String, body: TaskDone) -> Result<set_subtask_done::Response, WirespecError> {
        let request = set_subtask_done::Request::new(id, body);
        let raw_request = set_subtask_done::SetSubtaskDone::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        set_subtask_done::SetSubtaskDone::from_raw_response(self.serialization, raw_response)
    }
}
