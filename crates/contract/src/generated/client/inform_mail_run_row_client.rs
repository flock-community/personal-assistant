use super::super::wirespec::*;
use super::super::endpoint::inform_mail_run_row;
use super::super::model::mail_run_inform_request::MailRunInformRequest;
use super::super::model::mail_act_outcome::MailActOutcome;
use super::super::model::problem::Problem;

pub struct InformMailRunRowClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> inform_mail_run_row::InformMailRunRow::Call for InformMailRunRowClient<'a, S, T> {
    async fn inform_mail_run_row(&self, id: String, body: MailRunInformRequest) -> Result<inform_mail_run_row::Response, WirespecError> {
        let request = inform_mail_run_row::Request::new(id, body);
        let raw_request = inform_mail_run_row::InformMailRunRow::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        inform_mail_run_row::InformMailRunRow::from_raw_response(self.serialization, raw_response)
    }
}
