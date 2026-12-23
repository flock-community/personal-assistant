use super::super::wirespec::*;
use super::super::endpoint::set_task_done;
use super::super::model::task_done::TaskDone;
use super::super::model::task::Task;
use super::super::model::problem::Problem;

pub struct SetTaskDoneClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> set_task_done::SetTaskDone::Call for SetTaskDoneClient<'a, S, T> {
    async fn set_task_done(&self, id: String, body: TaskDone) -> Result<set_task_done::Response, WirespecError> {
        let request = set_task_done::Request::new(id, body);
        let raw_request = set_task_done::SetTaskDone::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        set_task_done::SetTaskDone::from_raw_response(self.serialization, raw_response)
    }
}
