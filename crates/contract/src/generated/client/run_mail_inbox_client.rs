use super::super::wirespec::*;
use super::super::endpoint::run_mail_inbox;
use super::super::model::mail_run_report::MailRunReport;
use super::super::model::problem::Problem;

pub struct RunMailInboxClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> run_mail_inbox::RunMailInbox::Call for RunMailInboxClient<'a, S, T> {
    async fn run_mail_inbox(&self) -> Result<run_mail_inbox::Response, WirespecError> {
        let request = run_mail_inbox::Request::new();
        let raw_request = run_mail_inbox::RunMailInbox::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        run_mail_inbox::RunMailInbox::from_raw_response(self.serialization, raw_response)
    }
}
