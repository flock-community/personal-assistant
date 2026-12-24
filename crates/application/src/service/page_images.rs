use std::sync::{Arc, Mutex};

use pa_domain::attachment::MAX_PAGE_IMAGES;
use pa_domain::model::AttachmentId;
use tokio::task::spawn_blocking;

use crate::port::outbound::{AttachmentStore, DocumentReader, StoreError};

pub(super) type Pages = Arc<Vec<Vec<u8>>>;

/// The PDFs whose pages stay in memory, and the most one turn draws.
pub(super) const PDFS_KEPT: usize = 8;

/// The pages of a PDF that hold pictures, drawn from its stored bytes when a turn first needs them (ADR 0059). They
/// are in memory only.
pub(super) struct PageImages {
    store: Arc<dyn AttachmentStore>,
    documents: Arc<dyn DocumentReader>,
    /// Last used at the end.
    drawn: Mutex<Vec<(AttachmentId, Pages)>>,
}

impl PageImages {
    pub fn new(store: Arc<dyn AttachmentStore>, documents: Arc<dyn DocumentReader>) -> Self {
        Self { store, documents, drawn: Mutex::new(Vec::new()) }
    }

    pub async fn of(&self, id: AttachmentId) -> Result<Pages, StoreError> {
        let kept = {
            let mut drawn = self.drawn.lock().expect("pages lock");
            drawn.iter().position(|(kept, _)| *kept == id).map(|at| drawn.remove(at).1)
        };
        let pages = match kept {
            Some(pages) => pages,
            None => {
                let Some(bytes) = self.store.bytes(id)? else { return Ok(Pages::default()) };
                let documents = self.documents.clone();
                let draw = move || documents.page_images(&bytes, MAX_PAGE_IMAGES);
                Arc::new(spawn_blocking(draw).await.unwrap_or_default())
            }
        };
        let mut drawn = self.drawn.lock().expect("pages lock");
        drawn.retain(|(other, _)| *other != id);
        drawn.push((id, pages.clone()));
        if drawn.len() > PDFS_KEPT {
            drawn.remove(0);
        }
        Ok(pages)
    }

    pub fn forget(&self) {
        self.drawn.lock().expect("pages lock").clear();
    }
}
