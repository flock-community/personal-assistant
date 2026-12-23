use super::super::wirespec::*;
use super::super::endpoint::open_session;
use super::super::model::open_session_request::OpenSessionRequest;
use super::super::model::session::Session;
use super::super::model::problem::Problem;

pub struct OpenSessionClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> open_session::OpenSession::Call for OpenSessionClient<'a, S, T> {
    async fn open_session(&self, body: OpenSessionRequest) -> Result<open_session::Response, WirespecError> {
        let request = open_session::Request::new(body);
        let raw_request = open_session::OpenSession::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        open_session::OpenSession::from_raw_response(self.serialization, raw_response)
    }
}
