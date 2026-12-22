use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt::{self, Debug, Display};
use std::str::FromStr;

use serde::de::{self, DeserializeOwned, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::{Number, Value};

use crate::wirespec::{
    BodyDeserializer, BodySerializer, Deserializer, ParamDeserializer, ParamSerializer, PathDeserializer,
    PathSerializer, Serialization, Serializer, WirespecError,
};

/// The serialization of a message, a variant per content type, resolved from its headers as wirespec#818 does. It is an
/// enum because the serialization traits are not object safe. Paths, headers and query parameters are text in every
/// content type, by `Display` and `FromStr`.
///
/// A `Bytes` body is the bytes as they are in every variant, whatever the headers say: an uploaded `.json` file is
/// `application/json` too. The generated endpoints hand it to the same body serializer (wirespec#803, issue 11), so it is
/// told apart by its type. What the bytes are is the `Content-Type` header the contract declares next to it.
///
/// A body that is not the JSON of its type fails with the path of the value that refused it, such as
/// `messages[0].authoredAt`, or `.` for the body as a whole: the backend answers that path as the field of its
/// invalid-fields Problem.
///
/// An absent `T?` is left out, not written as `null`, as the TypeScript client writes it (wirespec#803, issue 2).
#[derive(Debug, Clone, Copy, Default)]
pub enum Wire {
    #[default]
    Json,
}

impl Wire {
    const ALL: [Wire; 1] = [Wire::Json];

    pub fn content_type(self) -> &'static str {
        match self {
            Wire::Json => "application/json",
        }
    }

    /// Reads a message by its `Content-Type`. The web client sends JSON as `text/plain`, so an unknown type is JSON.
    pub fn by_content_type(headers: &HashMap<String, Vec<String>>) -> Self {
        let named = headers.iter().filter(|(name, _)| name.eq_ignore_ascii_case("content-type"));
        Self::resolve(named.flat_map(|(_, values)| values).map(String::as_str))
    }

    /// The first content type the values of a `Content-Type` or `Accept` header name that has a variant, or else JSON.
    // ponytail: no q-values or ranges, which cannot change the outcome with one variant; a second one needs them.
    pub fn resolve<'a>(values: impl IntoIterator<Item = &'a str>) -> Self {
        values
            .into_iter()
            .flat_map(|value| value.split(','))
            .map(|value| value.split(';').next().unwrap_or_default().trim())
            .find_map(|name| {
                Self::ALL.into_iter().find(|wire| wire.content_type().eq_ignore_ascii_case(name))
            })
            .unwrap_or_default()
    }

    /// The JSON of a contract value, without its `null` members, in the order the type declares them. Wirespec has no
    /// null apart from an absent `T?`, so nothing is lost. Array items stay: the contract has no `T?` as an item of an
    /// array or a value of a dict.
    pub fn json<T: Serialize + ?Sized>(t: &T) -> Vec<u8> {
        let written = serde_json::to_vec(t).expect("a generated type serializes");
        let json: Json = serde_json::from_slice(&written).expect("serde_json reads what it writes");
        serde_json::to_vec(&json).expect("JSON serializes")
    }

    /// [`Wire::json`] as text, such as a frame of a channel.
    pub fn text<T: Serialize + ?Sized>(t: &T) -> String {
        String::from_utf8(Self::json(t)).expect("JSON is UTF-8")
    }

    /// [`Wire::json`] as a `Value`, to read or compare.
    pub fn value<T: Serialize + ?Sized>(t: &T) -> Value {
        serde_json::from_slice(&Self::json(t)).expect("serde_json reads what it writes")
    }
}

/// A JSON value that keeps the order of its members, which `Value` does not without serde_json's `preserve_order`
/// feature, and that leaves out a member that is `null` when it is read.
enum Json {
    Null,
    Bool(bool),
    Number(Number),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Serialize for Json {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Json::Null => serializer.serialize_unit(),
            Json::Bool(b) => serializer.serialize_bool(*b),
            Json::Number(n) => n.serialize(serializer),
            Json::String(text) => serializer.serialize_str(text),
            Json::Array(items) => serializer.collect_seq(items),
            Json::Object(members) => {
                serializer.collect_map(members.iter().map(|(name, member)| (name, member)))
            }
        }
    }
}

impl<'de> Deserialize<'de> for Json {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(JsonVisitor)
    }
}

struct JsonVisitor;

