use super::super::wirespec::*;
use super::super::endpoint::list_ics_calendars;
use super::super::model::ics_calendar::IcsCalendar;

pub struct ListIcsCalendarsClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> list_ics_calendars::ListIcsCalendars::Call for ListIcsCalendarsClient<'a, S, T> {
    async fn list_ics_calendars(&self) -> Result<list_ics_calendars::Response, WirespecError> {
        let request = list_ics_calendars::Request::new();
        let raw_request = list_ics_calendars::ListIcsCalendars::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        list_ics_calendars::ListIcsCalendars::from_raw_response(self.serialization, raw_response)
    }
}
