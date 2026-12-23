use std::sync::Arc;

use async_trait::async_trait;
use chrono::Duration;
use pa_domain::attachment::{
    Attachment, AttachmentKind, DocumentFormat, Unrecognised, clean_name, recognise,
};
use pa_domain::model::AttachmentId;
use tokio::task::spawn_blocking;

use crate::port::inbound::{Attachments, Upload, UploadOutcome};
use crate::port::outbound::{AttachmentStore, Clock, DocumentReader, StoreError};
use crate::settings::LiveSettings;

/// The most characters of a Document's text that are stored. Context Assembly shows far fewer (ADR 0059); the rest is
/// kept so a larger `attachments.document_tokens` shows more of a file sent earlier.
pub const MAX_STORED_TEXT: usize = 2_000_000;

/// How long an upload no Message names is kept: the client sends the Message right after its uploads, or again later
/// from the capture buffer.
const UNSENT_KEPT_FOR: Duration = Duration::days(7);

/// Receives the files the user sends with a Message (ADR 0059): recognises each from its bytes, reads the text of a
/// Document, and stores it until the Message that names it arrives.
pub struct AttachmentService {
    store: Arc<dyn AttachmentStore>,
    documents: Arc<dyn DocumentReader>,
    clock: Arc<dyn Clock>,
    settings: LiveSettings,
}

impl AttachmentService {
    pub fn new(
        store: Arc<dyn AttachmentStore>,
        documents: Arc<dyn DocumentReader>,
        clock: Arc<dyn Clock>,
        settings: LiveSettings,
    ) -> Self {
        Self { store, documents, clock, settings }
    }

    async fn read_text(&self, format: Option<DocumentFormat>, bytes: &[u8]) -> Option<String> {
        let text = match format {
            None => String::from_utf8(bytes.to_vec()).ok(),
            Some(format) => {
                let documents = self.documents.clone();
                let bytes = bytes.to_vec();
                spawn_blocking(move || documents.text(format, &bytes)).await.ok().flatten()
            }
        }?;
        let text = text.trim();
        (!text.is_empty()).then(|| text.chars().take(MAX_STORED_TEXT).collect())
    }
}

#[async_trait]
impl Attachments for AttachmentService {
    async fn upload(&self, upload: Upload) -> Result<UploadOutcome, StoreError> {
        if let Some(stored) = self.store.find(upload.id)? {
            return Ok(UploadOutcome::Stored(stored));
        }
        if upload.bytes.is_empty() {
            return Ok(UploadOutcome::Empty);
        }
        let limits = self.settings.get().attachments;
        let name = clean_name(&upload.name);
        let recognised = match recognise(&name, &upload.media_type, &upload.bytes) {
            Ok(recognised) => recognised,
            Err(Unrecognised::NotTheDeclaredType) => return Ok(UploadOutcome::NotTheDeclaredType),
        };
        let limit = limits.max_bytes(recognised.kind);
        if upload.bytes.len() as u64 > limit {
            return Ok(UploadOutcome::TooLarge { limit });
        }
        let text = if recognised.kind == AttachmentKind::Document {
            self.read_text(recognised.format, &upload.bytes).await
        } else {
            None
        };
        let attachment = Attachment {
            id: upload.id,
            name,
            media_type: recognised.media_type,
            size: upload.bytes.len() as u64,
            kind: recognised.kind,
            text,
            page_images: 0,
        };
        self.store.save(&attachment, &upload.bytes)?;
        let erased = self.store.erase_unsent(self.clock.now() - UNSENT_KEPT_FOR)?;
        tracing::debug!(
            attachment = %attachment.id,
            kind = attachment.kind.code(),
            bytes = attachment.size,
            text = attachment.text.is_some(),
            erased_unsent = erased,
            "stored an upload"
        );
        Ok(UploadOutcome::Stored(attachment))
    }

    fn download(&self, id: AttachmentId) -> Result<Option<(Attachment, Vec<u8>)>, StoreError> {
        let Some(attachment) = self.store.find(id)? else { return Ok(None) };
        Ok(self.store.bytes(id)?.map(|bytes| (attachment, bytes)))
    }
}
