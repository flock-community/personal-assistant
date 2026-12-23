use super::super::wirespec::*;
use regex;
use super::super::model::attachment_id::AttachmentId;
use super::super::model::attachment::Attachment;
use super::super::model::problem::Problem;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path {
    pub id: AttachmentId,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Queries;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RequestHeaders {
    pub attachment_name: String,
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
    pub fn new(id: AttachmentId, attachment_name: String, content_type: Option<String>, body: Vec<u8>) -> Self {
        Request {
            path: Path { id: id },
            method: Method::PUT,
            queries: Queries {},
            headers: RequestHeaders { attachment_name: attachment_name, content_type: content_type },
            body: body
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    Response200(Response200),
    Response400(Response400),
    Response413(Response413),
    Response415(Response415),
}
impl From<Response200> for Response { fn from(value: Response200) -> Self { Response::Response200(value) } }
impl From<Response400> for Response { fn from(value: Response400) -> Self { Response::Response400(value) } }
impl From<Response413> for Response { fn from(value: Response413) -> Self { Response::Response413(value) } }
impl From<Response415> for Response { fn from(value: Response415) -> Self { Response::Response415(value) } }
#[derive(Debug, Clone, PartialEq)]
pub enum Response2XX {
    Response200(Response200),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response4XX {
    Response400(Response400),
    Response413(Response413),
    Response415(Response415),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseAttachment {
    Response200(Response200),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseProblem {
    Response400(Response400),
    Response413(Response413),
    Response415(Response415),
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200 {
    pub status: i32,
    pub headers: Response200Headers,
    pub body: Attachment,
}
impl Response200 {
    pub fn new(body: Attachment) -> Self {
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
pub struct Response415Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response415 {
    pub status: i32,
    pub headers: Response415Headers,
    pub body: Problem,
}
impl Response415 {
    pub fn new(body: Problem) -> Self {
        Response415 {
            status: 415_i32,
            headers: Response415Headers {},
            body: body
        }
    }
}
pub mod UploadAttachment {
    use super::*;
    pub trait Handler {
        fn upload_attachment(&self, request: Request) -> impl std::future::Future<Output = Response> + Send;
    }
    pub trait Call {
        fn upload_attachment(&self, id: AttachmentId, attachment_name: String, content_type: Option<String>, body: Vec<u8>) -> impl std::future::Future<Output = std::result::Result<Response, WirespecError>> + Send;
    }
    pub fn to_raw_request(serialization: &impl Serializer, request: Request) -> RawRequest {
        return RawRequest { method: format!("{:?}", request.method), path: vec![String::from("attachments"), encode_path_segment(serialization.serialize_path(&request.path.id, std::any::TypeId::of::<AttachmentId>()))], queries: std::collections::HashMap::<String, Vec<String>>::new(), headers: parameters(std::collections::HashMap::from([(String::from("Attachment-Name"), Some(write_param(&request.headers.attachment_name, serialization))), (String::from("Content-Type"), request.headers.content_type.as_ref().map(|it| write_param(it, serialization)))])), body: Some(serialization.serialize_body(&request.body, std::any::TypeId::of::<Vec<u8>>())) };
    }
    pub fn from_raw_request(serialization: &impl Deserializer, request: RawRequest) -> std::result::Result<Request, WirespecError> {
        return Ok(Request::new(serialization.deserialize_path(&decode_path_segment(request.path.get(1).ok_or(WirespecError::MissingPathSegment(1))?)?, std::any::TypeId::of::<AttachmentId>())?, present(request.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Attachment-Name")).map(|(_, v)| v.clone())).as_ref().map(|it| read_param(it, serialization, String::from("Attachment-Name"))).transpose()?.ok_or(WirespecError::MissingParameter(String::from("Attachment-Name")))?, present(request.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Content-Type")).map(|(_, v)| v.clone())).as_ref().map(|it| read_param(it, serialization, String::from("Content-Type"))).transpose()?, request.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Vec<u8>>())).transpose()?.ok_or(WirespecError::MissingBody)?));
    }
    pub fn to_raw_response(serialization: &impl Serializer, response: Response) -> RawResponse {
        match response {
            Response::Response200(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Attachment>())) };
            }
            Response::Response400(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
            Response::Response413(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
            Response::Response415(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
        }
    }
    pub fn from_raw_response(serialization: &impl Deserializer, response: RawResponse) -> std::result::Result<Response, WirespecError> {
        match response.status_code {
            200_i32 => {
                return Ok(Response::Response200(Response200::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Attachment>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            400_i32 => {
                return Ok(Response::Response400(Response400::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            413_i32 => {
                return Ok(Response::Response413(Response413::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            415_i32 => {
                return Ok(Response::Response415(Response415::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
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
        fn method(&self) -> Method { Method::PUT }
    }
}
