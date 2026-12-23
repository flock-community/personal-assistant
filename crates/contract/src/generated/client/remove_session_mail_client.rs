use super::super::wirespec::*;
use super::super::endpoint::remove_session_mail;
use super::super::model::session_id::SessionId;
use super::super::model::session::Session;
use super::super::model::problem::Problem;

pub struct RemoveSessionMailClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> remove_session_mail::RemoveSessionMail::Call for RemoveSessionMailClient<'a, S, T> {
    async fn remove_session_mail(&self, id: SessionId) -> Result<remove_session_mail::Response, WirespecError> {
        let request = remove_session_mail::Request::new(id);
        let raw_request = remove_session_mail::RemoveSessionMail::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        remove_session_mail::RemoveSessionMail::from_raw_response(self.serialization, raw_response)
    }
}
