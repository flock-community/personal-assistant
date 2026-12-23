use super::super::wirespec::*;
use super::super::endpoint::save_mail_draft;
use super::super::model::mail_draft_body::MailDraftBody;
use super::super::model::mail_draft::MailDraft;
use super::super::model::problem::Problem;

pub struct SaveMailDraftClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> save_mail_draft::SaveMailDraft::Call for SaveMailDraftClient<'a, S, T> {
    async fn save_mail_draft(&self, id: String, body: MailDraftBody) -> Result<save_mail_draft::Response, WirespecError> {
        let request = save_mail_draft::Request::new(id, body);
        let raw_request = save_mail_draft::SaveMailDraft::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        save_mail_draft::SaveMailDraft::from_raw_response(self.serialization, raw_response)
    }
}
