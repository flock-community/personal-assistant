use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use wirespec_serde::{ContentSerialization, Format, OctetStream};

use crate::wirespec::WirespecError;

/// The JSON of this contract. It is the `OctetStream` format of `wirespec-serde`, JSON with a `Bytes` body as the bytes
/// they are, but for two things the clients would notice (wirespec#803):
///
/// - An absent `T?` is left out, not written as `null`, as the TypeScript client writes it (issue 2).
/// - A body that is not the JSON of its type fails with only the path of the value that refused it, such as
///   `messages[0].authoredAt`, or `.` for the body as a whole: the backend answers that path as the field of its
///   invalid-fields Problem. The library's error has the path and the reason in one text.
#[derive(Debug, Clone, Copy, Default)]
pub struct Wire;

/// [`Wire`] with its content type, which it gives to a message whose contract declares no `Content-Type`.
pub const JSON: ContentSerialization<'static, Wire> =
    ContentSerialization { content_type: "application/json", serialization: &Wire };

impl Wire {
    /// The JSON of a contract value, without its `null` members. Wirespec has no null apart from an absent `T?`, so
    /// nothing is lost. Array items stay: the contract has no `T?` as an item of an array or a value of a dict.
    pub fn value<T: Serialize + ?Sized>(t: &T) -> Value {
        let mut json = serde_json::to_value(t).expect("a generated type serializes");
        drop_null_members(&mut json);
        json
    }

    /// [`Wire::value`] as text, such as a frame of a channel.
    pub fn text<T: Serialize + ?Sized>(t: &T) -> String {
        Self::value(t).to_string()
    }
}

fn drop_null_members(json: &mut Value) {
    match json {
        Value::Object(members) => {
            members.retain(|_, member| !member.is_null());
            members.values_mut().for_each(drop_null_members);
        }
        Value::Array(items) => items.iter_mut().for_each(drop_null_members),
        _ => {}
    }
}

impl Format for Wire {
    fn write<T: Serialize>(&self, body: &T) -> Vec<u8> {
        Self::text(body).into_bytes()
    }

    fn read<T: DeserializeOwned>(&self, raw: &[u8]) -> Result<T, WirespecError> {
        let mut json = serde_json::Deserializer::from_slice(raw);
        let value = serde_path_to_error::deserialize(&mut json)
            .map_err(|error| WirespecError::Deserialization(error.path().to_string()))?;
        json.end()
            .map_err(|error| WirespecError::Deserialization(format!("invalid JSON syntax: {error}")))?;
        Ok(value)
    }

    fn write_bytes(&self, bytes: &[u8]) -> Vec<u8> {
        OctetStream.write_bytes(bytes)
    }

    fn read_bytes(&self, raw: &[u8]) -> Result<Vec<u8>, WirespecError> {
        OctetStream.read_bytes(raw)
    }
}

#[cfg(test)]
mod tests {
    use std::any::TypeId;

    use serde_json::json;

    use super::*;
    use crate::wirespec::{BodyDeserializer, BodySerializer};

    #[test]
    fn null_members_are_left_out_at_every_depth_and_array_items_stay() {
        let written = json!({
            "kept": 1,
            "gone": null,
            "nested": { "deeper": { "gone": null, "kept": "x" }, "gone": null },
            "items": [null, { "gone": null, "kept": true }, [null]],
        });

        assert_eq!(
            Wire::value(&written),
            json!({
                "kept": 1,
                "nested": { "deeper": { "kept": "x" } },
                "items": [null, { "kept": true }, [null]],
            })
        );
    }

    #[test]
    fn a_body_leaves_an_absent_optional_out_and_bytes_pass_as_they_are() {
        let problem = crate::model::problem::Problem { code: "x".into(), description: None };

        assert_eq!(Wire.serialize_body(&problem, TypeId::of::<()>()), br#"{"code":"x"}"#);
        assert_eq!(Wire.serialize_body(&vec![0u8, 1], TypeId::of::<()>()), vec![0, 1]);
    }

    #[test]
    fn a_body_that_is_not_its_type_fails_with_the_path_of_the_value() {
        let read: Result<crate::model::problem::Problem, _> =
            Wire.deserialize_body(br#"{"code":"x","description":7}"#, TypeId::of::<()>());

        assert_eq!(read, Err(WirespecError::Deserialization("description".into())));
    }

    #[test]
    fn a_bytes_body_reads_back_as_the_same_bytes() {
        let read: Vec<u8> = Wire.deserialize_body(b"\x89PNG", TypeId::of::<Vec<u8>>()).unwrap();

        assert_eq!(read, b"\x89PNG");
    }
}
