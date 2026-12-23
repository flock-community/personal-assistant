//! Attachments (ADR 0059): the SQLite store, the document reader and the upload and download routes.

use std::io::Write;
use std::sync::Arc;

use chrono::{Duration, Utc};
use pa_adapters::inbound::{Inbound, ReplyStreamHub, http};
use pa_adapters::outbound::documents::DocumentText;
use pa_adapters::outbound::persistence::{KeyFile, SqliteStore};
use pa_application::port::outbound::{AttachmentStore, DocumentReader, SessionRepository};
use pa_application::service::{Ports, Services};
use pa_application::settings::Settings;
use pa_application::testing::Fakes;
use pa_domain::attachment::{Attachment, AttachmentKind, DocumentFormat};
use pa_domain::model::{AttachmentId, Message, MessageId, Session, SessionId, UserMessage};
use serde_json::{Value, json};
use tempfile::TempDir;
use topcoat::router::{Body, Router};

const SECRET: &str = "zzqwombatrix in the attachment";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-pixels-";

fn document(text: &str) -> Attachment {
    Attachment {
        id: AttachmentId::mint(),
        name: "notes.txt".into(),
        media_type: "text/plain".into(),
        size: text.len() as u64,
        kind: AttachmentKind::Document,
        text: Some(text.into()),
        page_images: 0,
    }
}

fn session_with_message(store: &SqliteStore) -> (SessionId, MessageId) {
    let session = store.open(&Session::new(SessionId::mint(), Utc::now(), None)).unwrap();
    let message = UserMessage::new(MessageId::mint(), Utc::now(), "see attached");
    store.append(&session, &[Message::User(message.clone())]).unwrap();
    (session, message.id)
}

#[test]
fn a_session_lists_each_message_with_its_attachments_in_order() {
    let dir = TempDir::new().unwrap();
    let store = SqliteStore::open(&dir.path().join("a.db")).unwrap();
    let (session, message) = session_with_message(&store);
    let first = document("one");
    let second = Attachment { page_images: 3, ..document("two") };
    store.save(&first, b"one", &[]).unwrap();
    store.save(&second, b"two", &[b"p1".to_vec(), b"p2".to_vec(), b"p3".to_vec()]).unwrap();

    store.attach(message, &[second.id, first.id]).unwrap();

    let found = SessionRepository::find(&store, &session).unwrap().unwrap();
    let user = found.user_messages().next().unwrap();
    assert_eq!(user.attachments, vec![second.clone(), first.clone()]);
    assert_eq!(store.message_of(first.id).unwrap(), Some(message));
    assert_eq!(store.page_images(second.id).unwrap(), [b"p1", b"p2", b"p3"]);
    assert_eq!(store.bytes(second.id).unwrap().as_deref(), Some(&b"two"[..]));
}

#[test]
fn an_upload_saved_again_keeps_what_it_holds_and_joins_one_message_only() {
    let store = SqliteStore::open_in_memory().unwrap();
    let (_, message) = session_with_message(&store);
    let (_, other) = session_with_message(&store);
    let attachment = document("first");
    store.save(&attachment, b"first", &[]).unwrap();

    store.save(&Attachment { text: Some("second".into()), ..attachment.clone() }, b"second", &[]).unwrap();
    store.attach(message, &[attachment.id]).unwrap();
    store.attach(other, &[attachment.id]).unwrap();

    assert_eq!(AttachmentStore::find(&store, attachment.id).unwrap(), Some(attachment.clone()));
    assert_eq!(store.message_of(attachment.id).unwrap(), Some(message));
}

#[test]
fn only_unsent_uploads_older_than_the_cut_are_erased() {
    let store = SqliteStore::open_in_memory().unwrap();
    let (_, message) = session_with_message(&store);
    let sent = document("sent");
    let unsent = document("unsent");
    store.save(&sent, b"sent", &[]).unwrap();
    store.save(&unsent, b"unsent", &[]).unwrap();
    store.attach(message, &[sent.id]).unwrap();

    assert_eq!(store.erase_unsent(Utc::now() - Duration::days(1)).unwrap(), 0);
    assert_eq!(store.erase_unsent(Utc::now() + Duration::seconds(1)).unwrap(), 1);

    assert!(AttachmentStore::find(&store, unsent.id).unwrap().is_none());
    assert!(AttachmentStore::find(&store, sent.id).unwrap().is_some());
}

