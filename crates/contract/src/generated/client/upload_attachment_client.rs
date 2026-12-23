use super::super::wirespec::*;
use super::super::endpoint::upload_attachment;
use super::super::model::attachment_id::AttachmentId;
use super::super::model::attachment::Attachment;
use super::super::model::problem::Problem;

pub struct UploadAttachmentClient<'a, S: Serialization, T: Transportation> {
    pub serialization: &'a S,
    pub transportation: &'a T,
}
impl<'a, S: Serialization + Sync, T: Transportation + Sync> upload_attachment::UploadAttachment::Call for UploadAttachmentClient<'a, S, T> {
    async fn upload_attachment(&self, id: AttachmentId, attachment_name: String, content_type: Option<String>, body: Vec<u8>) -> Result<upload_attachment::Response, WirespecError> {
        let request = upload_attachment::Request::new(id, attachment_name, content_type, body);
        let raw_request = upload_attachment::UploadAttachment::to_raw_request(self.serialization, request);
        let raw_response = self.transportation.transport(&raw_request).await?;
        upload_attachment::UploadAttachment::from_raw_response(self.serialization, raw_response)
    }
}
