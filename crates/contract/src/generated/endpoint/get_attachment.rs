use super::super::wirespec::*;
use regex;
use super::super::model::attachment_id::AttachmentId;
use super::super::model::problem::Problem;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path {
    pub id: AttachmentId,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Queries;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RequestHeaders {
    pub range: Option<String>,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Request {
    pub path: Path,
    pub method: Method,
    pub queries: Queries,
    pub headers: RequestHeaders,
    pub body: (),
}
impl Request {
    pub fn new(id: AttachmentId, range: Option<String>) -> Self {
        Request {
            path: Path { id: id },
            method: Method::GET,
            queries: Queries {},
            headers: RequestHeaders { range: range },
            body: ()
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    Response200(Response200),
    Response206(Response206),
    Response404(Response404),
    Response416(Response416),
}
impl From<Response200> for Response { fn from(value: Response200) -> Self { Response::Response200(value) } }
impl From<Response206> for Response { fn from(value: Response206) -> Self { Response::Response206(value) } }
impl From<Response404> for Response { fn from(value: Response404) -> Self { Response::Response404(value) } }
impl From<Response416> for Response { fn from(value: Response416) -> Self { Response::Response416(value) } }
#[derive(Debug, Clone, PartialEq)]
pub enum Response2XX {
    Response200(Response200),
    Response206(Response206),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response4XX {
    Response404(Response404),
    Response416(Response416),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseBytes {
    Response200(Response200),
    Response206(Response206),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseProblem {
    Response404(Response404),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseUnit {
    Response416(Response416),
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200Headers {
    pub content_type: String,
    pub content_disposition: String,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200 {
    pub status: i32,
    pub headers: Response200Headers,
    pub body: Vec<u8>,
}
impl Response200 {
    pub fn new(content_type: String, content_disposition: String, body: Vec<u8>) -> Self {
        Response200 {
            status: 200_i32,
            headers: Response200Headers { content_type: content_type, content_disposition: content_disposition },
            body: body
        }
    }
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response206Headers {
    pub content_type: String,
    pub content_disposition: String,
    pub content_range: String,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response206 {
    pub status: i32,
    pub headers: Response206Headers,
    pub body: Vec<u8>,
}
impl Response206 {
    pub fn new(content_type: String, content_disposition: String, content_range: String, body: Vec<u8>) -> Self {
        Response206 {
            status: 206_i32,
            headers: Response206Headers { content_type: content_type, content_disposition: content_disposition, content_range: content_range },
            body: body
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
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response416Headers {
    pub content_range: String,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response416 {
    pub status: i32,
    pub headers: Response416Headers,
    pub body: (),
}
impl Response416 {
    pub fn new(content_range: String) -> Self {
        Response416 {
            status: 416_i32,
            headers: Response416Headers { content_range: content_range },
            body: ()
        }
    }
}
pub mod GetAttachment {
    use super::*;
    pub trait Handler {
        fn get_attachment(&self, request: Request) -> impl std::future::Future<Output = Response> + Send;
    }
    pub trait Call {
        fn get_attachment(&self, id: AttachmentId, range: Option<String>) -> impl std::future::Future<Output = std::result::Result<Response, WirespecError>> + Send;
    }
    pub fn to_raw_request(serialization: &impl Serializer, request: Request) -> RawRequest {
        return RawRequest { method: format!("{:?}", request.method), path: vec![String::from("attachments"), encode_path_segment(serialization.serialize_path(&request.path.id, std::any::TypeId::of::<AttachmentId>()))], queries: std::collections::HashMap::<String, Vec<String>>::new(), headers: parameters(std::collections::HashMap::from([(String::from("Range"), request.headers.range.as_ref().map(|it| write_param(it, serialization)))])), body: None };
    }
    pub fn from_raw_request(serialization: &impl Deserializer, request: RawRequest) -> std::result::Result<Request, WirespecError> {
        return Ok(Request::new(serialization.deserialize_path(&decode_path_segment(request.path.get(1).ok_or(WirespecError::MissingPathSegment(1))?)?, std::any::TypeId::of::<AttachmentId>())?, present(request.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Range")).map(|(_, v)| v.clone())).as_ref().map(|it| read_param(it, serialization, String::from("Range"))).transpose()?));
    }
    pub fn to_raw_response(serialization: &impl Serializer, response: Response) -> RawResponse {
        match response {
            Response::Response200(r) => {
                return RawResponse { status_code: r.status, headers: parameters(std::collections::HashMap::from([(String::from("Content-Type"), Some(write_param(&r.headers.content_type, serialization))), (String::from("Content-Disposition"), Some(write_param(&r.headers.content_disposition, serialization)))])), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Vec<u8>>())) };
            }
            Response::Response206(r) => {
                return RawResponse { status_code: r.status, headers: parameters(std::collections::HashMap::from([(String::from("Content-Type"), Some(write_param(&r.headers.content_type, serialization))), (String::from("Content-Disposition"), Some(write_param(&r.headers.content_disposition, serialization))), (String::from("Content-Range"), Some(write_param(&r.headers.content_range, serialization)))])), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Vec<u8>>())) };
            }
            Response::Response404(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
            Response::Response416(r) => {
                return RawResponse { status_code: r.status, headers: parameters(std::collections::HashMap::from([(String::from("Content-Range"), Some(write_param(&r.headers.content_range, serialization)))])), body: None };
            }
        }
    }
    pub fn from_raw_response(serialization: &impl Deserializer, response: RawResponse) -> std::result::Result<Response, WirespecError> {
        match response.status_code {
            200_i32 => {
                return Ok(Response::Response200(Response200::new(present(response.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Content-Type")).map(|(_, v)| v.clone())).as_ref().map(|it| read_param(it, serialization, String::from("Content-Type"))).transpose()?.ok_or(WirespecError::MissingParameter(String::from("Content-Type")))?, present(response.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Content-Disposition")).map(|(_, v)| v.clone())).as_ref().map(|it| read_param(it, serialization, String::from("Content-Disposition"))).transpose()?.ok_or(WirespecError::MissingParameter(String::from("Content-Disposition")))?, response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Vec<u8>>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            206_i32 => {
                return Ok(Response::Response206(Response206::new(present(response.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Content-Type")).map(|(_, v)| v.clone())).as_ref().map(|it| read_param(it, serialization, String::from("Content-Type"))).transpose()?.ok_or(WirespecError::MissingParameter(String::from("Content-Type")))?, present(response.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Content-Disposition")).map(|(_, v)| v.clone())).as_ref().map(|it| read_param(it, serialization, String::from("Content-Disposition"))).transpose()?.ok_or(WirespecError::MissingParameter(String::from("Content-Disposition")))?, present(response.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Content-Range")).map(|(_, v)| v.clone())).as_ref().map(|it| read_param(it, serialization, String::from("Content-Range"))).transpose()?.ok_or(WirespecError::MissingParameter(String::from("Content-Range")))?, response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Vec<u8>>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            404_i32 => {
                return Ok(Response::Response404(Response404::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            416_i32 => {
                return Ok(Response::Response416(Response416::new(present(response.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Content-Range")).map(|(_, v)| v.clone())).as_ref().map(|it| read_param(it, serialization, String::from("Content-Range"))).transpose()?.ok_or(WirespecError::MissingParameter(String::from("Content-Range")))?)));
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
        fn path_template(&self) -> &'static str { "/attachments/{id}" }
        fn method(&self) -> Method { Method::GET }
    }
}