#[test]
fn an_encrypted_database_holds_no_attachment_in_plain_bytes() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("assistant.db");
    let keys = KeyFile::new(dir.path().join("database.key"));
    let store = SqliteStore::open_encrypted(&path, &keys).unwrap();
    let attachment = document(SECRET);
    store.save(&attachment, SECRET.as_bytes(), &[]).unwrap();
    drop(store);

    let file = std::fs::read(&path).unwrap();
    assert!(!file.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()));
    let reopened = SqliteStore::open_encrypted(&path, &keys).unwrap();
    assert_eq!(reopened.bytes(attachment.id).unwrap().as_deref(), Some(SECRET.as_bytes()));
}

fn docx(paragraphs: &[&str]) -> Vec<u8> {
    let body: String = paragraphs.iter().map(|p| format!("<w:p><w:r><w:t>{p}</w:t></w:r></w:p>")).collect();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    zip.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
    write!(zip, "<?xml version=\"1.0\"?><w:document><w:body>{body}</w:body></w:document>").unwrap();
    zip.finish().unwrap().into_inner()
}

/// A one-page PDF that draws `text`.
fn pdf(text: &str) -> Vec<u8> {
    let stream = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_string(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    pdf_of(&objects.map(String::into_bytes))
}

/// A page for each of `images` that draws it over the whole page: the entries of its dictionary, and its bytes.
fn pdf_with_images(images: &[(&str, &[u8])]) -> Vec<u8> {
    let count = images.len();
    let kids: String = (0..count).map(|n| format!("{} 0 R ", 3 * n + 3)).collect();
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {count} /MediaBox [0 0 612 792] >>").into_bytes(),
    ];
    let draw = "612 0 0 792 0 0 cm /Im Do";
    for (n, (entries, bytes)) in images.iter().enumerate() {
        let (image, content) = (3 * n + 4, 3 * n + 5);
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /Contents {content} 0 R /Resources << /XObject << /Im {image} 0 R >> >> >>"
        );
        let head = format!("<< /Type /XObject {entries} /Length {} >>\nstream\n", bytes.len());
        objects.push(page.into_bytes());
        objects.push([head.as_bytes(), bytes, b"\nendstream"].concat());
        objects.push(format!("<< /Length {} >>\nstream\n{draw}\nendstream", draw.len()).into_bytes());
    }
    // A colour space that names itself as its base, for an image that asks for it.
    objects.push(format!("[/Indexed {} 0 R 1 <000000FFFFFF>]", 3 * count + 3).into_bytes());
    pdf_of(&objects)
}

/// A PDF of `objects`, with the offsets of its cross-reference table worked out.
fn pdf_of(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n", index + 1).as_bytes());
        out.extend(object);
        out.extend(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend(
        format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1)
            .as_bytes(),
    );
    out
}

#[test]
fn the_text_of_a_word_document_is_read_a_line_per_paragraph() {
    let text = DocumentText.text(DocumentFormat::Docx, &docx(&["Dear Ana,", "See you &amp; Bo."])).unwrap();

    assert_eq!(text, "Dear Ana,\nSee you & Bo.");
}

#[test]
fn the_text_of_a_pdf_is_read() {
    let text = DocumentText.text(DocumentFormat::Pdf, &pdf("Invoice 42 is due")).unwrap();

    assert!(text.contains("Invoice 42 is due"), "{text:?}");
}

#[test]
fn a_broken_document_has_no_text_and_does_not_fail() {
    assert_eq!(DocumentText.text(DocumentFormat::Pdf, b"%PDF-1.4 broken"), None);
    assert_eq!(DocumentText.text(DocumentFormat::Docx, b"PK\x03\x04 broken"), None);
}

const PICTURE: &str = "/Subtype /Image /Width 64 /Height 64 /ColorSpace /DeviceRGB /BitsPerComponent 8";

