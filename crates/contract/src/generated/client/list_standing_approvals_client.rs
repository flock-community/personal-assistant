use super::super::wirespec::*;
use super::super::endpoint::list_standing_approvals;
use super::super::model::standing_approval::StandingApproval;

pub struct ListStandingApprovalsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_standing_approvals::ListStandingApprovals::Call for ListStandingApprovalsClient<'a, S, T> {
    async fn list_standing_approvals(&self) -> Result<list_standing_approvals::Response, WirespecError> {
        let request = list_standing_approvals::Request::new();
        let raw_request = list_standing_approvals::ListStandingApprovals::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_standing_approvals::ListStandingApprovals::from_raw_response(self.serialization, raw_response)
    }
}
