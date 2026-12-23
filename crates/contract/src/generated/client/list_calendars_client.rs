use super::super::wirespec::*;
use super::super::endpoint::list_calendars;
use super::super::model::calendar_info::CalendarInfo;

pub struct ListCalendarsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_calendars::ListCalendars::Call for ListCalendarsClient<'a, S, T> {
    async fn list_calendars(&self) -> Result<list_calendars::Response, WirespecError> {
        let request = list_calendars::Request::new();
        let raw_request = list_calendars::ListCalendars::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_calendars::ListCalendars::from_raw_response(self.serialization, raw_response)
    }
}
