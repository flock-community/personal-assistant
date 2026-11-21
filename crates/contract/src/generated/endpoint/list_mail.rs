use super::super::wirespec::*;
use regex;
use super::super::model::mail_list::MailList;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Queries {
    pub q: Option<String>,
    pub after: Option<String>,
}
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
    pub fn new(q: Option<String>, after: Option<String>) -> Self {
        Request {
            path: Path {},
            method: Method::GET,
            queries: Queries { q: q, after: after },
            headers: RequestHeaders {},
            body: ()
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    Response200(Response200),
}
impl From<Response200> for Response { fn from(value: Response200) -> Self { Response::Response200(value) } }
#[derive(Debug, Clone, PartialEq)]
pub enum Response2XX {
    Response200(Response200),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseMailList {
    Response200(Response200),
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200 {
    pub status: i32,
    pub headers: Response200Headers,
    pub body: MailList,
}
impl Response200 {
    pub fn new(body: MailList) -> Self {
        Response200 {
            status: 200_i32,
            headers: Response200Headers {},
            body: body
        }
    }
}
pub mod ListMail {
    use super::*;
    pub trait Handler {
        async fn list_mail(&self, request: Request) -> Response;
    }
    pub trait Call {
        async fn list_mail(&self, q: Option<String>, after: Option<String>) -> Response;
    }
    pub fn to_raw_request(serialization: &impl Serializer, request: Request) -> RawRequest {
        return RawRequest { method: format!("{:?}", request.method), path: vec![String::from("mail")], queries: std::collections::HashMap::from([(String::from("q"), request.queries.q.as_ref().map(|it| serialization.serialize_param(it, std::any::TypeId::of::<String>())).unwrap_or(Vec::<String>::new())), (String::from("after"), request.queries.after.as_ref().map(|it| serialization.serialize_param(it, std::any::TypeId::of::<String>())).unwrap_or(Vec::<String>::new()))]), headers: std::collections::HashMap::new(), body: None };
    }
    pub fn from_raw_request(serialization: &impl Deserializer, request: RawRequest) -> Request {
        return Request::new(request.queries.get("q").as_ref().map(|it| serialization.deserialize_param(it, std::any::TypeId::of::<String>())), request.queries.get("after").as_ref().map(|it| serialization.deserialize_param(it, std::any::TypeId::of::<String>())));
    }
    pub fn to_raw_response(serialization: &impl Serializer, response: Response) -> RawResponse {
        match response {
            Response::Response200(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<MailList>())) };
            }
        }
    }
    pub fn from_raw_response(serialization: &impl Deserializer, response: RawResponse) -> Response {
        match response.status_code {
            200_i32 => {
                return Response::Response200(Response200::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<MailList>())).expect("body is null")));
            }
            _ => {
                panic!("Cannot match response with status: {}", response.status_code);
            }
        }
    }
    impl<C: Client> Handler for C {
        async fn list_mail(&self, request: Request) -> Response {
            let raw = to_raw_request(self.serialization(), request);
            let resp = self.transport().transport(&raw).await;
            from_raw_response(self.serialization(), resp)
        }
    }
    pub struct Api;
    impl Server for Api {
        type Req = Request;
        type Res = Response;
        fn path_template(&self) -> &'static str { "/mail" }
        fn method(&self) -> Method { Method::GET }
    }
}
