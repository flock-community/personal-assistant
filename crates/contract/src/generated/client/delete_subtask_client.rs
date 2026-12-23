use super::super::wirespec::*;
use super::super::endpoint::delete_subtask;
use super::super::model::subtask::Subtask;
use super::super::model::problem::Problem;

pub struct DeleteSubtaskClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> delete_subtask::DeleteSubtask::Call for DeleteSubtaskClient<'a, S, T> {
    async fn delete_subtask(&self, id: String) -> Result<delete_subtask::Response, WirespecError> {
        let request = delete_subtask::Request::new(id);
        let raw_request = delete_subtask::DeleteSubtask::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        delete_subtask::DeleteSubtask::from_raw_response(self.serialization, raw_response)
    }
}
