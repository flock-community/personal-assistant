use super::super::wirespec::*;
use super::super::endpoint::delete_calendar;
use super::super::model::calendar_info::CalendarInfo;
use super::super::model::problem::Problem;

pub struct DeleteCalendarClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> delete_calendar::DeleteCalendar::Call for DeleteCalendarClient<'a, S, T> {
    async fn delete_calendar(&self, id: String) -> Result<delete_calendar::Response, WirespecError> {
        let request = delete_calendar::Request::new(id);
        let raw_request = delete_calendar::DeleteCalendar::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        delete_calendar::DeleteCalendar::from_raw_response(self.serialization, raw_response)
    }
}
