use super::super::wirespec::*;
use super::super::endpoint::undo_inform_mail_run_row;
use super::super::model::mail_act_answer::MailActAnswer;
use super::super::model::mail_act_outcome::MailActOutcome;
use super::super::model::problem::Problem;

pub struct UndoInformMailRunRowClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> undo_inform_mail_run_row::UndoInformMailRunRow::Call for UndoInformMailRunRowClient<'a, S, T> {
    async fn undo_inform_mail_run_row(&self, id: String, body: MailActAnswer) -> Result<undo_inform_mail_run_row::Response, WirespecError> {
        let request = undo_inform_mail_run_row::Request::new(id, body);
        let raw_request = undo_inform_mail_run_row::UndoInformMailRunRow::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        undo_inform_mail_run_row::UndoInformMailRunRow::from_raw_response(self.serialization, raw_response)
    }
}
