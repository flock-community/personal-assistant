use super::super::wirespec::*;
use regex;

#[derive(Debug, Clone, Default, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct AttachmentSettings {
    #[serde(rename = "vision")]
    pub vision: Option<bool>,
    #[serde(rename = "video")]
    pub video: Option<bool>,
    #[serde(rename = "maxPerMessage")]
    pub max_per_message: Option<i64>,
    #[serde(rename = "maxFileMb")]
    pub max_file_mb: Option<i64>,
    #[serde(rename = "maxVideoMb")]
    pub max_video_mb: Option<i64>,
    #[serde(rename = "documentTokens")]
    pub document_tokens: Option<i64>,
}
impl AttachmentSettings {
    pub fn validate(&self) -> Vec<String> {
        return Vec::<String>::new();
    }
}
