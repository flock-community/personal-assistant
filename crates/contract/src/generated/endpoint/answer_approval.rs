use super::super::wirespec::*;
use regex;
use super::super::model::approval_id::ApprovalId;
use super::super::model::approval_answer::ApprovalAnswer;
use super::super::model::approval_decision::ApprovalDecision;
use super::super::model::problem::Problem;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path {
    pub id: ApprovalId,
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
    pub body: ApprovalAnswer,
}
impl Request {
    pub fn new(id: ApprovalId, body: ApprovalAnswer) -> Self {
        Request {
            path: Path { id: id },
            method: Method::POST,
            queries: Queries {},
            headers: RequestHeaders {},
            body: body
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    Response200(Response200),
    Response400(Response400),
    Response404(Response404),
    Response409(Response409),
}
impl From<Response200> for Response { fn from(value: Response200) -> Self { Response::Response200(value) } }
impl From<Response400> for Response { fn from(value: Response400) -> Self { Response::Response400(value) } }
impl From<Response404> for Response { fn from(value: Response404) -> Self { Response::Response404(value) } }
impl From<Response409> for Response { fn from(value: Response409) -> Self { Response::Response409(value) } }
#[derive(Debug, Clone, PartialEq)]
pub enum Response2XX {
    Response200(Response200),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Response4XX {
    Response400(Response400),
    Response404(Response404),
    Response409(Response409),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseApprovalDecision {
    Response200(Response200),
    Response409(Response409),
}
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseProblem {
    Response400(Response400),
    Response404(Response404),
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200Headers;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response200 {
    pub status: i32,
    pub headers: Response200Headers,
    pub body: ApprovalDecision,
}
impl Response200 {
    pub fn new(body: ApprovalDecision) -> Self {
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
    pub body: ApprovalDecision,
}
impl Response409 {
    pub fn new(body: ApprovalDecision) -> Self {
        Response409 {
            status: 409_i32,
            headers: Response409Headers {},
            body: body
        }
    }
}
pub mod AnswerApproval {
    use super::*;
    pub trait Handler {
        async fn answer_approval(&self, request: Request) -> Response;
    }
    pub trait Call {
        async fn answer_approval(&self, id: ApprovalId, body: ApprovalAnswer) -> Response;
    }
    pub fn to_raw_request(serialization: &impl Serializer, request: Request) -> RawRequest {
        return RawRequest { method: format!("{:?}", request.method), path: vec![String::from("approvals"), serialization.serialize_path(&request.path.id, std::any::TypeId::of::<ApprovalId>()), String::from("answer")], queries: std::collections::HashMap::new(), headers: std::collections::HashMap::new(), body: Some(serialization.serialize_body(&request.body, std::any::TypeId::of::<ApprovalAnswer>())) };
    }
    pub fn from_raw_request(serialization: &impl Deserializer, request: RawRequest) -> Request {
        return Request::new(serialization.deserialize_path(&request.path[1], std::any::TypeId::of::<ApprovalId>()), request.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<ApprovalAnswer>())).expect("body is null"));
    }
    pub fn to_raw_response(serialization: &impl Serializer, response: Response) -> RawResponse {
        match response {
            Response::Response200(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<ApprovalDecision>())) };
            }
            Response::Response400(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
            Response::Response404(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<Problem>())) };
            }
            Response::Response409(r) => {
                return RawResponse { status_code: r.status, headers: std::collections::HashMap::new(), body: Some(serialization.serialize_body(&r.body, std::any::TypeId::of::<ApprovalDecision>())) };
            }
        }
    }
    pub fn from_raw_response(serialization: &impl Deserializer, response: RawResponse) -> Response {
        match response.status_code {
            200_i32 => {
                return Response::Response200(Response200::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<ApprovalDecision>())).expect("body is null")));
            }
            400_i32 => {
                return Response::Response400(Response400::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).expect("body is null")));
            }
            404_i32 => {
                return Response::Response404(Response404::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<Problem>())).expect("body is null")));
            }
            409_i32 => {
                return Response::Response409(Response409::new(response.body.as_ref().map(|it| serialization.deserialize_body(it, std::any::TypeId::of::<ApprovalDecision>())).expect("body is null")));
            }
            _ => {
                panic!("Cannot match response with status: {}", response.status_code);
            }
        }
    }
    impl<C: Client> Handler for C {
        async fn answer_approval(&self, request: Request) -> Response {
            let raw = to_raw_request(self.serialization(), request);
            let resp = self.transport().transport(&raw).await;
            from_raw_response(self.serialization(), resp)
        }
    }
    pub struct Api;
    impl Server for Api {
        type Req = Request;
        type Res = Response;
        fn path_template(&self) -> &'static str { "/approvals/{id}/answer" }
        fn method(&self) -> Method { Method::POST }
    }
}
