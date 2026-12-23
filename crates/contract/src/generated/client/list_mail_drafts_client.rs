use super::super::wirespec::*;
use super::super::endpoint::list_mail_drafts;
use super::super::model::mail_list::MailList;

pub struct ListMailDraftsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_mail_drafts::ListMailDrafts::Call for ListMailDraftsClient<'a, S, T> {
    async fn list_mail_drafts(&self, after: Option<String>) -> Result<list_mail_drafts::Response, WirespecError> {
        let request = list_mail_drafts::Request::new(after);
        let raw_request = list_mail_drafts::ListMailDrafts::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_mail_drafts::ListMailDrafts::from_raw_response(self.serialization, raw_response)
    }
}
