use super::super::wirespec::*;
use regex;
use super::super::model::mail_summary_text::MailSummaryText;
use super::super::model::problem::Problem;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path {
    pub id: String,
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
    pub fn new(id: String) -> Self {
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
    Response200(Response200),
    Response404(Response404),
    Response409(Response409),
    Response422(Response422),
    Response424(Response424),
    Response503(Response503),
}
impl From<Response200> for Response { fn from(value: Response200) -> Self { Response::Response200(value) } }
impl From<Response404> for Response { fn from(value: Response404) -> Self { Response::Response404(value) } }
impl From<Response409> for Response { fn from(value: Response409) -> Self { Response::Response409(value) } }
impl From<Response422> for Response { fn from(value: Response422) -> Self { Response::Response422(value) } }
impl From<Response424> for Response { fn from(value: Response424) -> Self { Response::Response424(value) } }
impl From<Response503> for Response { fn from(value: Response503) -> Self { Response::Response503(value) } }
#[derive(Debug, Clone, PartialEq)]
pub enum Response2XX {
    Response200(Response200),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response4XX {
    Response404(Response404),
    Response409(Response409),
    Response422(Response422),
    Response424(Response424),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response5XX {
    Response503(Response503),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseMailSummaryText {
    Response200(Response200),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseProblem {
    Response404(Response404),
    Response409(Response409),
    Response422(Response422),
    Response424(Response424),
    Response503(Response503),
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200 {
    pub status: i32,
    pub headers: Response200Headers,
    pub body: MailSummaryText,
}
impl Response200 {
    pub fn new(body: MailSummaryText) -> Self {
        Response200 {
            status: 200_i32,
            headers: Response200Headers {},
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
pub mod SummarizeMail {
    use super::*;
    pub trait Handler {
        fn summarize_mail(&self, request: Request) -> impl std::future::Future<Output = Response> + Send;
    }
    pub trait Call {
        fn summarize_mail(&self, id: String) -> impl std::future::Future<Output = std::result::Result<Response, WirespecError>> + Send;
    }
    pub fn to_raw_request(serialization: &impl Serializer, request: Request) -> RawRequest {
        return RawRequest { method: format!("{:?}", request.method), path: vec![String::from("mail"), encode_path_segment(serialization.serialize_path(&request.path.id, std::any::TypeId::of::<String>())), String::from("summary")], queries: std::collections::HashMap::<String, Vec<String>>::new(), headers: std::collections::HashMap::<String, Vec<String>>::new(), body: None };
    }
    pub fn from_raw_request(serialization: &impl Deserializer, request: RawRequest) -> std::result::Result<Request, WirespecError> {
        return Ok(Request::new(serialization.deserialize_path(&decode_path_segment(request.path.get(1).ok_or(WirespecError::MissingPathSegment(1))?)?, std::any::TypeId::of::<String>())?));
    }
    pub fn to_raw_response(serialization: &impl Serializer, response: Response) -> RawResponse {
        match response {
            Response::Response200(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<MailSummaryText>())) };
            }
            Response::Response404(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
            Response::Response409(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
            Response::Response422(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
            Response::Response424(r) => {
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
                return Ok(Response::Response200(Response200::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<MailSummaryText>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            404_i32 => {
                return Ok(Response::Response404(Response404::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            409_i32 => {
                return Ok(Response::Response409(Response409::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            422_i32 => {
                return Ok(Response::Response422(Response422::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
            }
            424_i32 => {
                return Ok(Response::Response424(Response424::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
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
        fn path_template(&self) -> &'static str { "/mail/{id}/summary" }
        fn method(&self) -> Method { Method::POST }
    }
}
