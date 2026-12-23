use super::super::wirespec::*;
use super::super::endpoint::edit_calendar;
use super::super::model::calendar_draft::CalendarDraft;
use super::super::model::calendar_info::CalendarInfo;
use super::super::model::problem::Problem;

pub struct EditCalendarClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> edit_calendar::EditCalendar::Call for EditCalendarClient<'a, S, T> {
    async fn edit_calendar(&self, id: String, body: CalendarDraft) -> Result<edit_calendar::Response, WirespecError> {
        let request = edit_calendar::Request::new(id, body);
        let raw_request = edit_calendar::EditCalendar::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        edit_calendar::EditCalendar::from_raw_response(self.serialization, raw_response)
    }
}
