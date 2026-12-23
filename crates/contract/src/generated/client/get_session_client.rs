use super::super::wirespec::*;
use super::super::endpoint::get_session;
use super::super::model::session_id::SessionId;
use super::super::model::session::Session;
use super::super::model::problem::Problem;

pub struct GetSessionClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_session::GetSession::Call for GetSessionClient<'a, S, T> {
    async fn get_session(&self, id: SessionId) -> Result<get_session::Response, WirespecError> {
        let request = get_session::Request::new(id);
        let raw_request = get_session::GetSession::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_session::GetSession::from_raw_response(self.serialization, raw_response)
    }
}
