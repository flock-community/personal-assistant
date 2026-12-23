use super::super::wirespec::*;
use super::super::endpoint::forget_vault;
use super::super::model::vault_setting::VaultSetting;

pub struct ForgetVaultClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> forget_vault::ForgetVault::Call for ForgetVaultClient<'a, S, T> {
    async fn forget_vault(&self) -> Result<forget_vault::Response, WirespecError> {
        let request = forget_vault::Request::new();
        let raw_request = forget_vault::ForgetVault::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        forget_vault::ForgetVault::from_raw_response(self.serialization, raw_response)
    }
}
