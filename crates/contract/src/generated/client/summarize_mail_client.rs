use super::super::wirespec::*;
use super::super::endpoint::summarize_mail;
use super::super::model::mail_summary_text::MailSummaryText;
use super::super::model::problem::Problem;

pub struct SummarizeMailClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> summarize_mail::SummarizeMail::Call for SummarizeMailClient<'a, S, T> {
    async fn summarize_mail(&self, id: String) -> Result<summarize_mail::Response, WirespecError> {
        let request = summarize_mail::Request::new(id);
        let raw_request = summarize_mail::SummarizeMail::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        summarize_mail::SummarizeMail::from_raw_response(self.serialization, raw_response)
    }
}
