use super::super::wirespec::*;
use regex;
use super::super::model::calendar::Calendar;
use super::super::model::problem::Problem;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Queries {
    pub from: Option<String>,
    pub to: Option<String>,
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
    pub fn new(from: Option<String>, to: Option<String>) -> Self {
        Request {
            path: Path {},
            method: Method::GET,
            queries: Queries { from: from, to: to },
            headers: RequestHeaders {},
            body: ()
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    Response200(Response200),
    Response400(Response400),
}
impl From<Response200> for Response { fn from(value: Response200) -> Self { Response::Response200(value) } }
impl From<Response400> for Response { fn from(value: Response400) -> Self { Response::Response400(value) } }
#[derive(Debug, Clone, PartialEq)]
pub enum Response2XX {
    Response200(Response200),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response4XX {
    Response400(Response400),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseCalendar {
    Response200(Response200),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseProblem {
    Response400(Response400),
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200 {
    pub status: i32,
    pub headers: Response200Headers,
    pub body: Calendar,
}
impl Response200 {
    pub fn new(body: Calendar) -> Self {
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
pub mod GetCalendar {
    use super::*;
    pub trait Handler {
        async fn get_calendar(&self, request: Request) -> Response;
    }
    pub trait Call {
        async fn get_calendar(&self, from: Option<String>, to: Option<String>) -> Response;
    }
    pub fn to_raw_request(serialization: &impl Serializer, request: Request) -> RawRequest {
        return RawRequest { method: format!("{:?}", request.method), path: vec![String::from("calendar")], queries: std::collections::HashMap::from([(String::from("from"), request.queries.from.as_ref().map(|it| serialization.serialize_param(it, std::any::TypeId::of::<String>())).unwrap_or(Vec::<String>::new())), (String::from("to"), request.queries.to.as_ref().map(|it| serialization.serialize_param(it, std::any::TypeId::of::<String>())).unwrap_or(Vec::<String>::new()))]), headers: std::collections::HashMap::new(), body: None };
    }
    pub fn from_raw_request(serialization: &impl Deserializer, request: RawRequest) -> Request {
        return Request::new(request.queries.get("from").as_ref().map(|it| serialization.deserialize_param(it, std::any::TypeId::of::<String>())), request.queries.get("to").as_ref().map(|it| serialization.deserialize_param(it, std::any::TypeId::of::<String>())));
    }
    pub fn to_raw_response(serialization: &impl Serializer, response: Response) -> RawResponse {
        match response {
            Response::Response200(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Calendar>())) };
            }
            Response::Response400(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
        }
    }
    pub fn from_raw_response(serialization: &impl Deserializer, response: RawResponse) -> Response {
        match response.status_code {
            200_i32 => {
                return Response::Response200(Response200::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Calendar>())).expect("body is null")));
            }
            400_i32 => {
                return Response::Response400(Response400::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).expect("body is null")));
            }
            _ => {
                panic!("Cannot match response with status: {}", response.status_code);
            }
        }
    }
    impl<C: Client> Handler for C {
        async fn get_calendar(&self, request: Request) -> Response {
            let raw = to_raw_request(self.serialization(), request);
            let resp = self.transport().transport(&raw).await;
            from_raw_response(self.serialization(), resp)
        }
    }
    pub struct Api;
    impl Server for Api {
        type Req = Request;
        type Res = Response;
        fn path_template(&self) -> &'static str { "/calendar" }
        fn method(&self) -> Method { Method::GET }
    }
}
