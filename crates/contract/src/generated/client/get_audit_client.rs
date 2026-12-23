use super::super::wirespec::*;
use super::super::endpoint::get_audit;
use super::super::model::audit_export::AuditExport;

pub struct GetAuditClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_audit::GetAudit::Call for GetAuditClient<'a, S, T> {
    async fn get_audit(&self) -> Result<get_audit::Response, WirespecError> {
        let request = get_audit::Request::new();
        let raw_request = get_audit::GetAudit::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_audit::GetAudit::from_raw_response(self.serialization, raw_response)
    }
}
