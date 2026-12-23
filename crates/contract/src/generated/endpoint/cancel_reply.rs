use super::super::wirespec::*;
use regex;
use super::super::model::session_id::SessionId;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path {
    pub id: SessionId,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Queries;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RequestHeaders;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Request {
    pub path: Path,
    pub method: Method,
    pub queries: Queries,
    pub headers: RequestHeaders,
    pub body: (),
}
impl Request {
    pub fn new(id: SessionId) -> Self {
        Request {
            path: Path { id: id },
            method: Method::POST,
            queries: Queries {},
            headers: RequestHeaders {},
            body: ()
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    Response204(Response204),
}
impl From<Response204> for Response { fn from(value: Response204) -> Self { Response::Response204(value) } }
#[derive(Debug, Clone, PartialEq)]
pub enum Response2XX {
    Response204(Response204),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseUnit {
    Response204(Response204),
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response204Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response204 {
    pub status: i32,
    pub headers: Response204Headers,
    pub body: (),
}
impl Response204 {
    pub fn new() -> Self {
        Response204 {
            status: 204_i32,
            headers: Response204Headers {},
            body: ()
        }
    }
}
pub mod CancelReply {
    use super::*;
    pub trait Handler {
        fn cancel_reply(&self, request: Request) -> impl std::future::Future<Output = Response> + Send;
    }
    pub trait Call {
        fn cancel_reply(&self, id: SessionId) -> impl std::future::Future<Output = std::result::Result<Response, WirespecError>> + Send;
    }
    pub fn to_raw_request(serialization: &impl Serializer, request: Request) -> RawRequest {
        return RawRequest { method: format!("{:?}", request.method), path: vec![String::from("sessions"), encode_path_segment(serialization.serialize_path(&request.path.id, std::any::TypeId::of::<SessionId>())), String::from("cancel")], queries: std::collections::HashMap::<String, Vec<String>>::new(), headers: std::collections::HashMap::<String, Vec<String>>::new(), body: None };
    }
    pub fn from_raw_request(serialization: &impl Deserializer, request: RawRequest) -> std::result::Result<Request, WirespecError> {
        return Ok(Request::new(serialization.deserialize_path(&decode_path_segment(request.path.get(1).ok_or(WirespecError::MissingPathSegment(1))?)?, std::any::TypeId::of::<SessionId>())?));
    }
    pub fn to_raw_response(serialization: &impl Serializer, response: Response) -> RawResponse {
        match response {
            Response::Response204(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: None };
            }
        }
    }
    pub fn from_raw_response(serialization: &impl Deserializer, response: RawResponse) -> std::result::Result<Response, WirespecError> {
        match response.status_code {
            204_i32 => {
                return Ok(Response::Response204(Response204::new()));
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
        fn path_template(&self) -> &'static str { "/sessions/{id}/cancel" }
        fn method(&self) -> Method { Method::POST }
    }
}
