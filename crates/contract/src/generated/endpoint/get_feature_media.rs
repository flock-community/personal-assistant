use super::super::wirespec::*;
use regex;
use super::super::model::problem::Problem;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path {
    pub id: String,
    pub name: String,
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
    pub fn new(id: String, name: String) -> Self {
        Request {
            path: Path { id: id, name: name },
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
    Response404(Response404),
}
impl From<Response200> for Response { fn from(value: Response200) -> Self { Response::Response200(value) } }
impl From<Response404> for Response { fn from(value: Response404) -> Self { Response::Response404(value) } }
#[derive(Debug, Clone, PartialEq)]
pub enum Response2XX {
    Response200(Response200),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response4XX {
    Response404(Response404),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseBytes {
    Response200(Response200),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseProblem {
    Response404(Response404),
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200Headers {
    pub content_type: String,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200 {
    pub status: i32,
    pub headers: Response200Headers,
    pub body: Vec<u8>,
}
impl Response200 {
    pub fn new(content_type: String, body: Vec<u8>) -> Self {
        Response200 {
            status: 200_i32,
            headers: Response200Headers { content_type: content_type },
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
pub mod GetFeatureMedia {
    use super::*;
    pub trait Handler {
        fn get_feature_media(&self, request: Request) -> impl std::future::Future<Output = Response> + Send;
    }
    pub trait Call {
        fn get_feature_media(&self, id: String, name: String) -> impl std::future::Future<Output = std::result::Result<Response, WirespecError>> + Send;
    }
    pub fn to_raw_request(serialization: &impl Serializer, request: Request) -> RawRequest {
        return RawRequest { method: format!("{:?}", request.method), path: vec![String::from("features"), encode_path_segment(serialization.serialize_path(&request.path.id, std::any::TypeId::of::<String>())), String::from("media"), encode_path_segment(serialization.serialize_path(&request.path.name, std::any::TypeId::of::<String>()))], queries: std::collections::HashMap::<String, Vec<String>>::new(), headers: std::collections::HashMap::<String, Vec<String>>::new(), body: None };
    }
    pub fn from_raw_request(serialization: &impl Deserializer, request: RawRequest) -> std::result::Result<Request, WirespecError> {
        return Ok(Request::new(serialization.deserialize_path(&decode_path_segment(request.path.get(1).ok_or(WirespecError::MissingPathSegment(1))?)?, std::any::TypeId::of::<String>())?, serialization.deserialize_path(&decode_path_segment(request.path.get(3).ok_or(WirespecError::MissingPathSegment(3))?)?, std::any::TypeId::of::<String>())?));
    }
    pub fn to_raw_response(serialization: &impl Serializer, response: Response) -> RawResponse {
        match response {
            Response::Response200(r) => {
                return RawResponse { status_code: r.status, headers: parameters(std::collections::HashMap::from([(String::from("Content-Type"), Some(write_param(&r.headers.content_type, serialization)))])), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Vec<u8>>())) };
            }
            Response::Response404(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::<String, Vec<String>>::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
        }
    }
    pub fn from_raw_response(serialization: &impl Deserializer, response: RawResponse) -> std::result::Result<Response, WirespecError> {
        match response.status_code {
            200_i32 => {
                return Ok(Response::Response200(Response200::new(present(response.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Content-Type")).map(|(_, v)| v.clone())).as_ref().map(|it| read_param(it, serialization, String::from("Content-Type"))).transpose()?.ok_or(WirespecError::MissingParameter(String::from("Content-Type")))?, response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Vec<u8>>())).transpose()?.ok_or(WirespecError::MissingBody)?)));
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
        fn path_template(&self) -> &'static str { "/features/{id}/media/{name}" }
        fn method(&self) -> Method { Method::GET }
    }
}
