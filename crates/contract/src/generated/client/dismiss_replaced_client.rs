use super::super::wirespec::*;
use super::super::endpoint::dismiss_replaced;
use super::super::model::task::Task;
use super::super::model::problem::Problem;

pub struct DismissReplacedClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> dismiss_replaced::DismissReplaced::Call for DismissReplacedClient<'a, S, T> {
    async fn dismiss_replaced(&self, id: String) -> Result<dismiss_replaced::Response, WirespecError> {
        let request = dismiss_replaced::Request::new(id);
        let raw_request = dismiss_replaced::DismissReplaced::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        dismiss_replaced::DismissReplaced::from_raw_response(self.serialization, raw_response)
    }
}
