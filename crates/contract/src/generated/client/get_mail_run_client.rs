use super::super::wirespec::*;
use super::super::endpoint::get_mail_run;
use super::super::model::mail_run_report::MailRunReport;
use super::super::model::problem::Problem;

pub struct GetMailRunClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_mail_run::GetMailRun::Call for GetMailRunClient<'a, S, T> {
    async fn get_mail_run(&self) -> Result<get_mail_run::Response, WirespecError> {
        let request = get_mail_run::Request::new();
        let raw_request = get_mail_run::GetMailRun::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_mail_run::GetMailRun::from_raw_response(self.serialization, raw_response)
    }
}
