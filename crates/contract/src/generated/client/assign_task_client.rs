use super::super::wirespec::*;
use super::super::endpoint::assign_task;
use super::super::model::task_project::TaskProject;
use super::super::model::task::Task;
use super::super::model::problem::Problem;

pub struct AssignTaskClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> assign_task::AssignTask::Call for AssignTaskClient<'a, S, T> {
    async fn assign_task(&self, id: String, body: TaskProject) -> Result<assign_task::Response, WirespecError> {
        let request = assign_task::Request::new(id, body);
        let raw_request = assign_task::AssignTask::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        assign_task::AssignTask::from_raw_response(self.serialization, raw_response)
    }
}
