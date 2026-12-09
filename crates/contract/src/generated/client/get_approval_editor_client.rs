use super::super::wirespec::*;
use super::super::endpoint::get_approval_editor;
use super::super::model::approval_id::ApprovalId;
use super::super::model::approval_editor::ApprovalEditor;
use super::super::model::problem::Problem;

pub struct GetApprovalEditorClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization, T: Transportation> get_approval_editor::GetApprovalEditor::Call for GetApprovalEditorClient<'a, S, T> {
    async fn get_approval_editor(&self, id: ApprovalId) -> Result<get_approval_editor::Response, WirespecError> {
        let request = get_approval_editor::Request::new(id);
        let raw_request = get_approval_editor::GetApprovalEditor::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_approval_editor::GetApprovalEditor::from_raw_response(self.serialization, raw_response)
    }
}
