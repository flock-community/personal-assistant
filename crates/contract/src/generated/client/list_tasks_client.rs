use super::super::wirespec::*;
use super::super::endpoint::list_tasks;
use super::super::model::task::Task;

pub struct ListTasksClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_tasks::ListTasks::Call for ListTasksClient<'a, S, T> {
    async fn list_tasks(&self) -> Result<list_tasks::Response, WirespecError> {
        let request = list_tasks::Request::new();
        let raw_request = list_tasks::ListTasks::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_tasks::ListTasks::from_raw_response(self.serialization, raw_response)
    }
}
