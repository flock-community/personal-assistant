use super::super::wirespec::*;
use super::super::endpoint::save_harness;
use super::super::model::harness_settings::HarnessSettings;
use super::super::model::harness_view::HarnessView;
use super::super::model::problem::Problem;

pub struct SaveHarnessClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> save_harness::SaveHarness::Call for SaveHarnessClient<'a, S, T> {
    async fn save_harness(&self, body: HarnessSettings) -> Result<save_harness::Response, WirespecError> {
        let request = save_harness::Request::new(body);
        let raw_request = save_harness::SaveHarness::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        save_harness::SaveHarness::from_raw_response(self.serialization, raw_response)
    }
}
