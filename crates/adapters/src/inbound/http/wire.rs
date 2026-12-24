//! Serves the endpoints Wirespec generates from `contract/session.ws` on the router. An endpoint's method, path, Request
//! and Response all come from the generated code: its handler is the function of its name, from the Request to the
//! Response. The generated `Handler` traits are not used, as they leave no room for a request that fails.

use std::collections::HashMap;

use pa_contract::model::problem::Problem;
use pa_contract::wirespec::{RawRequest, RawResponse, WirespecError};
use pa_contract::{JSON, Wire};
use topcoat::context::Cx;
use topcoat::router::error::bad_request_at;
use topcoat::router::request::{Bytes, FromRequest, headers, method, uri};
use topcoat::router::response::Response;
use topcoat::router::{Body, StatusCode};
use topcoat::{Error, Result};

/// Registers endpoints of the contract, each with the handler of its name in scope. `with` attaches a value to the
/// route, such as a `BodyLimit`.
macro_rules! endpoints {
    ($builder:expr; $($module:ident::$endpoint:ident $(with $value:expr)?),* $(,)?) => {
        $builder$(.route({
            use pa_contract::endpoint::$module::$endpoint;
            use pa_contract::wirespec::Server;
            use topcoat::router::{Method, RouteFn, RouteFuture};

            fn handle(cx: &Cx, body: Body) -> RouteFuture<'_> {
                Box::pin(async move {
                    let raw = wire::raw_request(cx, body).await?;
                    let request = $endpoint::from_raw_request(&Wire, raw).map_err(wire::unreadable)?;
                    let response = $module(cx, request).await.inspect_err(|error| {
                        wire::check_declared(error, |raw| $endpoint::from_raw_response(&Wire, raw).is_ok());
                    })?;
                    wire::response($endpoint::to_raw_response(&Wire, response))
                })
            }
            let method = Method::from_bytes(format!("{:?}", $endpoint::Api.method()).as_bytes());
            RouteFn::new(method.expect("an HTTP method"), $endpoint::Api.path_template(), handle)$(.with($value))?
        }))*
    };
}
pub(super) use endpoints;

/// The request as the generated code reads it: path segments as they came, still percent-encoded, every header and
/// query parameter, and the body whatever its `Content-Type`. A page of another origin is refused by `TrustedOrigins`,
/// not by the media type.
pub(super) async fn raw_request(cx: &Cx, body: Body) -> Result<RawRequest> {
    let body = Bytes::from_request(cx, body).await?;
    let uri = uri(cx);
    let queries = form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes()).into_owned();
    let headers = headers(cx)
        .iter()
        .filter_map(|(name, value)| Some((name.to_string(), value.to_str().ok()?.trim().to_string())));
    Ok(RawRequest {
        method: method(cx).to_string(),
        path: uri.path().split('/').filter(|segment| !segment.is_empty()).map(str::to_string).collect(),
        queries: grouped(queries),
        headers: grouped(headers),
        body: Some(body.to_vec()),
    })
}

fn grouped(pairs: impl Iterator<Item = (String, String)>) -> HashMap<String, Vec<String>> {
    pairs.fold(HashMap::new(), |mut groups, (name, value)| {
        groups.entry(name).or_default().push(value);
        groups
    })
}

/// A request the generated code cannot read is refused as the router refuses a body it cannot read, so the `Problems`
/// layer answers it as invalid-fields with the field: the path of the JSON value, or the parameter's name.
pub(super) fn unreadable(error: WirespecError) -> Error {
    let field = match &error {
        WirespecError::Deserialization(field) => field.clone(),
        WirespecError::MissingParameter(name) => name.clone(),
        WirespecError::MissingBody => "body".to_string(),
        other => other.to_string(),
    };
    bad_request_at(field, error.to_string()).into()
}

/// The answer on the router. A body without a `Content-Type` of its own is JSON.
pub(super) fn response(raw: RawResponse) -> Result<Response> {
    let raw = JSON.label(raw);
    let status = u16::try_from(raw.status_code)?;
    let response = raw
        .headers
        .iter()
        .flat_map(|(name, values)| values.iter().map(move |value| (name, value)))
        .fold(Response::builder().status(status), |response, (name, value)| response.header(name, value));
    Ok(response.body(raw.body.map_or_else(Body::empty, Body::from))?)
}

/// A Problem a handler answers instead of its Response. The `Problems` layer writes it.
#[derive(Debug, thiserror::Error)]
#[error("{status}: {}", problem.code)]
pub(super) struct Refused {
    status: StatusCode,
    problem: Problem,
}

impl Refused {
    pub(super) fn new(status: StatusCode, code: &str, description: Option<String>) -> Self {
        Self { status, problem: Problem { code: code.to_string(), description } }
    }

    pub(super) fn raw(&self) -> RawResponse {
        RawResponse {
            status_code: self.status.as_u16().into(),
            headers: HashMap::new(),
            body: Some(Wire::text(&self.problem).into_bytes()),
        }
    }
}

/// Answers a Problem at `status`, whatever the endpoint's Response is.
pub(super) fn problem<T>(status: StatusCode, code: &str, description: Option<String>) -> Result<T> {
    Err(Refused::new(status, code, description).into())
}

/// A Problem at a status its endpoint does not declare is a gap in the contract: it is logged, and answered all the
/// same.
pub(super) fn check_declared(error: &Error, declared: impl FnOnce(RawResponse) -> bool) {
    if let Some(refused) = error.downcast_ref::<Refused>()
        && !declared(refused.raw())
    {
        tracing::error!(status = %refused.status, code = %refused.problem.code, "a route answered a status its endpoint does not declare");
    }
}
