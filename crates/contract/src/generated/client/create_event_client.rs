use super::super::wirespec::*;
use super::super::endpoint::create_event;
use super::super::model::event_draft::EventDraft;
use super::super::model::calendar_event::CalendarEvent;
use super::super::model::problem::Problem;

pub struct CreateEventClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> create_event::CreateEvent::Call for CreateEventClient<'a, S, T> {
    async fn create_event(&self, body: EventDraft) -> Result<create_event::Response, WirespecError> {
        let request = create_event::Request::new(body);
        let raw_request = create_event::CreateEvent::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        create_event::CreateEvent::from_raw_response(self.serialization, raw_response)
    }
}
