use super::super::wirespec::*;
use super::super::endpoint::erase_blocked_calls;
use super::super::model::erased_count::ErasedCount;

pub struct EraseBlockedCallsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> erase_blocked_calls::EraseBlockedCalls::Call for EraseBlockedCallsClient<'a, S, T> {
    async fn erase_blocked_calls(&self) -> Result<erase_blocked_calls::Response, WirespecError> {
        let request = erase_blocked_calls::Request::new();
        let raw_request = erase_blocked_calls::EraseBlockedCalls::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        erase_blocked_calls::EraseBlockedCalls::from_raw_response(self.serialization, raw_response)
    }
}
