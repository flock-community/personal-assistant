use super::super::wirespec::*;
use super::super::endpoint::disconnect_sync;
use super::super::model::sync_view::SyncView;
use super::super::model::problem::Problem;

pub struct DisconnectSyncClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> disconnect_sync::DisconnectSync::Call for DisconnectSyncClient<'a, S, T> {
    async fn disconnect_sync(&self, extension: String) -> Result<disconnect_sync::Response, WirespecError> {
        let request = disconnect_sync::Request::new(extension);
        let raw_request = disconnect_sync::DisconnectSync::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        disconnect_sync::DisconnectSync::from_raw_response(self.serialization, raw_response)
    }
}
