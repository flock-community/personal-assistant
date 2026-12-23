use super::super::wirespec::*;
use regex;
use super::super::model::message_id::MessageId;
use super::super::model::instant::Instant;
use super::super::model::voice_note_receipt::VoiceNoteReceipt;
use super::super::model::problem::Problem;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Queries;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RequestHeaders {
    pub voice_note_id: MessageId,
    pub voice_note_authored_at: Instant,
    pub content_type: Option<String>,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Request {
    pub path: Path,
    pub method: Method,
    pub queries: Queries,
    pub headers: RequestHeaders,
    pub body: Vec<u8>,
}
impl Request {
    pub fn new(voice_note_id: MessageId, voice_note_authored_at: Instant, content_type: Option<String>, body: Vec<u8>) -> Self {
        Request {
            path: Path {},
            method: Method::POST,
            queries: Queries {},
            headers: RequestHeaders { voice_note_id: voice_note_id, voice_note_authored_at: voice_note_authored_at, content_type: content_type },
            body: body
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    Response200(Response200),
    Response400(Response400),
    Response413(Response413),
    Response422(Response422),
    Response503(Response503),
}
impl From<Response200> for Response { fn from(value: Response200) -> Self { Response::Response200(value) } }
impl From<Response400> for Response { fn from(value: Response400) -> Self { Response::Response400(value) } }
impl From<Response413> for Response { fn from(value: Response413) -> Self { Response::Response413(value) } }
impl From<Response422> for Response { fn from(value: Response422) -> Self { Response::Response422(value) } }
impl From<Response503> for Response { fn from(value: Response503) -> Self { Response::Response503(value) } }
#[derive(Debug, Clone, PartialEq)]
pub enum Response2XX {
    Response200(Response200),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response4XX {
    Response400(Response400),
    Response413(Response413),
    Response422(Response422),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response5XX {
    Response503(Response503),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseVoiceNoteReceipt {
    Response200(Response200),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseProblem {
    Response400(Response400),
    Response413(Response413),
    Response422(Response422),
    Response503(Response503),
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200 {
    pub status: i32,
    pub headers: Response200Headers,
    pub body: VoiceNoteReceipt,
}
impl Response200 {
    pub fn new(body: VoiceNoteReceipt) -> Self {
        Response200 {
            status: 200_i32,
            headers: Response200Headers {},
            body: body
        }
    }
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response400Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response400 {
    pub status: i32,
    pub headers: Response400Headers,
    pub body: Problem,
}
impl Response400 {
    pub fn new(body: Problem) -> Self {
        Response400 {
            status: 400_i32,
            headers: Response400Headers {},
            body: body
        }
    }
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response413Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response413 {
    pub status: i32,
    pub headers: Response413Headers,
    pub body: Problem,
}
impl Response413 {
    pub fn new(body: Problem) -> Self {
        Response413 {
            status: 413_i32,
            headers: Response413Headers {},
            body: body
        }
    }
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response422Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response422 {
    pub status: i32,
    pub headers: Response422Headers,
    pub body: Problem,
}
impl Response422 {
    pub fn new(body: Problem) -> Self {
        Response422 {
            status: 422_i32,
            headers: Response422Headers {},
            body: body
        }
    }
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response503Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response503 {
    pub status: i32,
    pub headers: Response503Headers,
    pub body: Problem,
}
impl Response503 {
    pub fn new(body: Problem) -> Self {
        Response503 {
            status: 503_i32,
            headers: Response503Headers {},
            body: body
        }
    }
}
pub mod PostVoiceNote {
    use super::*;
    pub trait Handler {
        fn post_voice_note(&self, request: Request) -> impl std::future::Future<Output = Response> + Send;
    }
    pub trait Call {
        fn post_voice_note(&self, voice_note_id: MessageId, voice_note_authored_at: Instant, content_type: Option<String>, body: Vec<u8>) -> impl std::future::Future<Output = std::result::Result<Response, WirespecError>> + Send;
    }
    pub fn to_raw_request(serialization: &impl Serializer, request: Request) -> RawRequest {
        return RawRequest { method: format!("{:?}", request.method), path: vec![String::from("voice-notes")], queries: std::collections::HashMap::<String, Vec<String>>::new(), headers: parameters(std::collections::HashMap::from([(String::from("Voice-Note-Id"), Some(write_param(&request.headers.voice_note_id, serialization))), (String::from("Voice-Note-Authored-At"), Some(write_param(&request.headers.voice_note_authored_at, serialization))), (String::from("Content-Type"), request.headers.content_type.as_ref().map(|it| write_param(it, serialization)))])), body: Some(serialization.serialize_body(&request.body, std::any::TypeId::of::<Vec<u8>>())) };
    }
    pub fn from_raw_request(serialization: &impl Deserializer, request: RawRequest) -> std::result::Result<Request, WirespecError> {
        return Ok(Request::new(present(request.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Voice-Note-Id")).map(|(_, v)| v.clone())).as_ref().map(|it| read_param(it, serialization, String::from("Voice-Note-Id"))).transpose()?.ok_or(WirespecError::MissingParameter(String::from("Voice-Note-Id")))?, present(request.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Voice-Note-Authored-At")).map(|(_, v)| v.clone())).as_ref().map(|it| read_param(it, serialization, String::from("Voice-Note-Authored-At"))).transpose()?.ok_or(WirespecError::MissingParameter(String::from("Voice-Note-Authored-At")))?, present(request.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Content-Type")).map(|(_, v)| v.clone())).as_ref().map(|it| read_param(it, serialization, String::from("Content-Type"))).transpose()?, request.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Vec<u8>>())).transpose()?.ok_or(WirespecError::MissingBody)?));
    }
    pub fn to_raw_response(serialization: &impl Serializer, response: Response) -> RawResponse {
        match response {
            Response::Response200(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<VoiceNoteReceipt>())) };
            }
            Response::Response400(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
            Response::Response413(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
            Response::Response422(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
            Response::Response503(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
        }
    }
    pub fn from_raw_response(serialization: &impl Deserializer, response: RawResponse) -> std::result::Result<Response, WirespecError> {
        match response.status_code {
            200_i32 => {
                return Ok(Response::Response200(Response200::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<VoiceNoteReceipt>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            400_i32 => {
                return Ok(Response::Response400(Response400::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            413_i32 => {
                return Ok(Response::Response413(Response413::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            422_i32 => {
                return Ok(Response::Response422(Response422::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            503_i32 => {
                return Ok(Response::Response503(Response503::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            _ => {
                return Err(WirespecError::UnexpectedStatus(response));
            }
        }
    }
    pub struct Api;
    impl Server for Api {
        type Req = Request;
        type Res = Response;
        fn path_template(&self) -> &'static str { "/voice-notes" }
        fn method(&self) -> Method { Method::POST }
    }
}