#[test]
fn the_pages_of_a_pdf_that_hold_a_picture_are_drawn_and_stop_at_the_limit() {
    let red = [255, 0, 0].repeat(64 * 64);
    let icon = "/Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceGray /BitsPerComponent 8";
    let file = pdf_with_images(&[(icon, &[0; 256]), (PICTURE, &red), (PICTURE, &red)]);

    let pages = DocumentText.page_images(DocumentFormat::Pdf, &file, 9);

    assert_eq!(pages.len(), 2);
    let mut reader = png::Decoder::new(std::io::Cursor::new(&pages[0])).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height), (989, 1280));
    let middle = (1280 / 2 * 989 + 989 / 2) * info.color_type.samples();
    assert_eq!(pixels[middle..middle + 3], [255, 0, 0]);
    assert_eq!(DocumentText.page_images(DocumentFormat::Pdf, &file, 1).len(), 1);
}

#[test]
fn a_pdf_without_pictures_or_broken_or_crafted_has_no_pages_to_send() {
    let circular = pdf_with_images(&[(&PICTURE.replace("/DeviceRGB", "6 0 R"), &[1; 64 * 64])]);

    for file in [pdf("Invoice 42 is due"), b"%PDF-1.4 broken".to_vec()] {
        assert!(DocumentText.page_images(DocumentFormat::Pdf, &file, 9).is_empty());
    }
    DocumentText.page_images(DocumentFormat::Pdf, &circular, 9);
}

struct Api {
    fakes: Fakes,
    router: Router,
}

fn api() -> Api {
    let fakes = Fakes::new();
    let streams = Arc::new(ReplyStreamHub::default());
    let ports = Ports { streams: streams.clone(), ..fakes.ports() };
    let services = Services::new(ports, Settings::default(), Arc::new(|text: &str| text.len() / 4)).unwrap();
    let router = http::routes(Router::builder()).with(Inbound::over(&services, streams)).build();
    Api { fakes, router }
}

impl Api {
    async fn raw(&self, request: topcoat::router::request::Request) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let response = self.router.handle(request).await;
        let status = response.status().as_u16();
        let headers = response
            .headers()
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or_default().to_string()))
            .collect();
        let bytes = topcoat::router::to_bytes(response.into_body(), usize::MAX).await.unwrap().to_vec();
        (status, headers, bytes)
    }

    async fn upload(&self, id: &str, name: &str, media_type: &str, bytes: &[u8]) -> (u16, Value) {
        let request = topcoat::router::request::Request::builder()
            .method("PUT")
            .uri(format!("/attachments/{id}"))
            .header("content-type", media_type)
            .header("attachment-name", name)
            .body(Body::from(bytes.to_vec()))
            .unwrap();
        let (status, _, body) = self.raw(request).await;
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    async fn get(&self, path: &str) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let request = topcoat::router::request::Request::builder().uri(path).body(Body::empty()).unwrap();
        self.raw(request).await
    }

    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let request = topcoat::router::request::Request::builder()
            .method("POST")
            .uri(path)
            .body(Body::from(body.to_string()))
            .unwrap();
        let (status, _, bytes) = self.raw(request).await;
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> &'a str {
    headers.iter().find(|(k, _)| k == name).map_or("", |(_, v)| v.as_str())
}

#[tokio::test]
async fn an_upload_answers_with_what_was_stored() {
    let api = api();
    let id = AttachmentId::mint().to_string();

    let (status, body) = api.upload(&id, "Caf%C3%A9%20cat.png", "image/png", PNG).await;

    assert_eq!(status, 200);
    assert_eq!(
        body,
        json!({ "attachmentId": id, "name": "Café cat.png", "mediaType": "image/png", "size": PNG.len(), "kind": "IMAGE" })
    );
}

#[tokio::test]
async fn an_upload_that_is_not_its_declared_image_or_has_a_bad_id_is_refused() {
    let api = api();

    let (wrong_type, body) =
        api.upload(&AttachmentId::mint().to_string(), "x.png", "image/png", b"text").await;
    let (bad_id, _) = api.upload("not-an-id", "x.txt", "text/plain", b"text").await;

    assert_eq!((wrong_type, body["code"].as_str()), (415, Some("unsupported-media-type")));
    assert_eq!(bad_id, 400);
}

