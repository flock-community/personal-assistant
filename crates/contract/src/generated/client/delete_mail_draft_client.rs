use super::super::wirespec::*;
use super::super::endpoint::delete_mail_draft;

pub struct DeleteMailDraftClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> delete_mail_draft::DeleteMailDraft::Call for DeleteMailDraftClient<'a, S, T> {
    async fn delete_mail_draft(&self, id: String) -> Result<delete_mail_draft::Response, WirespecError> {
        let request = delete_mail_draft::Request::new(id);
        let raw_request = delete_mail_draft::DeleteMailDraft::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        delete_mail_draft::DeleteMailDraft::from_raw_response(self.serialization, raw_response)
    }
}
