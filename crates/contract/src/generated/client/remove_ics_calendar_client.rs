use super::super::wirespec::*;
use super::super::endpoint::remove_ics_calendar;
use super::super::model::ics_calendar::IcsCalendar;
use super::super::model::problem::Problem;

pub struct RemoveIcsCalendarClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> remove_ics_calendar::RemoveIcsCalendar::Call for RemoveIcsCalendarClient<'a, S, T> {
    async fn remove_ics_calendar(&self, id: String) -> Result<remove_ics_calendar::Response, WirespecError> {
        let request = remove_ics_calendar::Request::new(id);
        let raw_request = remove_ics_calendar::RemoveIcsCalendar::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        remove_ics_calendar::RemoveIcsCalendar::from_raw_response(self.serialization, raw_response)
    }
}
