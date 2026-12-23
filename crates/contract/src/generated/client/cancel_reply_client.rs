use super::super::wirespec::*;
use super::super::endpoint::cancel_reply;
use super::super::model::session_id::SessionId;

pub struct CancelReplyClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> cancel_reply::CancelReply::Call for CancelReplyClient<'a, S, T> {
    async fn cancel_reply(&self, id: SessionId) -> Result<cancel_reply::Response, WirespecError> {
        let request = cancel_reply::Request::new(id);
        let raw_request = cancel_reply::CancelReply::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        cancel_reply::CancelReply::from_raw_response(self.serialization, raw_response)
    }
}
