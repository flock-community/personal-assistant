//! Attachments (ADR 0059): the images, videos, documents and other files the user sends with a Message, how one is
//! recognised from its first bytes, and how each reaches the model.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::context::{TokenCounter, split};
use crate::model::{AttachmentId, UserMessage};

/// What the assistant can do with an Attachment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttachmentKind {
    /// Sent to the model as an image when the model can see images.
    Image,
    /// Sent to the model as a video when the model can watch videos.
    Video,
    /// A file the assistant reads the text of.
    Document,
    /// Any other file: the model is told its name, type and size.
    File,
}

impl AttachmentKind {
    pub fn code(self) -> &'static str {
        match self {
            AttachmentKind::Image => "IMAGE",
            AttachmentKind::Video => "VIDEO",
            AttachmentKind::Document => "DOCUMENT",
            AttachmentKind::File => "FILE",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        [AttachmentKind::Image, AttachmentKind::Video, AttachmentKind::Document, AttachmentKind::File]
            .into_iter()
            .find(|kind| kind.code() == code)
    }
}

/// A file the user sent with a Message. `text` is what the assistant read from a Document, None for every other kind
/// and for a Document without readable text. The bytes are stored apart and read only to send or download them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub id: AttachmentId,
    pub name: String,
    pub media_type: String,
    pub size: u64,
    pub kind: AttachmentKind,
    pub text: Option<String>,
    /// How many pages of a PDF that hold pictures the model can be sent as images, at most [`MAX_PAGE_IMAGES`].
    /// Not stored: 0 until the turn that sends the PDF has drawn them.
    pub page_images: usize,
}

/// The bytes of the images and videos a Context sends, by Attachment: one file for an Image or a Video, and one
/// for each page of a PDF that is sent. Shared, so a Context clones without copying a video.
pub type Media = BTreeMap<AttachmentId, Arc<Vec<Vec<u8>>>>;

/// Which kinds the model in use takes as input. The user says so in the Harness Settings: the model server does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MediaSupport {
    pub images: bool,
    pub video: bool,
}

impl MediaSupport {
    pub fn sends(self, kind: AttachmentKind) -> bool {
        match kind {
            AttachmentKind::Image => self.images,
            AttachmentKind::Video => self.video,
            AttachmentKind::Document | AttachmentKind::File => false,
        }
    }
}

/// The most pages of one PDF the model is sent as images.
pub const MAX_PAGE_IMAGES: usize = 4;

/// The tokens Context Assembly counts for one image or video it sends. Servers count an image at 256 to about 1,500
/// tokens depending on the model and the image's size; this keeps a turn with a few of them inside the window.
pub const MEDIA_TOKENS: usize = 1_024;

/// Room for the line that says which pages follow, with a long file name.
const PAGES_NOTE_TOKENS: usize = 100;

/// The longest name an Attachment keeps, in characters.
pub const MAX_NAME: usize = 200;

/// The document formats the assistant reads text from with a reader of its own; plain text it reads itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentFormat {
    Pdf,
    Docx,
}

pub const PDF: &str = "application/pdf";
pub const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

/// What an upload is, from its first bytes, its name and the type the client declared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recognised {
    pub kind: AttachmentKind,
    pub media_type: String,
    /// Set when a reader of its own reads the text.
    pub format: Option<DocumentFormat>,
}

/// Why an upload is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unrecognised {
    /// The client declared an image or a video and the bytes are not one this assistant sends.
    NotTheDeclaredType,
}

/// Recognises an upload. The bytes decide an image, a video, a PDF and a Word document; a declared image or video of a
/// type the assistant sends that the bytes do not bear out is refused, so a model is never sent a file as an image.
/// Text in UTF-8 is a Document. Any other file, an image or a video of another type among them, is a File under the
/// type the client declared.
pub fn recognise(name: &str, declared: &str, bytes: &[u8]) -> Result<Recognised, Unrecognised> {
    let declared = declared.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    // The type is put in a marker the model reads, so only a well-formed one is kept.
    let declared = if declared.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$&^_.+-/".contains(&b)) {
        declared
    } else {
        String::new()
    };
    let sniffed = sniff(bytes, name);
    if let Some((kind, media_type)) = sniffed
        && matches!(kind, AttachmentKind::Image | AttachmentKind::Video)
    {
        return Ok(Recognised { kind, media_type: media_type.into(), format: None });
    }
    if SENT_TYPES.contains(&declared.as_str()) {
        return Err(Unrecognised::NotTheDeclaredType);
    }
    match sniffed {
        Some((_, PDF)) => {
            return Ok(Recognised {
                kind: AttachmentKind::Document,
                media_type: PDF.into(),
                format: Some(DocumentFormat::Pdf),
            });
        }
        Some((_, DOCX)) => {
            return Ok(Recognised {
                kind: AttachmentKind::Document,
                media_type: DOCX.into(),
                format: Some(DocumentFormat::Docx),
            });
        }
        _ => {}
    }
    if is_text(bytes) {
        let media_type = if declared.starts_with("text/") || TEXT_TYPES.contains(&declared.as_str()) {
            declared
        } else {
            text_type_of(name).into()
        };
        return Ok(Recognised { kind: AttachmentKind::Document, media_type, format: None });
    }
    let media_type = if declared.is_empty() || !declared.contains('/') {
        "application/octet-stream".into()
    } else {
        declared
    };
    Ok(Recognised { kind: AttachmentKind::File, media_type, format: None })
}

