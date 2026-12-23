use super::super::wirespec::*;
use super::super::endpoint::add_ics_calendar;
use super::super::model::ics_calendar_draft::IcsCalendarDraft;
use super::super::model::ics_calendar::IcsCalendar;
use super::super::model::problem::Problem;

pub struct AddIcsCalendarClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> add_ics_calendar::AddIcsCalendar::Call for AddIcsCalendarClient<'a, S, T> {
    async fn add_ics_calendar(&self, body: IcsCalendarDraft) -> Result<add_ics_calendar::Response, WirespecError> {
        let request = add_ics_calendar::Request::new(body);
        let raw_request = add_ics_calendar::AddIcsCalendar::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        add_ics_calendar::AddIcsCalendar::from_raw_response(self.serialization, raw_response)
    }
}
