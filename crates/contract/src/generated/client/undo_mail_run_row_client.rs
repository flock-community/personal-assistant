use super::super::wirespec::*;
use super::super::endpoint::undo_mail_run_row;
use super::super::model::mail_run_report::MailRunReport;
use super::super::model::problem::Problem;

pub struct UndoMailRunRowClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> undo_mail_run_row::UndoMailRunRow::Call for UndoMailRunRowClient<'a, S, T> {
    async fn undo_mail_run_row(&self, id: String) -> Result<undo_mail_run_row::Response, WirespecError> {
        let request = undo_mail_run_row::Request::new(id);
        let raw_request = undo_mail_run_row::UndoMailRunRow::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        undo_mail_run_row::UndoMailRunRow::from_raw_response(self.serialization, raw_response)
    }
}
