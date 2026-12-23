use super::super::wirespec::*;
use super::super::endpoint::get_calendar;
use super::super::model::calendar::Calendar;
use super::super::model::problem::Problem;

pub struct GetCalendarClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_calendar::GetCalendar::Call for GetCalendarClient<'a, S, T> {
    async fn get_calendar(&self, from: Option<String>, to: Option<String>) -> Result<get_calendar::Response, WirespecError> {
        let request = get_calendar::Request::new(from, to);
        let raw_request = get_calendar::GetCalendar::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_calendar::GetCalendar::from_raw_response(self.serialization, raw_response)
    }
}
