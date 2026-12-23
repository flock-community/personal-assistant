use super::super::wirespec::*;
use super::super::endpoint::revise_mail_draft;
use super::super::model::draft_revision_request::DraftRevisionRequest;
use super::super::model::draft_revision::DraftRevision;
use super::super::model::problem::Problem;

pub struct ReviseMailDraftClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> revise_mail_draft::ReviseMailDraft::Call for ReviseMailDraftClient<'a, S, T> {
    async fn revise_mail_draft(&self, id: String, body: DraftRevisionRequest) -> Result<revise_mail_draft::Response, WirespecError> {
        let request = revise_mail_draft::Request::new(id, body);
        let raw_request = revise_mail_draft::ReviseMailDraft::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        revise_mail_draft::ReviseMailDraft::from_raw_response(self.serialization, raw_response)
    }
}
