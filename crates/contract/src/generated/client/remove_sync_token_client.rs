use super::super::wirespec::*;
use super::super::endpoint::remove_sync_token;
use super::super::model::sync_view::SyncView;
use super::super::model::problem::Problem;

pub struct RemoveSyncTokenClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> remove_sync_token::RemoveSyncToken::Call for RemoveSyncTokenClient<'a, S, T> {
    async fn remove_sync_token(&self, extension: String) -> Result<remove_sync_token::Response, WirespecError> {
        let request = remove_sync_token::Request::new(extension);
        let raw_request = remove_sync_token::RemoveSyncToken::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        remove_sync_token::RemoveSyncToken::from_raw_response(self.serialization, raw_response)
    }
}