#[tokio::test]
async fn an_image_downloads_inline_and_any_other_file_as_a_download() {
    let api = api();
    let image = AttachmentId::mint().to_string();
    let page = AttachmentId::mint().to_string();
    api.upload(&image, "cat.png", "image/png", PNG).await;
    api.upload(&page, "page.html", "text/html", b"<script>alert(1)</script>").await;

    let (status, headers, bytes) = api.get(&format!("/attachments/{image}")).await;
    let (_, html_headers, _) = api.get(&format!("/attachments/{page}")).await;
    let (missing, _, _) = api.get(&format!("/attachments/{}", AttachmentId::mint())).await;

    assert_eq!((status, bytes.as_slice()), (200, PNG));
    assert_eq!(header(&headers, "content-type"), "image/png");
    assert!(header(&headers, "content-disposition").starts_with("inline"));
    assert_eq!(header(&html_headers, "content-type"), "application/octet-stream");
    assert!(
        header(&html_headers, "content-disposition").starts_with("attachment; filename*=UTF-8''page.html")
    );
    assert_eq!(header(&html_headers, "x-content-type-options"), "nosniff");
    assert_eq!(missing, 404);
}

#[tokio::test]
async fn a_message_names_its_uploads_and_the_session_lists_them() {
    let api = api();
    let id = AttachmentId::mint().to_string();
    api.upload(&id, "cat.png", "image/png", PNG).await;
    let message = MessageId::mint().to_string();

    let (status, receipt) = api
        .post(
            "/messages",
            json!({ "messages": [{
                "role": "USER", "messageId": message, "authoredAt": "2026-09-24T10:00:00Z", "text": "Look",
                "attachments": [{ "attachmentId": id, "name": "ignored", "mediaType": "x/y", "size": 0, "kind": "FILE" }],
            }] }),
        )
        .await;
    assert_eq!(status, 200, "{receipt}");
    let session = receipt["sessionId"].as_str().unwrap();
    let request = topcoat::router::request::Request::builder()
        .uri(format!("/sessions/{session}"))
        .body(Body::empty())
        .unwrap();
    let (_, _, body) = api.raw(request).await;
    let view: Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(
        view["messages"][0]["attachments"],
        json!([{ "attachmentId": id, "name": "cat.png", "mediaType": "image/png", "size": PNG.len(), "kind": "IMAGE" }])
    );
    assert_eq!(api.fakes.store.attachment_ids().len(), 1);
}

#[tokio::test]
async fn a_message_naming_an_unknown_upload_is_refused() {
    let api = api();

    let (status, body) = api
        .post(
            "/messages",
            json!({ "messages": [{
                "messageId": MessageId::mint().to_string(), "authoredAt": "2026-09-24T10:00:00Z",
                "text": "Look", "attachments": [{ "attachmentId": AttachmentId::mint().to_string() }],
            }] }),
        )
        .await;

    assert_eq!((status, body["code"].as_str()), (400, Some("invalid-attachments")));
}

#[tokio::test]
async fn a_downloaded_attachment_is_not_kept_in_the_browser_cache_past_erase_everything() {
    let api = api();
    let image = AttachmentId::mint().to_string();
    api.upload(&image, "cat.png", "image/png", PNG).await;

    let (_, headers, _) = api.get(&format!("/attachments/{image}")).await;

    assert_eq!(header(&headers, "cache-control"), "no-store");
}

#[tokio::test]
async fn a_video_downloads_in_the_ranges_a_player_asks_for() {
    let api = api();
    let video = AttachmentId::mint().to_string();
    let mp4 = b"\0\0\0\x18ftypisom-frames-";
    api.upload(&video, "clip.mp4", "video/mp4", mp4).await;
    let ranged = |range: &str| {
        topcoat::router::request::Request::builder()
            .uri(format!("/attachments/{video}"))
            .header("Range", range)
            .body(Body::empty())
            .unwrap()
    };

    let (status, headers, body) = api.raw(ranged("bytes=0-1")).await;
    assert_eq!(
        (status, header(&headers, "content-range"), body.as_slice()),
        (206, "bytes 0-1/20", &mp4[..2])
    );
    let (status, _, body) = api.raw(ranged("bytes=-6")).await;
    assert_eq!((status, body.as_slice()), (206, &b"frames-"[1..]));
    let (status, headers, _) = api.raw(ranged("bytes=99-")).await;
    assert_eq!((status, header(&headers, "content-range")), (416, "bytes */20"));
    let (status, headers, body) = api.get(&format!("/attachments/{video}")).await;
    assert_eq!((status, header(&headers, "accept-ranges"), body.len()), (200, "bytes", 20));
}
