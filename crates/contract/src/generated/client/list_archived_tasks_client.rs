use super::super::wirespec::*;
use super::super::endpoint::list_archived_tasks;
use super::super::model::task::Task;

pub struct ListArchivedTasksClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_archived_tasks::ListArchivedTasks::Call for ListArchivedTasksClient<'a, S, T> {
    async fn list_archived_tasks(&self) -> Result<list_archived_tasks::Response, WirespecError> {
        let request = list_archived_tasks::Request::new();
        let raw_request = list_archived_tasks::ListArchivedTasks::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_archived_tasks::ListArchivedTasks::from_raw_response(self.serialization, raw_response)
    }
}
