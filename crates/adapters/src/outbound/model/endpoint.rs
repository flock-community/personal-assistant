use std::time::Duration;

use pa_application::port::outbound::ModelError;
use reqwest::Client;
use reqwest::header::CONTENT_TYPE;

use super::authorization;

/// One endpoint of a model server, posted raw JSON outside the gateway. The evaluation harness measures what a model
/// answers to requests the gateway never makes, such as a fixed tool list or a yes/no router question (PER-118).
pub struct JsonEndpoint {
    client: Client,
    url: String,
}

impl JsonEndpoint {
    pub fn new(url: impl Into<String>, api_key: Option<&str>) -> Result<Self, ModelError> {
        let client = Client::builder()
            .default_headers(authorization(api_key)?)
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(300))
            .build()
            .map_err(|_| ModelError::Failed("could not build the HTTP client".into()))?;
        Ok(Self { client, url: url.into() })
    }

    /// The response body. Fails on a status other than 200, naming the status only.
    pub async fn post(&self, body: &serde_json::Value) -> Result<String, ModelError> {
        let response = self
            .client
            .post(&self.url)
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
