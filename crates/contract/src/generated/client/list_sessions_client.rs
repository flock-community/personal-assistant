use super::super::wirespec::*;
use super::super::endpoint::list_sessions;
use super::super::model::session_summary::SessionSummary;

pub struct ListSessionsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_sessions::ListSessions::Call for ListSessionsClient<'a, S, T> {
    async fn list_sessions(&self) -> Result<list_sessions::Response, WirespecError> {
        let request = list_sessions::Request::new();
        let raw_request = list_sessions::ListSessions::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_sessions::ListSessions::from_raw_response(self.serialization, raw_response)
    }
}
