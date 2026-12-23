use super::super::wirespec::*;
use super::super::endpoint::create_calendar;
use super::super::model::calendar_draft::CalendarDraft;
use super::super::model::calendar_info::CalendarInfo;
use super::super::model::problem::Problem;

pub struct CreateCalendarClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> create_calendar::CreateCalendar::Call for CreateCalendarClient<'a, S, T> {
    async fn create_calendar(&self, body: CalendarDraft) -> Result<create_calendar::Response, WirespecError> {
        let request = create_calendar::Request::new(body);
        let raw_request = create_calendar::CreateCalendar::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        create_calendar::CreateCalendar::from_raw_response(self.serialization, raw_response)
    }
}
