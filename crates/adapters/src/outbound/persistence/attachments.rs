use chrono::{DateTime, Utc};
use pa_application::port::outbound::{AttachmentStore, StoreError};
use pa_domain::attachment::{Attachment, AttachmentKind};
use pa_domain::model::{AttachmentId, MessageId};
use rusqlite::{Connection, OptionalExtension, Row, params};

use super::SqliteStore;
use super::codec::{Id, encode_instant, message_id};

const COLUMNS: &str = "id, name, media_type, size, kind, text,
    (SELECT count(*) FROM attachment_page_images WHERE attachment_id = attachments.id)";

fn to_attachment(row: &Row<'_>) -> rusqlite::Result<Attachment> {
    let kind: String = row.get(4)?;
    Ok(Attachment {
        id: AttachmentId(row.get::<_, Id>(0)?.0),
        name: row.get(1)?,
        media_type: row.get(2)?,
        size: row.get::<_, i64>(3)? as u64,
        kind: AttachmentKind::from_code(&kind).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(4, rusqlite::types::Type::Text, "unknown kind".into())
        })?,
        text: row.get(5)?,
        page_images: row.get::<_, i64>(6)? as usize,
    })
}

/// The Attachments of a Message, in the order it was sent with them.
pub(super) fn attachments_of(c: &Connection, message: MessageId) -> rusqlite::Result<Vec<Attachment>> {
    c.prepare_cached(&format!("SELECT {COLUMNS} FROM attachments WHERE message_id = ?1 ORDER BY position"))?
        .query_map([Id(message.0)], to_attachment)?
        .collect()
}

impl AttachmentStore for SqliteStore {
    fn save(&self, attachment: &Attachment, bytes: &[u8], page_images: &[Vec<u8>]) -> Result<(), StoreError> {
        self.atomic(|c| {
            let stored = c.execute(
                "INSERT INTO attachments (id, name, media_type, size, kind, text, bytes, stored_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) ON CONFLICT (id) DO NOTHING",
                params![
                    Id(attachment.id.0),
                    attachment.name,
                    attachment.media_type,
                    attachment.size as i64,
                    attachment.kind.code(),
                    attachment.text,
                    bytes,
                    encode_instant(Utc::now())
                ],
            )?;
            if stored == 0 {
                return Ok(());
            }
            for (position, image) in page_images.iter().enumerate() {
                c.execute(
                    "INSERT INTO attachment_page_images (attachment_id, position, bytes) VALUES (?1, ?2, ?3)",
                    params![Id(attachment.id.0), position as i64, image],
                )?;
            }
            Ok(())
        })
    }

    fn find(&self, id: AttachmentId) -> Result<Option<Attachment>, StoreError> {
        self.with(|c| {
            c.query_row(
                &format!("SELECT {COLUMNS} FROM attachments WHERE id = ?1"),
                [Id(id.0)],
                to_attachment,
            )
            .optional()
        })
    }

    fn message_of(&self, id: AttachmentId) -> Result<Option<MessageId>, StoreError> {
        self.with(|c| {
            c.query_row("SELECT message_id FROM attachments WHERE id = ?1", [Id(id.0)], |r| {
                r.get::<_, Option<Id>>(0)
            })
            .optional()
            .map(|found| found.flatten().map(message_id))
        })
    }

    fn bytes(&self, id: AttachmentId) -> Result<Option<Vec<u8>>, StoreError> {
        self.with(|c| {
            c.query_row("SELECT bytes FROM attachments WHERE id = ?1", [Id(id.0)], |r| r.get(0)).optional()
        })
    }

    fn page_images(&self, id: AttachmentId) -> Result<Vec<Vec<u8>>, StoreError> {
        self.with(|c| {
            c.prepare_cached(
                "SELECT bytes FROM attachment_page_images WHERE attachment_id = ?1 ORDER BY position",
            )?
            .query_map([Id(id.0)], |r| r.get(0))?
            .collect()
        })
    }

    fn attach(&self, message: MessageId, ids: &[AttachmentId]) -> Result<(), StoreError> {
        self.atomic(|c| {
            for (position, id) in ids.iter().enumerate() {
                c.execute(
                    "UPDATE attachments SET message_id = ?1, position = ?2 WHERE id = ?3 AND message_id IS NULL",
                    params![Id(message.0), position as i64, Id(id.0)],
                )?;
            }
            Ok(())
        })
    }

    fn erase_unsent(&self, before: DateTime<Utc>) -> Result<usize, StoreError> {
        self.atomic(|c| {
            c.execute(
                "DELETE FROM attachments WHERE message_id IS NULL AND stored_at < ?1",
                [encode_instant(before)],
            )
        })
    }
}
