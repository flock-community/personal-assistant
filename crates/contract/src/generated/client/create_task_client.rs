use super::super::wirespec::*;
use super::super::endpoint::create_task;
use super::super::model::task_draft::TaskDraft;
use super::super::model::task::Task;
use super::super::model::problem::Problem;

pub struct CreateTaskClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> create_task::CreateTask::Call for CreateTaskClient<'a, S, T> {
    async fn create_task(&self, body: TaskDraft) -> Result<create_task::Response, WirespecError> {
        let request = create_task::Request::new(body);
        let raw_request = create_task::CreateTask::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        create_task::CreateTask::from_raw_response(self.serialization, raw_response)
    }
}
