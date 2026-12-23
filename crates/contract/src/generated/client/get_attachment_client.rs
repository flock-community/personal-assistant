use super::super::wirespec::*;
use super::super::endpoint::get_attachment;
use super::super::model::attachment_id::AttachmentId;
use super::super::model::problem::Problem;

pub struct GetAttachmentClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> get_attachment::GetAttachment::Call for GetAttachmentClient<'a, S, T> {
    async fn get_attachment(&self, id: AttachmentId, range: Option<String>) -> Result<get_attachment::Response, WirespecError> {
        let request = get_attachment::Request::new(id, range);
        let raw_request = get_attachment::GetAttachment::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        get_attachment::GetAttachment::from_raw_response(self.serialization, raw_response)
    }
}
