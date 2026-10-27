use std::sync::Arc;

use async_trait::async_trait;

use crate::port::inbound::Models;
use crate::port::outbound::{ModelError, ModelGateway, ModelSwitch, ServedModels};

/// The model switcher (ADR 0024): the list comes from the model server, so it cannot name a model the server cannot
/// load. The choice holds until the backend restarts.
pub struct ModelService {
    model: Arc<dyn ModelGateway>,
}

impl ModelService {
    pub fn new(model: Arc<dyn ModelGateway>) -> Self {
        Self { model }
    }
}

#[async_trait]
impl Models for ModelService {
    async fn list(&self) -> Result<ServedModels, ModelError> {
        self.model.models().await
    }

    async fn switch(&self, name: &str) -> Result<ModelSwitch, ModelError> {
        let switched = self.model.switch_model(name).await?;
        if matches!(switched, ModelSwitch::Switched(_)) {
            tracing::info!("chat model switched");
        }
        Ok(switched)
    }
}
