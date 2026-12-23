use super::super::wirespec::*;
use super::super::endpoint::delete_event;
use super::super::model::calendar_event::CalendarEvent;
use super::super::model::problem::Problem;

pub struct DeleteEventClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> delete_event::DeleteEvent::Call for DeleteEventClient<'a, S, T> {
    async fn delete_event(&self, id: String) -> Result<delete_event::Response, WirespecError> {
        let request = delete_event::Request::new(id);
        let raw_request = delete_event::DeleteEvent::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        delete_event::DeleteEvent::from_raw_response(self.serialization, raw_response)
    }
}
