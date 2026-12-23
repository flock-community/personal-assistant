use super::super::wirespec::*;
use super::super::endpoint::archive_mail;
use super::super::model::mail_act_answer::MailActAnswer;
use super::super::model::mail_act_outcome::MailActOutcome;
use super::super::model::problem::Problem;

pub struct ArchiveMailClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> archive_mail::ArchiveMail::Call for ArchiveMailClient<'a, S, T> {
    async fn archive_mail(&self, id: String, body: MailActAnswer) -> Result<archive_mail::Response, WirespecError> {
        let request = archive_mail::Request::new(id, body);
        let raw_request = archive_mail::ArchiveMail::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        archive_mail::ArchiveMail::from_raw_response(self.serialization, raw_response)
    }
}
