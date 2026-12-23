use super::super::wirespec::*;
use super::super::endpoint::close_mail_run_row;
use super::super::model::mail_run_close_request::MailRunCloseRequest;
use super::super::model::mail_run_report::MailRunReport;
use super::super::model::problem::Problem;

pub struct CloseMailRunRowClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> close_mail_run_row::CloseMailRunRow::Call for CloseMailRunRowClient<'a, S, T> {
    async fn close_mail_run_row(&self, id: String, body: MailRunCloseRequest) -> Result<close_mail_run_row::Response, WirespecError> {
        let request = close_mail_run_row::Request::new(id, body);
        let raw_request = close_mail_run_row::CloseMailRunRow::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        close_mail_run_row::CloseMailRunRow::from_raw_response(self.serialization, raw_response)
    }
}
