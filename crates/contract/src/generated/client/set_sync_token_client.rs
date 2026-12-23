use super::super::wirespec::*;
use super::super::endpoint::set_sync_token;
use super::super::model::sync_token::SyncToken;
use super::super::model::sync_view::SyncView;
use super::super::model::problem::Problem;

pub struct SetSyncTokenClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> set_sync_token::SetSyncToken::Call for SetSyncTokenClient<'a, S, T> {
    async fn set_sync_token(&self, extension: String, body: SyncToken) -> Result<set_sync_token::Response, WirespecError> {
        let request = set_sync_token::Request::new(extension, body);
        let raw_request = set_sync_token::SetSyncToken::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        set_sync_token::SetSyncToken::from_raw_response(self.serialization, raw_response)
    }
}
