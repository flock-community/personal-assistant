use super::super::wirespec::*;
use super::super::endpoint::retry_reply;
use super::super::model::session_id::SessionId;
use super::super::model::retry_request::RetryRequest;
use super::super::model::send_messages_receipt::SendMessagesReceipt;
use super::super::model::problem::Problem;

pub struct RetryReplyClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> retry_reply::RetryReply::Call for RetryReplyClient<'a, S, T> {
    async fn retry_reply(&self, id: SessionId, body: RetryRequest) -> Result<retry_reply::Response, WirespecError> {
        let request = retry_reply::Request::new(id, body);
        let raw_request = retry_reply::RetryReply::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        retry_reply::RetryReply::from_raw_response(self.serialization, raw_response)
    }
}
