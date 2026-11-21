use super::super::wirespec::*;
use regex;
use super::super::model::transcription_view::TranscriptionView;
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
    Response409(Response409),
}
impl From<Response202> for Response { fn from(value: Response202) -> Self { Response::Response202(value) } }
impl From<Response409> for Response { fn from(value: Response409) -> Self { Response::Response409(value) } }
#[derive(Debug, Clone, PartialEq)]
pub enum Response2XX {
    Response202(Response202),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response4XX {
    Response409(Response409),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseTranscriptionView {
    Response202(Response202),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseProblem {
    Response409(Response409),
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response202Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response202 {
    pub status: i32,
    pub headers: Response202Headers,
    pub body: TranscriptionView,
}
impl Response202 {
    pub fn new(body: TranscriptionView) -> Self {
        Response202 {
            status: 202_i32,
            headers: Response202Headers {},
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
pub mod InstallTranscription {
    use super::*;
    pub trait Handler {
        async fn install_transcription(&self, request: Request) -> Response;
    }
    pub trait Call {
        async fn install_transcription(&self) -> Response;
    }
    pub fn to_raw_request(serialization: &impl Serializer, request: Request) -> RawRequest {
        return RawRequest { method: format!("{:?}", request.method), path: vec![String::from("transcription"), String::from("install")], queries: std::collections::HashMap::new(), headers: std::collections::HashMap::new(), body: None };
    }
    pub fn from_raw_request(serialization: &impl Deserializer, request: RawRequest) -> Request {
        return Request::new();
    }
    pub fn to_raw_response(serialization: &impl Serializer, response: Response) -> RawResponse {
        match response {
            Response::Response202(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<TranscriptionView>())) };
            }
            Response::Response409(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
        }
    }
    pub fn from_raw_response(serialization: &impl Deserializer, response: RawResponse) -> Response {
        match response.status_code {
            202_i32 => {
                return Response::Response202(Response202::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<TranscriptionView>())).expect("body is null")));
            }
            409_i32 => {
                return Response::Response409(Response409::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).expect("body is null")));
            }
            _ => {
                panic!("Cannot match response with status: {}", response.status_code);
            }
        }
    }
    impl<C: Client> Handler for C {
        async fn install_transcription(&self, request: Request) -> Response {
            let raw = to_raw_request(self.serialization(), request);
            let resp = self.transport().transport(&raw).await;
            from_raw_response(self.serialization(), resp)
        }
    }
    pub struct Api;
    impl Server for Api {
        type Req = Request;
        type Res = Response;
        fn path_template(&self) -> &'static str { "/transcription/install" }
        fn method(&self) -> Method { Method::POST }
    }
}
