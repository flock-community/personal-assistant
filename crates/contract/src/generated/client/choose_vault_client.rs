use super::super::wirespec::*;
use super::super::endpoint::choose_vault;
use super::super::model::vault_choice::VaultChoice;
use super::super::model::vault_setting::VaultSetting;
use super::super::model::problem::Problem;

pub struct ChooseVaultClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> choose_vault::ChooseVault::Call for ChooseVaultClient<'a, S, T> {
    async fn choose_vault(&self, body: VaultChoice) -> Result<choose_vault::Response, WirespecError> {
        let request = choose_vault::Request::new(body);
        let raw_request = choose_vault::ChooseVault::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        choose_vault::ChooseVault::from_raw_response(self.serialization, raw_response)
    }
}
