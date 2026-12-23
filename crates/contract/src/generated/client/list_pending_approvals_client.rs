use super::super::wirespec::*;
use super::super::endpoint::list_pending_approvals;
use super::super::model::approval_request::ApprovalRequest;

pub struct ListPendingApprovalsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_pending_approvals::ListPendingApprovals::Call for ListPendingApprovalsClient<'a, S, T> {
    async fn list_pending_approvals(&self) -> Result<list_pending_approvals::Response, WirespecError> {
        let request = list_pending_approvals::Request::new();
        let raw_request = list_pending_approvals::ListPendingApprovals::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_pending_approvals::ListPendingApprovals::from_raw_response(self.serialization, raw_response)
    }
}
