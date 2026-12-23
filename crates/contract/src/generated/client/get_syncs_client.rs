use super::super::wirespec::*;
use super::super::endpoint::get_syncs;
use super::super::model::sync_view::SyncView;

pub struct GetSyncsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_syncs::GetSyncs::Call for GetSyncsClient<'a, S, T> {
    async fn get_syncs(&self) -> Result<get_syncs::Response, WirespecError> {
        let request = get_syncs::Request::new();
        let raw_request = get_syncs::GetSyncs::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_syncs::GetSyncs::from_raw_response(self.serialization, raw_response)
    }
}
