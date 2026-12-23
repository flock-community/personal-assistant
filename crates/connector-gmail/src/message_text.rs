//! Reads a Gmail message payload: header lookup and the plain-text body.

use std::sync::LazyLock;

use base64::Engine as _;
use base64::alphabet::URL_SAFE;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use encoding_rs::{Encoding, UTF_8};
use regex::Regex;
use serde_json::Value;
use url::{Host, Url};

use crate::Failure;

/// Raw text handed to the HTML stripper; anything beyond is dropped before any pattern runs.
pub const MAX_RAW_BODY_CHARS: usize = 200_000;

const BASE64_URL: GeneralPurpose = GeneralPurpose::new(
    &URL_SAFE,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

static CHARSET: LazyLock<Regex> = LazyLock::new(|| regex(r#"(?i)charset\s*=\s*"?([A-Za-z0-9_.:-]+)"#));
static COMMENT: LazyLock<Regex> = LazyLock::new(|| regex(r"(?s)<!--.*?(-->|\z)"));
static SCRIPT: LazyLock<Regex> = LazyLock::new(|| regex(r"(?is)<script\b[^>]*>.*?(</script\s*>|\z)"));
static STYLE: LazyLock<Regex> = LazyLock::new(|| regex(r"(?is)<style\b[^>]*>.*?(</style\s*>|\z)"));
static HEAD: LazyLock<Regex> = LazyLock::new(|| regex(r"(?is)<head\b[^>]*>.*?(</head\s*>|\z)"));
static BREAK: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)<br\s*/?>|</p>|</div>|</tr>|</li>"));
static TAG: LazyLock<Regex> = LazyLock::new(|| regex(r"<[^<>]*>"));
static BLANK_LINES: LazyLock<Regex> = LazyLock::new(|| regex(r"\n{3,}"));

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a valid pattern")
}

/// The value of the first header called `name`, in any case, or "".
pub fn header(payload: &Value, name: &str) -> String {
    headers(payload, name).into_iter().next().unwrap_or_default()
}

/// The values of every header called `name`, in any case, in the order they appear.
pub fn headers(payload: &Value, name: &str) -> Vec<String> {
    payload
        .get("headers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|h| h.get("name").and_then(Value::as_str).is_some_and(|n| n.eq_ignore_ascii_case(name)))
        .filter_map(|h| h.get("value").and_then(Value::as_str))
        .map(str::to_string)
        .collect()
}

/// The longest `List-Unsubscribe` value read; a longer one is dropped whole.
const MAX_UNSUBSCRIBE_CHARS: usize = 2_000;

/// The longest host name DNS allows.
const MAX_HOST_CHARS: usize = 253;

/// The https link of the `List-Unsubscribe` header, or None. The header is a stranger's text: it must be a list of
/// `<...>` entries and nothing else, and the link must be https with a public-looking domain host (at least two
/// labels, not `localhost`, at most 253 characters) and no userinfo. Entries of other schemes (mailto) are skipped.
/// A folded value is unfolded first (RFC 5322). Whitespace and control characters inside an entry reject the value,
/// since URL parsing would drop some of them silently. The first https entry is the link; the result is the parsed
/// URL, with the host in punycode.
pub fn unsubscribe_link(payload: &Value) -> Option<String> {
    https_link(&header(payload, "List-Unsubscribe"))
}

/// [`unsubscribe_link`] of the value of the header.
pub fn https_link(value: &str) -> Option<String> {
    let value = value.replace("\r\n ", " ").replace("\r\n\t", " ");
    let value = value.trim();
    if value.chars().count() > MAX_UNSUBSCRIBE_CHARS || value.chars().any(char::is_control) {
        return None;
    }
    let mut link = None;
    for entry in value.split(',') {
        let inner = entry.trim().strip_prefix('<')?.strip_suffix('>')?;
        if inner.is_empty() || inner.contains(['<', '>']) || inner.chars().any(char::is_whitespace) {
            return None;
        }
        // The URL parser reads `https:///u` as host `u` and a backslash as a slash; the text must have the plain form.
        // The `https://` prefix is also what makes the scheme https.
        let plain = inner.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://"))
            && !inner[8..].starts_with('/')
            && !inner.contains('\\');
        if link.is_none()
            && plain
            && let Ok(url) = Url::parse(inner)
            && url.username().is_empty()
            && url.password().is_none()
            && let Some(Host::Domain(host)) = url.host()
            && public_looking(host)
        {
            link = Some(url.to_string());
        }
    }
    link
}

/// A host of at least two labels (so not `localhost`) that is not below `.localhost`, and fits the DNS limit.
fn public_looking(host: &str) -> bool {
    let host = host.trim_end_matches('.');
    host.len() <= MAX_HOST_CHARS && host.contains('.') && !host.to_ascii_lowercase().ends_with(".localhost")
}

/// Prefers a non-blank text/plain part anywhere in the tree; falls back to the first non-blank text/html part with
/// its markup stripped. Fails on part data that is not base64url.
pub fn body(payload: &Value) -> Result<String, Failure> {
    if let Some(plain) = find_text(payload, "text/plain")? {
        return Ok(plain);
    }
    Ok(find_text(payload, "text/html")?.map(|html| strip_html(&html)).unwrap_or_default())
}

fn find_text(part: &Value, mime_type: &str) -> Result<Option<String>, Failure> {
    if part.get("mimeType").and_then(Value::as_str) == Some(mime_type)
        && let Some(data) = part.get("body").and_then(|b| b.get("data")).and_then(Value::as_str)
    {
        let text = decode(part, data)?;
        if !text.trim().is_empty() {
            return Ok(Some(text));
        }
    }
    for child in part.get("parts").and_then(Value::as_array).into_iter().flatten() {
        if let Some(text) = find_text(child, mime_type)? {
            return Ok(Some(text));
        }
    }
    Ok(None)
}

/// Accepts padded and unpadded base64url. The charset comes from the part's Content-Type, UTF-8 otherwise.
fn decode(part: &Value, data: &str) -> Result<String, Failure> {
    let bytes = BASE64_URL.decode(data).map_err(|_| Failure::Unusable)?;
    let content_type = header(part, "Content-Type");
    let encoding =
        CHARSET.captures(&content_type).and_then(|c| Encoding::for_label(c[1].as_bytes())).unwrap_or(UTF_8);
    let (text, _) = encoding.decode_without_bom_handling(&bytes);
    Ok(take(&text, MAX_RAW_BODY_CHARS).to_string())
}

/// The first `limit` characters of `text`.
pub fn take(text: &str, limit: usize) -> &str {
    text.char_indices().nth(limit).map_or(text, |(end, _)| &text[..end])
}

/// Every pattern runs in linear time, so unclosed markup and floods of '<' cannot run away; an unclosed comment,
/// script, style or head hides everything after it.
pub fn strip_html(html: &str) -> String {
    let html = take(html, MAX_RAW_BODY_CHARS);
    let html = COMMENT.replace_all(html, "");
    let html = SCRIPT.replace_all(&html, "");
    let html = STYLE.replace_all(&html, "");
    let html = HEAD.replace_all(&html, "");
    let html = BREAK.replace_all(&html, "\n");
    let text = TAG
        .replace_all(&html, "")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    let lines: Vec<&str> = text.split("\r\n").flat_map(|l| l.split(['\n', '\r'])).map(str::trim).collect();
    BLANK_LINES.replace_all(&lines.join("\n"), "\n\n").trim().to_string()
}
