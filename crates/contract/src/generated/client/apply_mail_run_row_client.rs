use super::super::wirespec::*;
use super::super::endpoint::apply_mail_run_row;
use super::super::model::mail_run_apply_request::MailRunApplyRequest;
use super::super::model::mail_run_report::MailRunReport;
use super::super::model::problem::Problem;

pub struct ApplyMailRunRowClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> apply_mail_run_row::ApplyMailRunRow::Call for ApplyMailRunRowClient<'a, S, T> {
    async fn apply_mail_run_row(&self, id: String, body: MailRunApplyRequest) -> Result<apply_mail_run_row::Response, WirespecError> {
        let request = apply_mail_run_row::Request::new(id, body);
        let raw_request = apply_mail_run_row::ApplyMailRunRow::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        apply_mail_run_row::ApplyMailRunRow::from_raw_response(self.serialization, raw_response)
    }
}
