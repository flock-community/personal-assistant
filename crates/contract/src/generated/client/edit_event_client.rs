use super::super::wirespec::*;
use super::super::endpoint::edit_event;
use super::super::model::event_draft::EventDraft;
use super::super::model::calendar_event::CalendarEvent;
use super::super::model::problem::Problem;

pub struct EditEventClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> edit_event::EditEvent::Call for EditEventClient<'a, S, T> {
    async fn edit_event(&self, id: String, body: EventDraft) -> Result<edit_event::Response, WirespecError> {
        let request = edit_event::Request::new(id, body);
        let raw_request = edit_event::EditEvent::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        edit_event::EditEvent::from_raw_response(self.serialization, raw_response)
    }
}
