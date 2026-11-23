//! What the endpoint code Wirespec 0.23.12 generates for Rust puts in a raw request and makes of a raw response, through
//! the plainest serialization a caller would write: serde_json for bodies, Display and FromStr for paths
//! (docs/research/wirespec-rust-mismatches-2026-11.md, issues 6, 7 and 11 to 13).

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt::Display;
use std::str::FromStr;

use pa_contract::endpoint::{get_calendar, get_mail, post_voice_note, upload_attachment};
use pa_contract::model::attachment_id::AttachmentId;
use pa_contract::model::{instant::Instant, message_id::MessageId};
use pa_contract::wirespec::*;

struct Json;

impl BodySerializer for Json {
    fn serialize_body<T: serde::Serialize + 'static>(&self, t: &T, _: TypeId) -> Vec<u8> {
        serde_json::to_vec(t).unwrap()
    }
}

impl BodyDeserializer for Json {
    fn deserialize_body<T: serde::de::DeserializeOwned + 'static>(
        &self,
        raw: &[u8],
        _: TypeId,
    ) -> Result<T, WirespecError> {
        serde_json::from_slice(raw).map_err(|e| WirespecError::Deserialization(e.to_string()))
    }
}

impl PathSerializer for Json {
    fn serialize_path<T: Display>(&self, t: &T, _: TypeId) -> String {
        t.to_string()
    }
}

impl PathDeserializer for Json {
    fn deserialize_path<T: FromStr>(&self, raw: &str, _: TypeId) -> Result<T, WirespecError>
    where
        T::Err: std::fmt::Debug,
    {
        raw.parse().map_err(|e| WirespecError::Deserialization(format!("{e:?}")))
    }
}

/// With only `T: 'static`, a String is all this can write without a downcast per type of the contract (issue 7).
impl ParamSerializer for Json {
    fn serialize_param<T: 'static>(&self, value: &T, _: TypeId) -> Vec<String> {
        (value as &dyn Any).downcast_ref::<String>().into_iter().cloned().collect()
    }
}

impl ParamDeserializer for Json {
    fn deserialize_param<T: 'static>(&self, _: &[String], _: TypeId) -> Result<T, WirespecError> {
        Err(WirespecError::Deserialization("no FromStr bound to read with".into()))
    }
}

impl Serializer for Json {}
impl Deserializer for Json {}
impl Serialization for Json {}

/// Issue 6. A status the contract does not list is an error that holds the status and drops the body.
#[test]
fn issue_6_a_status_the_contract_does_not_declare_loses_its_body() {
    let problem = br#"{"code":"forbidden-origin","description":"This origin is not trusted"}"#.to_vec();
    let response = RawResponse { status_code: 403, headers: HashMap::new(), body: Some(problem) };

    let read = get_mail::GetMail::from_raw_response(&Json, response);

    assert_eq!(read, Err(WirespecError::UnexpectedStatus(403)));
}

/// Issue 11. A Bytes body goes through the same `serialize_body` as JSON, told apart only by its TypeId, and the raw
/// request carries no Content-Type for it.
#[test]
fn issue_11_a_bytes_body_is_serialized_as_json_and_goes_out_without_a_content_type() {
    let id = AttachmentId { value: "00000000-0000-4000-8000-000000000000".into() };
    let request = upload_attachment::Request::new(id, "cat.png".into(), b"\x89PNG".to_vec());

    let raw = upload_attachment::UploadAttachment::to_raw_request(&Json, request);

    assert_eq!(raw.body.as_deref(), Some(&b"[137,80,78,71]"[..]));
    assert_eq!(raw.headers.keys().collect::<Vec<_>>(), vec!["Attachment-Name"]);
}

/// Issue 12. A path parameter goes into its segment as the serializer writes it, not percent-encoded.
#[test]
fn issue_12_a_path_segment_is_not_percent_encoded() {
    let raw = get_mail::GetMail::to_raw_request(&Json, get_mail::Request::new("a/b c?d".into()));

    assert_eq!(raw.path, vec!["mail".to_string(), "a/b c?d".to_string()]);
}

/// Issue 13. An absent optional query parameter is a key with an empty list, not left out.
#[test]
fn issue_13_an_absent_query_parameter_is_a_key_with_an_empty_list() {
    let raw = get_calendar::GetCalendar::to_raw_request(&Json, get_calendar::Request::new(None, None));

    assert_eq!(raw.queries.get("from"), Some(&Vec::new()));
    assert_eq!(raw.queries.len(), 2);
}

/// Issue 7. A header of a refined type reaches `serialize_param` with no bound to format it by.
#[test]
fn issue_7_a_header_of_a_refined_type_cannot_be_written_generically() {
    let id = MessageId { value: "00000000-0000-4000-8000-000000000000".into() };
    let at = Instant { value: "2026-09-24T08:00:00Z".into() };

    let raw =
        post_voice_note::PostVoiceNote::to_raw_request(&Json, post_voice_note::Request::new(id, at, vec![1]));

    assert_eq!(raw.headers.get("Voice-Note-Id"), Some(&Vec::new()));
}
