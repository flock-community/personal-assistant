use super::super::wirespec::*;
use super::super::endpoint::unreport_spam;
use super::super::model::mail_act_answer::MailActAnswer;
use super::super::model::mail_act_outcome::MailActOutcome;
use super::super::model::problem::Problem;

pub struct UnreportSpamClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> unreport_spam::UnreportSpam::Call for UnreportSpamClient<'a, S, T> {
    async fn unreport_spam(&self, id: String, body: MailActAnswer) -> Result<unreport_spam::Response, WirespecError> {
        let request = unreport_spam::Request::new(id, body);
        let raw_request = unreport_spam::UnreportSpam::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        unreport_spam::UnreportSpam::from_raw_response(self.serialization, raw_response)
    }
}