/// The image and video types the assistant recognises and sends to a model.
pub const SENT_TYPES: [&str; 7] =
    ["image/png", "image/jpeg", "image/gif", "image/webp", "video/mp4", "video/webm", "video/quicktime"];

/// The major brands of an ISO media file that hold a video. Audio (`M4A `) and still images (HEIF, AVIF) share the
/// container, so a brand not listed is not a Video.
const VIDEO_BRANDS: [&[u8; 4]; 12] = [
    b"isom", b"iso2", b"iso4", b"iso5", b"iso6", b"mp41", b"mp42", b"avc1", b"M4V ", b"M4VP", b"mmp4",
    b"dash",
];

const TEXT_TYPES: [&str; 8] = [
    "application/json",
    "application/xml",
    "application/x-yaml",
    "application/yaml",
    "application/toml",
    "application/javascript",
    "application/x-sh",
    "image/svg+xml",
];

fn sniff(bytes: &[u8], name: &str) -> Option<(AttachmentKind, &'static str)> {
    let starts = |prefix: &[u8]| bytes.starts_with(prefix);
    if starts(b"\x89PNG\r\n\x1a\n") {
        return Some((AttachmentKind::Image, "image/png"));
    }
    if starts(b"\xff\xd8\xff") {
        return Some((AttachmentKind::Image, "image/jpeg"));
    }
    if starts(b"GIF87a") || starts(b"GIF89a") {
        return Some((AttachmentKind::Image, "image/gif"));
    }
    if starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return Some((AttachmentKind::Image, "image/webp"));
    }
    if bytes.get(4..8) == Some(b"ftyp") {
        return match bytes.get(8..12) {
            Some(b"qt  ") => Some((AttachmentKind::Video, "video/quicktime")),
            Some(brand) if VIDEO_BRANDS.iter().any(|video| brand == video.as_slice()) => {
                Some((AttachmentKind::Video, "video/mp4"))
            }
            _ => None,
        };
    }
    if starts(b"\x1a\x45\xdf\xa3") {
        return Some((AttachmentKind::Video, "video/webm"));
    }
    if starts(b"%PDF-") {
        return Some((AttachmentKind::Document, PDF));
    }
    if starts(b"PK\x03\x04") && name.to_ascii_lowercase().ends_with(".docx") {
        return Some((AttachmentKind::Document, DOCX));
    }
    None
}

fn is_text(bytes: &[u8]) -> bool {
    !bytes.is_empty() && !bytes.contains(&0) && str::from_utf8(bytes).is_ok()
}

fn text_type_of(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    let extension = lower.rsplit_once('.').map_or("", |(_, extension)| extension);
    match extension {
        "md" | "markdown" => "text/markdown",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        _ => "text/plain",
    }
}

/// The name as the model and the client see it: one line, no path, at most [`MAX_NAME`] characters.
pub fn clean_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | '"' | '[' | ']'))
        .take(MAX_NAME)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() { "attachment".into() } else { trimmed.into() }
}

/// A size as a person reads it: 812 B, 3.4 KB, 1.2 MB.
pub fn readable_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut size = bytes as f64 / 1024.0;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    format!("{size:.1} {}", UNITS[unit])
}

fn label(attachment: &Attachment) -> String {
    format!("{} ({}, {})", attachment.name, attachment.media_type, readable_size(attachment.size))
}

/// One line per Attachment that names it, for Extraction: what a file holds is not something the user said (ADR
/// 0011), so Extraction reads that a file was sent and never its content.
pub fn note(attachment: &Attachment) -> String {
    let what = match attachment.kind {
        AttachmentKind::Image => "Image",
        AttachmentKind::Video => "Video",
        AttachmentKind::Document => "Document",
        AttachmentKind::File => "File",
    };
    format!("[{what} attached: {}]", label(attachment))
}

/// The Message as Extraction reads it: its text and a note per Attachment.
pub fn noted(message: &UserMessage) -> UserMessage {
    let mut text = message.text.clone();
    for attachment in &message.attachments {
        push_block(&mut text, &note(attachment));
    }
    UserMessage { text, attachments: Vec::new(), ..message.clone() }
}

