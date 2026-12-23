use super::super::wirespec::*;
use super::super::endpoint::post_messages;
use super::super::model::send_messages::SendMessages;
use super::super::model::send_messages_receipt::SendMessagesReceipt;
use super::super::model::problem::Problem;

pub struct PostMessagesClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> post_messages::PostMessages::Call for PostMessagesClient<'a, S, T> {
    async fn post_messages(&self, body: SendMessages) -> Result<post_messages::Response, WirespecError> {
        let request = post_messages::Request::new(body);
        let raw_request = post_messages::PostMessages::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        post_messages::PostMessages::from_raw_response(self.serialization, raw_response)
    }
}
