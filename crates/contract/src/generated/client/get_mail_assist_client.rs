use super::super::wirespec::*;
use super::super::endpoint::get_mail_assist;
use super::super::model::mail_assist::MailAssist;

pub struct GetMailAssistClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_mail_assist::GetMailAssist::Call for GetMailAssistClient<'a, S, T> {
    async fn get_mail_assist(&self, id: String) -> Result<get_mail_assist::Response, WirespecError> {
        let request = get_mail_assist::Request::new(id);
        let raw_request = get_mail_assist::GetMailAssist::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_mail_assist::GetMailAssist::from_raw_response(self.serialization, raw_response)
    }
}
