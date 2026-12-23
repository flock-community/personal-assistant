use super::super::wirespec::*;
use super::super::endpoint::get_harness;
use super::super::model::harness_view::HarnessView;

pub struct GetHarnessClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_harness::GetHarness::Call for GetHarnessClient<'a, S, T> {
    async fn get_harness(&self) -> Result<get_harness::Response, WirespecError> {
        let request = get_harness::Request::new();
        let raw_request = get_harness::GetHarness::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_harness::GetHarness::from_raw_response(self.serialization, raw_response)
    }
}
