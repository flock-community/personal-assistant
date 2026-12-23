use super::super::wirespec::*;
use regex;
use super::super::model::mail_run_report::MailRunReport;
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
            method: Method::POST,
            queries: Queries {},
            headers: RequestHeaders {},
            body: ()
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    Response202(Response202),
    Response404(Response404),
    Response409(Response409),
    Response424(Response424),
}
impl From<Response202> for Response { fn from(value: Response202) -> Self { Response::Response202(value) } }
impl From<Response404> for Response { fn from(value: Response404) -> Self { Response::Response404(value) } }
impl From<Response409> for Response { fn from(value: Response409) -> Self { Response::Response409(value) } }
impl From<Response424> for Response { fn from(value: Response424) -> Self { Response::Response424(value) } }
#[derive(Debug, Clone, PartialEq)]
pub enum Response2XX {
    Response202(Response202),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response4XX {
    Response404(Response404),
    Response409(Response409),
    Response424(Response424),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseMailRunReport {
    Response202(Response202),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseProblem {
    Response404(Response404),
    Response409(Response409),
    Response424(Response424),
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response202Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response202 {
    pub status: i32,
    pub headers: Response202Headers,
    pub body: MailRunReport,
}
impl Response202 {
    pub fn new(body: MailRunReport) -> Self {
        Response202 {
            status: 202_i32,
            headers: Response202Headers {},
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
pub struct Response409Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response409 {
    pub status: i32,
    pub headers: Response409Headers,
    pub body: Problem,
}
impl Response409 {
    pub fn new(body: Problem) -> Self {
        Response409 {
            status: 409_i32,
            headers: Response409Headers {},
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
pub mod RunMailInbox {
    use super::*;
    pub trait Handler {
        fn run_mail_inbox(&self, request: Request) -> impl std::future::Future<Output = Response> + Send;
    }
    pub trait Call {
        fn run_mail_inbox(&self) -> impl std::future::Future<Output = std::result::Result<Response, WirespecError>> + Send;
    }
    pub fn to_raw_request(serialization: &impl Serializer, request: Request) -> RawRequest {
        return RawRequest { method: format!("{:?}", request.method), path: vec![String::from("mail"), String::from("runs")], queries: std::collections::HashMap::<String, Vec<String>>::new(), headers: std::collections::HashMap::<String, Vec<String>>::new(), body: None };
    }
    pub fn from_raw_request(serialization: &impl Deserializer, request: RawRequest) -> std::result::Result<Request, WirespecError> {
        return Ok(Request::new());
    }
    pub fn to_raw_response(serialization: &impl Serializer, response: Response) -> RawResponse {
        match response {
            Response::Response202(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<MailRunReport>())) };
            }
            Response::Response404(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
            Response::Response409(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
            Response::Response424(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
        }
    }
    pub fn from_raw_response(serialization: &impl Deserializer, response: RawResponse) -> std::result::Result<Response, WirespecError> {
        match response.status_code {
            202_i32 => {
                return Ok(Response::Response202(Response202::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<MailRunReport>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            404_i32 => {
                return Ok(Response::Response404(Response404::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            409_i32 => {
                return Ok(Response::Response409(Response409::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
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
        fn path_template(&self) -> &'static str { "/mail/runs" }
        fn method(&self) -> Method { Method::POST }
    }
}
