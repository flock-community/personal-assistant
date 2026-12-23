use super::super::wirespec::*;
use super::super::endpoint::report_spam;
use super::super::model::mail_act_answer::MailActAnswer;
use super::super::model::mail_act_outcome::MailActOutcome;
use super::super::model::problem::Problem;

pub struct ReportSpamClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> report_spam::ReportSpam::Call for ReportSpamClient<'a, S, T> {
    async fn report_spam(&self, id: String, body: MailActAnswer) -> Result<report_spam::Response, WirespecError> {
        let request = report_spam::Request::new(id, body);
        let raw_request = report_spam::ReportSpam::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        report_spam::ReportSpam::from_raw_response(self.serialization, raw_response)
    }
}
