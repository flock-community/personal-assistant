use super::super::wirespec::*;
use super::super::endpoint::list_mail;
use super::super::model::mail_list::MailList;
use super::super::model::problem::Problem;

pub struct ListMailClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_mail::ListMail::Call for ListMailClient<'a, S, T> {
    async fn list_mail(&self, q: Option<String>, after: Option<String>) -> Result<list_mail::Response, WirespecError> {
        let request = list_mail::Request::new(q, after);
        let raw_request = list_mail::ListMail::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_mail::ListMail::from_raw_response(self.serialization, raw_response)
    }
}
