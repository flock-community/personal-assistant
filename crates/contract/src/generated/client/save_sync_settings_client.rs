use super::super::wirespec::*;
use super::super::endpoint::save_sync_settings;
use super::super::model::sync_settings::SyncSettings;
use super::super::model::sync_view::SyncView;
use super::super::model::problem::Problem;

pub struct SaveSyncSettingsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> save_sync_settings::SaveSyncSettings::Call for SaveSyncSettingsClient<'a, S, T> {
    async fn save_sync_settings(&self, extension: String, body: SyncSettings) -> Result<save_sync_settings::Response, WirespecError> {
        let request = save_sync_settings::Request::new(extension, body);
        let raw_request = save_sync_settings::SaveSyncSettings::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        save_sync_settings::SaveSyncSettings::from_raw_response(self.serialization, raw_response)
    }
}
