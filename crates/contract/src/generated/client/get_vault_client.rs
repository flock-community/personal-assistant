use super::super::wirespec::*;
use super::super::endpoint::get_vault;
use super::super::model::vault_setting::VaultSetting;

pub struct GetVaultClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_vault::GetVault::Call for GetVaultClient<'a, S, T> {
    async fn get_vault(&self) -> Result<get_vault::Response, WirespecError> {
        let request = get_vault::Request::new();
        let raw_request = get_vault::GetVault::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_vault::GetVault::from_raw_response(self.serialization, raw_response)
    }
}