impl<'de> Visitor<'de> for JsonVisitor {
    type Value = Json;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("JSON")
    }

    fn visit_unit<E>(self) -> Result<Json, E> {
        Ok(Json::Null)
    }

    fn visit_bool<E>(self, b: bool) -> Result<Json, E> {
        Ok(Json::Bool(b))
    }

    fn visit_i64<E>(self, n: i64) -> Result<Json, E> {
        Ok(Json::Number(n.into()))
    }

    fn visit_u64<E>(self, n: u64) -> Result<Json, E> {
        Ok(Json::Number(n.into()))
    }

    fn visit_f64<E: de::Error>(self, n: f64) -> Result<Json, E> {
        Number::from_f64(n).map(Json::Number).ok_or_else(|| E::custom("a JSON number is finite"))
    }

    fn visit_str<E>(self, text: &str) -> Result<Json, E> {
        Ok(Json::String(text.to_string()))
    }

    fn visit_string<E>(self, text: String) -> Result<Json, E> {
        Ok(Json::String(text))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Json, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element()? {
            items.push(item);
        }
        Ok(Json::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Json, A::Error> {
        let mut members = Vec::new();
        while let Some((name, member)) = map.next_entry::<String, Json>()? {
            if !matches!(member, Json::Null) {
                members.push((name, member));
            }
        }
        Ok(Json::Object(members))
    }
}

impl BodySerializer for Wire {
    fn serialize_body<T: Serialize + 'static>(&self, t: &T, _: TypeId) -> Vec<u8> {
        match (t as &dyn Any).downcast_ref::<Vec<u8>>() {
            Some(bytes) => bytes.clone(),
            None => match self {
                Wire::Json => Self::json(t),
            },
        }
    }
}

impl BodyDeserializer for Wire {
    fn deserialize_body<T: DeserializeOwned + 'static>(
        &self,
        raw: &[u8],
        _: TypeId,
    ) -> Result<T, WirespecError> {
        if TypeId::of::<T>() == TypeId::of::<Vec<u8>>() {
            let bytes: Box<dyn Any> = Box::new(raw.to_vec());
            return Ok(*bytes.downcast::<T>().expect("T is Vec<u8>"));
        }
        match self {
            Wire::Json => {
                let mut json = serde_json::Deserializer::from_slice(raw);
                let value = serde_path_to_error::deserialize(&mut json)
                    .map_err(|error| WirespecError::Deserialization(error.path().to_string()))?;
                json.end().map_err(|error| {
                    WirespecError::Deserialization(format!("invalid JSON syntax: {error}"))
                })?;
                Ok(value)
            }
        }
    }
}

impl PathSerializer for Wire {
    fn serialize_path<T: Display>(&self, t: &T, _: TypeId) -> String {
        t.to_string()
    }
}

impl PathDeserializer for Wire {
    fn deserialize_path<T: FromStr>(&self, raw: &str, _: TypeId) -> Result<T, WirespecError>
    where
        T::Err: Debug,
    {
        parse(raw)
    }
}

impl ParamSerializer for Wire {
    fn serialize_param<T: Display>(&self, value: &T, _: TypeId) -> String {
        value.to_string()
    }
}

impl ParamDeserializer for Wire {
    fn deserialize_param<T: FromStr>(&self, value: &str, _: TypeId) -> Result<T, WirespecError>
    where
        T::Err: Debug,
    {
        parse(value)
    }
}

fn parse<T: FromStr>(text: &str) -> Result<T, WirespecError>
where
    T::Err: Debug,
{
    text.parse().map_err(|error| WirespecError::Deserialization(format!("{error:?}")))
}

impl Serializer for Wire {}
impl Deserializer for Wire {}
impl Serialization for Wire {}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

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
    fn the_members_keep_their_declared_order_and_numbers_their_value() {
        #[derive(Serialize)]
        struct Inner {
            y: f64,
            b: Option<String>,
            x: i64,
            c: u64,
        }
        #[derive(Serialize)]
        struct Outer {
            z: u8,
            a: Inner,
        }
        let written = Outer { z: 1, a: Inner { y: 0.0, b: None, x: -2, c: u64::MAX } };

        assert_eq!(Wire::text(&written), r#"{"z":1,"a":{"y":0.0,"x":-2,"c":18446744073709551615}}"#);
    }

    #[test]
    fn a_body_leaves_an_absent_optional_out_and_bytes_pass_as_they_are() {
        let problem = crate::model::problem::Problem { code: "x".into(), description: None };

        assert_eq!(Wire::Json.serialize_body(&problem, TypeId::of::<()>()), br#"{"code":"x"}"#);
        assert_eq!(Wire::Json.serialize_body(&vec![0u8, 1], TypeId::of::<()>()), vec![0, 1]);
    }
}
