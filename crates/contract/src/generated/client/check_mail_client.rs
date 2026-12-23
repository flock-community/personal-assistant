use super::super::wirespec::*;
use super::super::endpoint::check_mail;
use super::super::model::mail_verdict_view::MailVerdictView;
use super::super::model::problem::Problem;

pub struct CheckMailClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> check_mail::CheckMail::Call for CheckMailClient<'a, S, T> {
    async fn check_mail(&self, id: String) -> Result<check_mail::Response, WirespecError> {
        let request = check_mail::Request::new(id);
        let raw_request = check_mail::CheckMail::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        check_mail::CheckMail::from_raw_response(self.serialization, raw_response)
    }
}
