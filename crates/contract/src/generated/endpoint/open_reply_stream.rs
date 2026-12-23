use super::super::wirespec::*;
use regex;
use super::super::model::session_id::SessionId;
use super::super::model::problem::Problem;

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
            method: Method::GET,
            queries: Queries {},
            headers: RequestHeaders {},
            body: ()
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    Response101(Response101),
    Response404(Response404),
}
impl From<Response101> for Response { fn from(value: Response101) -> Self { Response::Response101(value) } }
impl From<Response404> for Response { fn from(value: Response404) -> Self { Response::Response404(value) } }
#[derive(Debug, Clone, PartialEq)]
pub enum Response1XX {
    Response101(Response101),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response4XX {
    Response404(Response404),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseUnit {
    Response101(Response101),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseProblem {
    Response404(Response404),
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response101Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response101 {
    pub status: i32,
    pub headers: Response101Headers,
    pub body: (),
}
impl Response101 {
    pub fn new() -> Self {
        Response101 {
            status: 101_i32,
            headers: Response101Headers {},
            body: ()
        }
    }
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response404Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response404 {
    pub status: i32,
    pub headers: Response404Headers,
    pub body: Problem,
}
impl Response404 {
    pub fn new(body: Problem) -> Self {
        Response404 {
            status: 404_i32,
            headers: Response404Headers {},
            body: body
        }
    }
}
pub mod OpenReplyStream {
    use super::*;
    pub trait Handler {
        fn open_reply_stream(&self, request: Request) -> impl std::future::Future<Output = Response> + Send;
    }
    pub trait Call {
        fn open_reply_stream(&self, id: SessionId) -> impl std::future::Future<Output = std::result::Result<Response, WirespecError>> + Send;
    }
    pub fn to_raw_request(serialization: &impl Serializer, request: Request) -> RawRequest {
        return RawRequest { method: format!("{:?}", request.method), path: vec![String::from("sessions"), encode_path_segment(serialization.serialize_path(&request.path.id, std::any::TypeId::of::<SessionId>())), String::from("stream")], queries: std::collections::HashMap::<String, Vec<String>>::new(), headers: std::collections::HashMap::<String, Vec<String>>::new(), body: None };
    }
    pub fn from_raw_request(serialization: &impl Deserializer, request: RawRequest) -> std::result::Result<Request, WirespecError> {
        return Ok(Request::new(serialization.deserialize_path(&decode_path_segment(request.path.get(1).ok_or(WirespecError::MissingPathSegment(1))?)?, std::any::TypeId::of::<SessionId>())?));
    }
    pub fn to_raw_response(serialization: &impl Serializer, response: Response) -> RawResponse {
        match response {
            Response::Response101(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: None };
            }
            Response::Response404(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
        }
    }
    pub fn from_raw_response(serialization: &impl Deserializer, response: RawResponse) -> std::result::Result<Response, WirespecError> {
        match response.status_code {
            101_i32 => {
                return Ok(Response::Response101(Response101::new()));
            }
            404_i32 => {
                return Ok(Response::Response404(Response404::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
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
        fn path_template(&self) -> &'static str { "/sessions/{id}/stream" }
        fn method(&self) -> Method { Method::GET }
    }
}
