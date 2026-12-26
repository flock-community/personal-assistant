use std::sync::Arc;

use async_trait::async_trait;

use super::{MemoryWatch, Ports};
use crate::port::inbound::{ModelHealth, Models};
use crate::port::outbound::{
    DownloadRefusal, DownloadableModels, ModelError, ModelGateway, ModelSwitch, ServedModels, StoreError,
};

/// The model switcher (ADR 0024): the list comes from the model server, so it cannot name a model the server cannot
/// load. The choice holds until the backend restarts. Also says whether the server has memory for the model
/// (ADR 0052).
pub struct ModelService {
    model: Arc<MemoryWatch>,
    ports: Ports,
}

impl ModelService {
    pub fn new(model: Arc<MemoryWatch>, ports: Ports) -> Self {
        Self { model, ports }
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

    async fn health(&self) -> Result<ModelHealth, StoreError> {
        let waiting =
            self.ports.sessions.pending_extractions()?.len() + self.ports.summaries.pending()?.len();
        Ok(ModelHealth { shortfall: self.model.shortfall().await, waiting })
    }

    fn downloadable(&self) -> DownloadableModels {
        self.ports.model_downloads.list()
    }

    fn download(&self, name: &str) -> Result<DownloadableModels, DownloadRefusal> {
        self.ports.model_downloads.start(name)?;
        Ok(self.downloadable())
    }

    async fn log_in_to_hub(&self) -> DownloadableModels {
        self.ports.model_downloads.log_in().await;
        self.downloadable()
    }
}
