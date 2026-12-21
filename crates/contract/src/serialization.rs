use std::any::{Any, TypeId};
use std::fmt::{Debug, Display};
use std::str::FromStr;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::wirespec::{
    BodyDeserializer, BodySerializer, Deserializer, ParamDeserializer, ParamSerializer, PathDeserializer,
    PathSerializer, Serialization, Serializer, WirespecError,
};

/// JSON bodies with serde, and paths, headers and query parameters by `Display` and `FromStr`. A `Bytes` body is the
/// bytes as they are: the generated endpoints hand it to the same body serializer as JSON (wirespec#803, issue 11),
/// so it is told apart by its type. What the bytes are is the `Content-Type` header the contract declares next to it.
///
/// A body that is not the JSON of its type fails with the path of the value that refused it, such as
/// `messages[0].authoredAt`, or `.` for the body as a whole: the backend answers that path as the field of its
/// invalid-fields Problem.
#[derive(Debug, Clone, Copy, Default)]
pub struct Wire;

impl BodySerializer for Wire {
    fn serialize_body<T: Serialize + 'static>(&self, t: &T, _: TypeId) -> Vec<u8> {
        match (t as &dyn Any).downcast_ref::<Vec<u8>>() {
            Some(bytes) => bytes.clone(),
            None => serde_json::to_vec(t).expect("a generated type serializes"),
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
        let mut json = serde_json::Deserializer::from_slice(raw);
        let value = serde_path_to_error::deserialize(&mut json)
            .map_err(|error| WirespecError::Deserialization(error.path().to_string()))?;
        json.end()
            .map_err(|error| WirespecError::Deserialization(format!("invalid JSON syntax: {error}")))?;
        Ok(value)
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
