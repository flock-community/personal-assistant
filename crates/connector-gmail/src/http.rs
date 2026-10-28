//! The only module of the Connector that opens a network connection (ADR 0022). It sends GET and POST only.

use std::time::Duration;

use reqwest::Client;
use reqwest::redirect::Policy;

use crate::Failure;

// The backend gives a Connector call 30 s. The longest chain is a token refresh, labels.list and messages.modify, and
// each can take a connect plus a request timeout: 3 * (3 + 6) = 27 s. The backend then hears a result from the
// Connector, not a timeout, whenever Gmail answers or fails inside this bound.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(6);

pub struct Response {
    pub status: u16,
    pub body: String,
}

#[derive(Clone)]
pub struct HttpTransport {
    client: Client,
}

impl HttpTransport {
    pub fn new() -> Self {
        let client = Client::builder()
            .redirect(Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("the HTTP client builds");
        Self { client }
    }

    pub async fn get(&self, url: &str, bearer_token: &str) -> Result<Response, Failure> {
        send(self.client.get(url).bearer_auth(bearer_token)).await
    }

    pub async fn post_json(&self, url: &str, bearer_token: &str, json: String) -> Result<Response, Failure> {
        send(
            self.client
                .post(url)
                .bearer_auth(bearer_token)
                .header("Content-Type", "application/json")
                .body(json),
        )
        .await
    }

    pub async fn post_form(&self, url: &str, form: &[(&str, &str)]) -> Result<Response, Failure> {
        let body = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(form).finish();
        send(self.client.post(url).header("Content-Type", "application/x-www-form-urlencoded").body(body))
            .await
    }
}

impl Default for HttpTransport {
    fn default() -> Self {
        Self::new()
    }
}

async fn send(request: reqwest::RequestBuilder) -> Result<Response, Failure> {
    let response = request.send().await.map_err(|_| Failure::Unreachable)?;
    let status = response.status().as_u16();
    let body = response.text().await.map_err(|_| Failure::Unreachable)?;
    Ok(Response { status, body })
}
