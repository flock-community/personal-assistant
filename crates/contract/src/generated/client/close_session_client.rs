use super::super::wirespec::*;
use super::super::endpoint::close_session;
use super::super::model::session_id::SessionId;
use super::super::model::session::Session;
use super::super::model::problem::Problem;

pub struct CloseSessionClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> close_session::CloseSession::Call for CloseSessionClient<'a, S, T> {
    async fn close_session(&self, id: SessionId) -> Result<close_session::Response, WirespecError> {
        let request = close_session::Request::new(id);
        let raw_request = close_session::CloseSession::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        close_session::CloseSession::from_raw_response(self.serialization, raw_response)
    }
}
