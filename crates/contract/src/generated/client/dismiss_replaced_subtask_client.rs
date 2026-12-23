use super::super::wirespec::*;
use super::super::endpoint::dismiss_replaced_subtask;
use super::super::model::subtask::Subtask;
use super::super::model::problem::Problem;

pub struct DismissReplacedSubtaskClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> dismiss_replaced_subtask::DismissReplacedSubtask::Call for DismissReplacedSubtaskClient<'a, S, T> {
    async fn dismiss_replaced_subtask(&self, id: String) -> Result<dismiss_replaced_subtask::Response, WirespecError> {
        let request = dismiss_replaced_subtask::Request::new(id);
        let raw_request = dismiss_replaced_subtask::DismissReplacedSubtask::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        dismiss_replaced_subtask::DismissReplacedSubtask::from_raw_response(self.serialization, raw_response)
    }
}
