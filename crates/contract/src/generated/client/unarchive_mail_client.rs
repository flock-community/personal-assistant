use super::super::wirespec::*;
use super::super::endpoint::unarchive_mail;
use super::super::model::mail_act_answer::MailActAnswer;
use super::super::model::mail_act_outcome::MailActOutcome;
use super::super::model::problem::Problem;

pub struct UnarchiveMailClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> unarchive_mail::UnarchiveMail::Call for UnarchiveMailClient<'a, S, T> {
    async fn unarchive_mail(&self, id: String, body: MailActAnswer) -> Result<unarchive_mail::Response, WirespecError> {
        let request = unarchive_mail::Request::new(id, body);
        let raw_request = unarchive_mail::UnarchiveMail::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        unarchive_mail::UnarchiveMail::from_raw_response(self.serialization, raw_response)
    }
}
