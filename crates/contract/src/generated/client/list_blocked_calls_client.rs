use super::super::wirespec::*;
use super::super::endpoint::list_blocked_calls;
use super::super::model::blocked_call::BlockedCall;

pub struct ListBlockedCallsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_blocked_calls::ListBlockedCalls::Call for ListBlockedCallsClient<'a, S, T> {
    async fn list_blocked_calls(&self) -> Result<list_blocked_calls::Response, WirespecError> {
        let request = list_blocked_calls::Request::new();
        let raw_request = list_blocked_calls::ListBlockedCalls::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_blocked_calls::ListBlockedCalls::from_raw_response(self.serialization, raw_response)
    }
}
