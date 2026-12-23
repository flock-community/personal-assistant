use super::super::wirespec::*;
use regex;
use super::super::model::mail_labels::MailLabels;
use super::super::model::problem::Problem;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path;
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
    pub fn new() -> Self {
        Request {
            path: Path {},
            method: Method::GET,
            queries: Queries {},
            headers: RequestHeaders {},
            body: ()
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    Response200(Response200),
    Response424(Response424),
}
impl From<Response200> for Response { fn from(value: Response200) -> Self { Response::Response200(value) } }
impl From<Response424> for Response { fn from(value: Response424) -> Self { Response::Response424(value) } }
#[derive(Debug, Clone, PartialEq)]
pub enum Response2XX {
    Response200(Response200),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response4XX {
    Response424(Response424),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseMailLabels {
    Response200(Response200),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseProblem {
    Response424(Response424),
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200 {
    pub status: i32,
    pub headers: Response200Headers,
    pub body: MailLabels,
}
impl Response200 {
    pub fn new(body: MailLabels) -> Self {
        Response200 {
            status: 200_i32,
            headers: Response200Headers {},
            body: body
        }
    }
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response424Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response424 {
    pub status: i32,
    pub headers: Response424Headers,
    pub body: Problem,
}
impl Response424 {
    pub fn new(body: Problem) -> Self {
        Response424 {
            status: 424_i32,
            headers: Response424Headers {},
            body: body
        }
    }
}
pub mod ListMailLabels {
    use super::*;
    pub trait Handler {
        fn list_mail_labels(&self, request: Request) -> impl std::future::Future<Output = Response> + Send;
    }
    pub trait Call {
        fn list_mail_labels(&self) -> impl std::future::Future<Output = std::result::Result<Response, WirespecError>> + Send;
    }
    pub fn to_raw_request(serialization: &impl Serializer, request: Request) -> RawRequest {
        return RawRequest { method: format!("{:?}", request.method), path: vec![String::from("mail"), String::from("labels")], queries: std::collections::HashMap::<String, Vec<String>>::new(), headers: std::collections::HashMap::<String, Vec<String>>::new(), body: None };
    }
    pub fn from_raw_request(serialization: &impl Deserializer, request: RawRequest) -> std::result::Result<Request, WirespecError> {
        return Ok(Request::new());
    }
    pub fn to_raw_response(serialization: &impl Serializer, response: Response) -> RawResponse {
        match response {
            Response::Response200(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<MailLabels>())) };
            }
            Response::Response424(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
        }
    }
    pub fn from_raw_response(serialization: &impl Deserializer, response: RawResponse) -> std::result::Result<Response, WirespecError> {
        match response.status_code {
            200_i32 => {
                return Ok(Response::Response200(Response200::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<MailLabels>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            424_i32 => {
                return Ok(Response::Response424(Response424::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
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
        fn path_template(&self) -> &'static str { "/mail/labels" }
        fn method(&self) -> Method { Method::GET }
    }
}
