use std::sync::Arc;
use std::time::Duration;

use pa_application::port::outbound::ModelError;
use reqwest::header::CONTENT_TYPE;

use super::authorization;
use crate::outbound::egress::{Egress, GuardedClient, Unrecorded};

/// One endpoint of a model server, posted raw JSON outside the gateway. The evaluation harness measures what a model
/// answers to requests the gateway never makes, such as a fixed tool list or a yes/no router question (PER-118). It
/// reaches only the origin of its own address (ADR 0031).
pub struct JsonEndpoint {
    client: GuardedClient,
    url: String,
}

impl JsonEndpoint {
    pub fn new(url: impl Into<String>, api_key: Option<&str>) -> Result<Self, ModelError> {
        let url = url.into();
        let headers = authorization(api_key)?;
        let client = Egress::allowing([url.as_str()], Arc::new(Unrecorded))
            .client(|builder| {
                builder
                    .default_headers(headers)
                    .connect_timeout(Duration::from_secs(2))
                    .timeout(Duration::from_secs(300))
            })
            .map_err(|_| ModelError::Failed("could not build the HTTP client".into()))?;
        Ok(Self { client, url })
    }

    /// The response body. Fails on a status other than 200, naming the status only.
    pub async fn post(&self, body: &serde_json::Value) -> Result<String, ModelError> {
        let response = self
            .client
            .post(&self.url)
            .map_err(|e| ModelError::Failed(e.to_string()))?
            .header(CONTENT_TYPE, "application/json")
            .body(body.to_string())
            .send()
            .await
            .map_err(|_| ModelError::Failed(format!("{} did not answer", self.url)))?;
        let status = response.status().as_u16();
        if status != 200 {
            return Err(ModelError::Failed(format!("HTTP {status}")));
        }
        response.text().await.map_err(|_| ModelError::Failed("the response body did not arrive".into()))
    }
}
