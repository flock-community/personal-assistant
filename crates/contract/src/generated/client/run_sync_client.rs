use super::super::wirespec::*;
use super::super::endpoint::run_sync;
use super::super::model::sync_view::SyncView;
use super::super::model::problem::Problem;

pub struct RunSyncClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> run_sync::RunSync::Call for RunSyncClient<'a, S, T> {
    async fn run_sync(&self, extension: String) -> Result<run_sync::Response, WirespecError> {
        let request = run_sync::Request::new(extension);
        let raw_request = run_sync::RunSync::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        run_sync::RunSync::from_raw_response(self.serialization, raw_response)
    }
}
