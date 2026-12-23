use super::super::wirespec::*;
use super::super::endpoint::reset_harness;
use super::super::model::harness_view::HarnessView;

pub struct ResetHarnessClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> reset_harness::ResetHarness::Call for ResetHarnessClient<'a, S, T> {
    async fn reset_harness(&self) -> Result<reset_harness::Response, WirespecError> {
        let request = reset_harness::Request::new();
        let raw_request = reset_harness::ResetHarness::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        reset_harness::ResetHarness::from_raw_response(self.serialization, raw_response)
    }
}
