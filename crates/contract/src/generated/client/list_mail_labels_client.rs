use super::super::wirespec::*;
use super::super::endpoint::list_mail_labels;
use super::super::model::mail_labels::MailLabels;
use super::super::model::problem::Problem;

pub struct ListMailLabelsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_mail_labels::ListMailLabels::Call for ListMailLabelsClient<'a, S, T> {
    async fn list_mail_labels(&self) -> Result<list_mail_labels::Response, WirespecError> {
        let request = list_mail_labels::Request::new();
        let raw_request = list_mail_labels::ListMailLabels::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_mail_labels::ListMailLabels::from_raw_response(self.serialization, raw_response)
    }
}
