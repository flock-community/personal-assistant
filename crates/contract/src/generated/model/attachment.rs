use super::super::wirespec::*;
use regex;
use super::attachment_id::AttachmentId;
use super::attachment_kind::AttachmentKind;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Attachment {
    #[serde(rename = "attachmentId")]
    pub attachment_id: AttachmentId,
    #[serde(rename = "name")]
    pub name: String,
    #[serde(rename = "mediaType")]
    pub media_type: String,
    #[serde(rename = "size")]
    pub size: i64,
    #[serde(rename = "kind")]
    pub kind: AttachmentKind,
}
impl Attachment {
    pub fn validate(&self) -> Vec<String> {
        return if !self.attachment_id.validate() { vec![String::from("attachmentId")] } else { Vec::<String>::new() };
    }
}
