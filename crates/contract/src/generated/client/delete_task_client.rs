use super::super::wirespec::*;
use super::super::endpoint::delete_task;
use super::super::model::task::Task;
use super::super::model::problem::Problem;

pub struct DeleteTaskClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> delete_task::DeleteTask::Call for DeleteTaskClient<'a, S, T> {
    async fn delete_task(&self, id: String) -> Result<delete_task::Response, WirespecError> {
        let request = delete_task::Request::new(id);
        let raw_request = delete_task::DeleteTask::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        delete_task::DeleteTask::from_raw_response(self.serialization, raw_response)
    }
}
