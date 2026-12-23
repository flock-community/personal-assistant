use super::super::wirespec::*;
use super::super::endpoint::get_mail;
use super::super::model::mail_message::MailMessage;
use super::super::model::problem::Problem;

pub struct GetMailClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_mail::GetMail::Call for GetMailClient<'a, S, T> {
    async fn get_mail(&self, id: String) -> Result<get_mail::Response, WirespecError> {
        let request = get_mail::Request::new(id);
        let raw_request = get_mail::GetMail::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_mail::GetMail::from_raw_response(self.serialization, raw_response)
    }
}
