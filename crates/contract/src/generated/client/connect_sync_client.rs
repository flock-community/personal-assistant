use super::super::wirespec::*;
use super::super::endpoint::connect_sync;
use super::super::model::sync_view::SyncView;
use super::super::model::problem::Problem;

pub struct ConnectSyncClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> connect_sync::ConnectSync::Call for ConnectSyncClient<'a, S, T> {
    async fn connect_sync(&self, extension: String) -> Result<connect_sync::Response, WirespecError> {
        let request = connect_sync::Request::new(extension);
        let raw_request = connect_sync::ConnectSync::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        connect_sync::ConnectSync::from_raw_response(self.serialization, raw_response)
    }
}
