use super::super::wirespec::*;
use super::super::endpoint::revoke_standing_approval;
use super::super::model::approval_id::ApprovalId;
use super::super::model::standing_approval::StandingApproval;
use super::super::model::problem::Problem;

pub struct RevokeStandingApprovalClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> revoke_standing_approval::RevokeStandingApproval::Call for RevokeStandingApprovalClient<'a, S, T> {
    async fn revoke_standing_approval(&self, id: ApprovalId) -> Result<revoke_standing_approval::Response, WirespecError> {
        let request = revoke_standing_approval::Request::new(id);
        let raw_request = revoke_standing_approval::RevokeStandingApproval::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        revoke_standing_approval::RevokeStandingApproval::from_raw_response(self.serialization, raw_response)
    }
}
