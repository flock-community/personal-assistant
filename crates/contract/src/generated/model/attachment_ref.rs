use super::super::wirespec::*;
use regex;
use super::attachment_id::AttachmentId;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct AttachmentRef {
    #[serde(rename = "attachmentId")]
    pub attachment_id: AttachmentId,
}
impl AttachmentRef {
    pub fn validate(&self) -> Vec<String> {
        return if !self.attachment_id.validate() { vec![String::from("attachmentId")] } else { Vec::<String>::new() };
    }
}