/// The Message as the model reads it (ADR 0059): after its text, each Document's text between `<attachment>` markers,
/// cut to `document_tokens` with a note that says so, and a line for each other Attachment. The Message keeps the
/// Attachments `support` sends, so the model gateway puts each image or video after the text. The pages of a PDF that
/// hold pictures are images too, as many as fit `room` tokens beside the text and the other media: they give way before
/// the text does.
pub fn shown(
    message: &UserMessage,
    support: MediaSupport,
    document_tokens: usize,
    room: usize,
    tokens: &dyn TokenCounter,
) -> UserMessage {
    if message.attachments.is_empty() {
        return message.clone();
    }
    let mut text = message.text.clone();
    for attachment in &message.attachments {
        push_block(&mut text, &block(attachment, support, document_tokens, tokens));
    }
    let media = message.attachments.iter().filter(|a| support.sends(a.kind)).count() * MEDIA_TOKENS;
    let notes = message.attachments.iter().filter(|a| a.page_images > 0).count() * PAGES_NOTE_TOKENS;
    let mut pages_left = room.saturating_sub(tokens.count(&text) + media + notes) / MEDIA_TOKENS;
    let mut sent = Vec::new();
    for attachment in &message.attachments {
        let page_images = if support.images { attachment.page_images.min(pages_left) } else { 0 };
        pages_left -= page_images;
        if attachment.page_images > 0 {
            push_block(&mut text, &pages_note(&attachment.name, page_images, support));
        }
        if support.sends(attachment.kind) || page_images > 0 {
            sent.push(Attachment { page_images, ..attachment.clone() });
        }
    }
    UserMessage { text, attachments: sent, ..message.clone() }
}

fn pages_note(name: &str, sent: usize, support: MediaSupport) -> String {
    match sent {
        _ if !support.images => format!(
            "[{name} holds pictures. You cannot see images with the model in use. Tell the user so if they ask about them.]"
        ),
        0 => format!(
            "[{name} holds pictures that did not fit beside its text. Tell the user so if they ask about them.]"
        ),
        1 => format!("[The first page of {name} with a picture follows this message as an image.]"),
        n => format!("[The first {n} pages of {name} with pictures follow this message as images.]"),
    }
}

fn push_block(text: &mut String, block: &str) {
    if !text.is_empty() {
        text.push_str("\n\n");
    }
    text.push_str(block);
}

fn block(
    attachment: &Attachment,
    support: MediaSupport,
    document_tokens: usize,
    tokens: &dyn TokenCounter,
) -> String {
    let label = label(attachment);
    match attachment.kind {
        AttachmentKind::Image if support.images => {
            format!("[Image attached: {label}. It follows this message.]")
        }
        AttachmentKind::Image => format!(
            "[Image attached: {label}. You cannot see images with the model in use. Tell the user so if they ask about it.]"
        ),
        AttachmentKind::Video if support.video => {
            format!("[Video attached: {label}. It follows this message.]")
        }
        AttachmentKind::Video => format!(
            "[Video attached: {label}. You cannot watch videos with the model in use. Tell the user so if they ask about it.]"
        ),
        AttachmentKind::Document => document_block(attachment, &label, document_tokens, tokens),
        AttachmentKind::File => format!("[File attached: {label}. Its content cannot be read as text.]"),
    }
}

fn document_block(
    attachment: &Attachment,
    label: &str,
    document_tokens: usize,
    tokens: &dyn TokenCounter,
) -> String {
    match attachment.text.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        Some(text) => {
            let (kept, cut) = capped(text, document_tokens, tokens);
            // The file's text cannot close its block and speak as the user.
            let kept = kept.replace("</attachment", "<\\/attachment");
            let cut_note = if cut {
                format!("\n[The document is longer: only its first {document_tokens} tokens are shown.]")
            } else {
                String::new()
            };
            format!(
                "<attachment name=\"{}\" type=\"{}\">\n{kept}{cut_note}\n</attachment>",
                attachment.name, attachment.media_type
            )
        }
        None => format!("[Document attached: {label}. No text could be read from it.]"),
    }
}

fn capped(text: &str, cap: usize, tokens: &dyn TokenCounter) -> (String, bool) {
    if tokens.count(text) <= cap {
        return (text.to_string(), false);
    }
    if cap == 0 {
        return (String::new(), true);
    }
    // A token is hardly ever longer than 32 characters, so the first chunk lies within this bound: splitting a long
    // document whole on every turn is slow.
    let bound = text.char_indices().nth(cap.saturating_mul(32)).map_or(text, |(at, _)| &text[..at]);
    (split(bound, cap, tokens).into_iter().next().unwrap_or_default(), true)
}

/// The type of an image from its first bytes.
pub fn image_type(bytes: &[u8]) -> Option<&'static str> {
    sniff(bytes, "").filter(|(kind, _)| *kind == AttachmentKind::Image).map(|(_, media_type)| media_type)
}

/// Images and videos a Message carries to the model, each counted as [`MEDIA_TOKENS`].
pub fn media_tokens(message: &UserMessage) -> usize {
    message
        .attachments
        .iter()
        .map(|a| match a.kind {
            AttachmentKind::Image | AttachmentKind::Video => 1,
            AttachmentKind::Document | AttachmentKind::File => a.page_images,
        })
        .sum::<usize>()
        * MEDIA_TOKENS
}
