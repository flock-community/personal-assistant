use super::super::wirespec::*;
use super::super::endpoint::open_reply_stream;
use super::super::model::session_id::SessionId;
use super::super::model::problem::Problem;

pub struct OpenReplyStreamClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> open_reply_stream::OpenReplyStream::Call for OpenReplyStreamClient<'a, S, T> {
    async fn open_reply_stream(&self, id: SessionId) -> Result<open_reply_stream::Response, WirespecError> {
        let request = open_reply_stream::Request::new(id);
        let raw_request = open_reply_stream::OpenReplyStream::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        open_reply_stream::OpenReplyStream::from_raw_response(self.serialization, raw_response)
    }
}
